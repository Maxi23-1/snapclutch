// Plays a clip with all of its sounds. A web view only plays the first sound of a video, so with several of
// them each gets an element of its own that follows the picture.

import { untrack } from "svelte";
import type { LibraryClip } from "../lib/api";
import { address } from "../lib/bridge";

/** How far a sound may be off before it is put right, in seconds. */
const DRIFT = 0.07;
const LEVEL = "player.level";

export class Player {
  readonly clip: LibraryClip;
  time = $state(0);
  playing = $state(false);
  failed = $state(false);
  loop = $state(false);
  muted = $state(false);
  /** For listening only. */
  level = $state(Number(localStorage.getItem(LEVEL) ?? 1));
  /** What each sound will have in what is made of this clip. */
  volumes = $state<number[]>([]);
  from = $state(0);
  to = $state(0);

  length = $derived(this.to - this.from);
  cut = $derived.by(() => this.from > 0.001 || this.to < this.clip.duration - 0.001);
  mixed = $derived(this.volumes.some((volume) => volume !== 1));

  #video: HTMLVideoElement | null = null;
  #sounds: { element: HTMLAudioElement; gain: GainNode | null }[] = [];
  #context: AudioContext | null = null;
  #frame = 0;
  #wanted: number | null = null;

  constructor(clip: LibraryClip, at = 0) {
    this.clip = clip;
    this.time = at;
    this.to = clip.duration;
    this.volumes = clip.tracks.map(() => 1);
  }

  /**
   * Takes over the element for as long as it exists. Nothing that is read here may count as a reason to do it again: that
   * would take the video away as soon as it plays.
   */
  attach = (video: HTMLVideoElement) => untrack(() => this.#take(video));

  #take(video: HTMLVideoElement) {
    this.#video = video;
    if (this.clip.tracks.length > 1) {
      this.#sounds = this.clip.tracks.map(({ index }) => {
        const element = new Audio();
        element.crossOrigin = "anonymous";
        element.preload = "auto";
        element.src = address(`clip-sound/${this.clip.id}.${index}`);
        return { element, gain: null };
      });
    }
    const on = (name: string, handle: () => void) => video.addEventListener(name, handle);
    on("play", () => this.#begin());
    on("pause", () => this.#rest());
    on("ended", () => this.#end());
    on("error", () => (this.failed = true));
    on("seeked", () => {
      if (this.#wanted !== null) video.currentTime = this.#wanted;
      this.#wanted = null;
    });
    const stop = $effect.root(() => {
      $effect(() => this.#mix());
    });
    if (this.time) video.currentTime = this.time;
    video.play().catch(() => {});
    return () => {
      stop();
      this.#rest();
      video.removeAttribute("src");
      video.load();
      for (const { element } of this.#sounds) element.removeAttribute("src");
      this.#context?.close();
      this.#video = null;
    };
  }

  #mix() {
    const own = this.#sounds.length === 0;
    if (this.#video) {
      this.#video.muted = !own || this.muted;
      this.#video.volume = own ? Math.min(1, this.level * (this.volumes[0] ?? 1)) : 0;
    }
    this.volumes.forEach((volume, at) => {
      const sound = this.#sounds[at];
      if (!sound) return;
      sound.element.muted = this.muted;
      // An element cannot be louder than it is. Above that the sound takes the longer way.
      if (volume * this.level > 1 && !sound.gain) {
        this.#context ??= new AudioContext();
        sound.gain = this.#context.createGain();
        this.#context.createMediaElementSource(sound.element).connect(sound.gain).connect(this.#context.destination);
      }
      if (sound.gain) sound.gain.gain.value = volume * this.level;
      sound.element.volume = sound.gain ? 1 : volume * this.level;
    });
  }

  setLevel(level: number) {
    this.level = level;
    this.muted = false;
    localStorage.setItem(LEVEL, String(level));
  }

  #begin() {
    this.playing = true;
    this.#context?.resume();
    cancelAnimationFrame(this.#frame);
    const step = () => {
      const video = this.#video;
      if (!video) return;
      if (!video.seeking) this.time = video.currentTime;
      if (this.time >= this.to - 0.005 && this.to < this.clip.duration) return this.#end();
      for (const { element } of this.#sounds) {
        // The picture may still be loading.
        const ready = video.readyState > 2 && !video.seeking;
        if (ready && element.paused) element.play().catch(() => {});
        if (!ready && !element.paused) element.pause();
        if (ready && Math.abs(element.currentTime - video.currentTime) > DRIFT) element.currentTime = video.currentTime;
      }
      this.#frame = requestAnimationFrame(step);
    };
    this.#frame = requestAnimationFrame(step);
  }

  #rest() {
    this.playing = false;
    cancelAnimationFrame(this.#frame);
    for (const { element } of this.#sounds) element.pause();
  }

  #end() {
    if (this.loop) {
      this.seek(this.from);
      this.#video?.play().catch(() => {});
    } else {
      this.#video?.pause();
      this.time = this.to;
    }
  }

  toggle = () => {
    if (!this.#video) return;
    if (this.playing) return this.#video.pause();
    if (this.time >= this.to - 0.05 || this.time < this.from) this.seek(this.from);
    this.#video.play().catch(() => {});
  };

  pause = () => this.#video?.pause();

  /** While one picture is on its way, only the newest wish is kept. */
  seek(at: number) {
    this.time = Math.min(this.clip.duration, Math.max(0, at));
    if (!this.#video) return;
    if (this.#video.seeking) this.#wanted = this.time;
    else this.#video.currentTime = this.time;
  }

  /** By whole pictures. Aims at the middle of one, because its edges belong to two. */
  frame(count: number) {
    this.pause();
    const fps = this.clip.fps || 30;
    this.seek((Math.floor(this.time * fps + 0.01) + count + 0.5) / fps);
  }

  setFrom(at: number) {
    this.from = Math.min(Math.max(0, at), this.to - this.#shortest());
  }
  setTo(at: number) {
    this.to = Math.max(Math.min(this.clip.duration, at), this.from + this.#shortest());
  }
  #shortest = () => Math.min(0.2, this.clip.duration);

  uncut() {
    this.from = 0;
    this.to = this.clip.duration;
  }

  /** The end stays, since that is where the moment is. */
  shorten(seconds: number) {
    this.from = Math.max(0, this.to - seconds);
    this.seek(this.from);
  }
}
