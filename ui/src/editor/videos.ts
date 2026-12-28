// A handful of <video> elements that take turns. The sound is the clock: each element runs a little faster
// or slower to stay with it, and jumps only if it is far off. The next clip is loaded before its turn.

import type { Id, Media, PictureClip, Project } from "../lib/api";
import { address } from "../lib/bridge";
import { strips } from "./strips.svelte";
import type { Renderer, Source, Texture } from "./renderer";
import { endOf, sourceFrame, sourceTime, type Seen } from "./scene";

/** More at the same time would only fight for the decoder. */
const MOST = 8;
/** Seconds before its turn that a clip is loaded. */
const AHEAD = 1.6;
/** Farther off than this many seconds, only a jump helps. */
const FAR = 0.22;
/** Closer than this nobody sees it, and changing the rate has a price too. */
const NEAR = 0.018;
/** Browsers play no slower and no faster than this. */
const [SLOWEST, FASTEST] = [0.0625, 16];
/** Largest picture that is brought to the graphics card. */
const LARGEST = 4096;

interface Slot {
  video: HTMLVideoElement;
  media: Id;
  /** The clip it was given to last. */
  clip: Id | null;
  texture: Texture | null;
  /** The element has a picture that is not on the graphics card yet. */
  fresh: boolean;
  /** Where it should be once the jump that is going on has ended. */
  goal: number | null;
  /** How long jumps take, in seconds. */
  delay: number;
  jumped: number;
  /** Number of the frame in which it was needed. */
  used: number;
  failed: boolean;
  /** Stops the reports about new pictures. */
  quiet: () => void;
}

export class Videos {
  #slots: Slot[] = [];
  #stills = new Map<Id, { texture: Texture | null; state: "coming" | "ready" | "failed" }>();
  #renderer: Renderer | null = null;
  #frame = 0;
  /** Files that were moved or deleted: waiting for them is no use. */
  #gone = new Set<Id>();
  /** Goes up with each lighter copy, so that the browser asks for it again. */
  #versions = new Map<Id, number>();
  /** Asks for another picture, because something has arrived. */
  #changed: () => void;

  constructor(changed: () => void) {
    this.#changed = changed;
  }

  /** After the graphics card forgot everything, or for the first time. */
  use(renderer: Renderer) {
    this.#renderer = renderer;
    for (const slot of this.#slots) [slot.texture, slot.fresh] = [null, slot.video.readyState >= 2];
    this.#stills.clear();
    this.#rough = null;
  }

  get count() {
    return this.#slots.length;
  }

  // Elements

  #make(media: Id): Slot {
    const video = document.createElement("video");
    video.muted = true;
    video.playsInline = true;
    video.preload = "auto";
    video.crossOrigin = "anonymous";
    const slot: Slot = { video, media: "", clip: null, texture: null, fresh: false, goal: null, delay: 0.06, jumped: 0, used: 0, failed: false, quiet: () => {} };
    const arrived = () => {
      if (slot.goal !== null && !video.seeking) {
        slot.delay += (Math.min(0.4, (performance.now() - slot.jumped) / 1000) - slot.delay) * 0.3;
        const goal = slot.goal;
        slot.goal = null;
        // The hand has moved on in the meantime.
        if (video.paused && Math.abs(video.currentTime - goal) > 0.001) this.#jump(slot, goal);
      }
      slot.fresh = true;
      this.#changed();
    };
    video.addEventListener("seeked", arrived);
    video.addEventListener("loadeddata", arrived);
    video.addEventListener("error", () => {
      if (!video.getAttribute("src")) return;
      slot.failed = true;
      this.#changed();
      this.#ask(slot.media, video.src);
    });
    if ("requestVideoFrameCallback" in video) {
      let id = 0;
      const tell = () => {
        slot.fresh = true;
        if (video.paused) this.#changed();
        id = video.requestVideoFrameCallback(tell);
      };
      id = video.requestVideoFrameCallback(tell);
      slot.quiet = () => video.cancelVideoFrameCallback(id);
    } else (video as HTMLVideoElement).addEventListener("timeupdate", () => (slot.fresh = true));
    this.#load(slot, media);
    this.#slots.push(slot);
    return slot;
  }

  /** A video element does not tell why it failed. */
  async #ask(media: Id, url: string) {
    const answer = await fetch(url, { headers: { Range: "bytes=0-0" } }).catch(() => null);
    if (answer?.status === 404) this.#lose(media);
  }

  #lose(media: Id) {
    this.#gone.add(media);
    this.#changed();
  }

  #load(slot: Slot, media: Id) {
    Object.assign(slot, { media, clip: null, fresh: false, goal: null, failed: false });
    if (slot.texture) this.#renderer?.drop(slot.texture);
    slot.texture = null;
    const version = this.#versions.get(media);
    slot.video.src = address(`media/${media}`) + (version ? `?v=${version}` : "");
  }

  #close(slot: Slot) {
    slot.quiet();
    slot.video.pause();
    slot.video.removeAttribute("src");
    slot.video.load();
    if (slot.texture) this.#renderer?.drop(slot.texture);
  }

  /** The element for a clip: the one it has, one that happens to be at the right place, or any that is free. */
  #slot(clip: PictureClip, media: Id, want: number): Slot {
    let best: Slot | null = null;
    let score = -Infinity;
    for (const slot of this.#slots) {
      const isMine = slot.clip === clip.id && slot.media === media;
      // Needed for another clip in this very frame.
      if (slot.used === this.#frame && !isMine) continue;
      const away = slot.media === media ? Math.abs((slot.goal ?? slot.video.currentTime) - want) : Infinity;
      const idle = this.#frame - slot.used;
      // After a cut without a change the element just goes on.
      const points = isMine && away < 1 ? 4e6 : away < 0.12 ? 3e6 : isMine ? 2e6 : (slot.media === media ? 1e3 : 0) + Math.min(900, idle);
      if (points > score) [best, score] = [slot, points];
    }
    // One that rested only a moment ago may be needed again after the next cut.
    if (!best || (score < 2e6 && this.#slots.length < MOST && (score < 600 || best.media !== media))) best = this.#make(media);
    if (best.media !== media) this.#load(best, media);
    best.clip = clip.id;
    return best;
  }

  #jump(slot: Slot, to: number) {
    if (slot.goal !== null || slot.video.seeking) {
      slot.goal = to;
      return;
    }
    if (Math.abs(slot.video.currentTime - to) < 0.0005 && slot.video.readyState >= 2) return;
    slot.goal = to;
    slot.jumped = performance.now();
    slot.video.currentTime = to;
  }

  // For each frame

  begin() {
    this.#frame++;
  }

  /** The picture of a clip at a moment. Has the element follow the clock while it plays. */
  picture({ clip, at }: Seen, media: Media, playing: boolean): Source | null {
    if (media.kind === "image") return this.#still(media);
    const want = sourceTime(clip, at, media.duration);
    const slot = this.#slot(clip, media.id, want);
    slot.used = this.#frame;
    if (slot.failed) return null;
    const { video } = slot;
    const runs = playing && !clip.reverse && !clip.freeze && want < media.duration - 0.02 && at >= 0;
    if (runs) this.#follow(slot, want, clip.speed);
    else {
      if (!video.paused) video.pause();
      // The middle of a picture, so that rounding never shows the one before.
      const frame = media.fps > 0 ? (sourceFrame(clip, at, media.duration, media.fps) + 0.5) / media.fps : want;
      this.#jump(slot, Math.min(frame, Math.max(0, media.duration - 0.001)));
    }
    return this.#look(slot, media);
  }

  #follow(slot: Slot, want: number, speed: number) {
    const { video } = slot;
    const rate = Math.min(FASTEST, Math.max(SLOWEST, speed));
    if (video.seeking) return;
    slot.goal = null;
    const off = want - video.currentTime;
    if (video.paused) {
      if (Math.abs(off) > 0.05) return this.#jump(slot, want);
      video.playbackRate = rate;
      video.play().catch(() => {});
      return;
    }
    // A jump takes a while, so it aims at where the clock will be then.
    if (Math.abs(off) > FAR * Math.max(1, speed) && performance.now() - slot.jumped > 350) {
      slot.jumped = performance.now();
      slot.goal = want + slot.delay * speed;
      video.currentTime = slot.goal;
      return;
    }
    const wanted = Math.abs(off) < NEAR * Math.max(1, speed) ? rate : rate * (1 + Math.min(0.12, Math.max(-0.12, (off / speed) * 0.9)));
    if (Math.abs(wanted - video.playbackRate) > 0.008 * rate || (wanted === rate && video.playbackRate !== rate)) video.playbackRate = Math.min(FASTEST, Math.max(SLOWEST, wanted));
  }

  #look(slot: Slot, media: Media): Source | null {
    const { video } = slot;
    if (slot.fresh && video.readyState >= 2 && video.videoWidth && this.#renderer) {
      slot.texture = this.#renderer.upload(video, video.videoWidth, video.videoHeight, slot.texture);
      slot.fresh = false;
    }
    return slot.texture && { texture: slot.texture, natural: { pixels: [media.width || slot.texture.w, media.height || slot.texture.h] } };
  }

  /** The closest picture of the timeline, small but there at once, until the video has one. */
  rough({ clip, at }: Seen, media: Media): Source | null {
    const row = this.#renderer && strips.of(media, 0);
    if (!row) return null;
    const time = sourceTime(clip, at, media.duration);
    const index = Math.min(row.count - 1, Math.max(0, Math.floor((time / (media.duration || 1)) * row.count)));
    const key = `${media.id}/${row.count}/${index}`;
    if (this.#rough?.key !== key) {
      const wide = row.picture.width / row.count;
      const paper = new OffscreenCanvas(Math.max(1, Math.round(wide)), row.picture.height);
      paper.getContext("2d")!.drawImage(row.picture, -index * wide, 0);
      this.#rough = { key, texture: this.#renderer!.upload(paper, paper.width, paper.height, this.#rough?.texture) };
    }
    const { texture } = this.#rough;
    return { texture, natural: { pixels: [media.width || texture.w, media.height || texture.h] } };
  }
  #rough: { key: string; texture: Texture } | null = null;

  #still(media: Media): Source | null {
    let known = this.#stills.get(media.id);
    if (!known) {
      known = { texture: null, state: "coming" };
      this.#stills.set(media.id, known);
      const mine = known;
      fetch(address(`media/${media.id}`))
        .then((answer) => (answer.ok ? answer.blob() : Promise.reject(answer.status)))
        .then(async (blob) => {
          let picture = await createImageBitmap(blob);
          const by = LARGEST / Math.max(picture.width, picture.height);
          if (by < 1) {
            const smaller = await createImageBitmap(picture, { resizeWidth: Math.round(picture.width * by), resizeHeight: Math.round(picture.height * by), resizeQuality: "high" });
            picture.close();
            picture = smaller;
          }
          // It was closed, or the graphics card forgot everything, before this arrived.
          if (this.#stills.get(media.id) === mine && this.#renderer) mine.texture = this.#renderer.upload(picture, picture.width, picture.height);
          mine.state = "ready";
          picture.close();
          this.#changed();
        })
        .catch((why) => {
          mine.state = "failed";
          if (why === 404) this.#lose(media.id);
        });
    }
    return known.texture && { texture: known.texture, natural: { pixels: [media.width || known.texture.w, media.height || known.texture.h] } };
  }

  /** Stops what is not on screen, and brings what comes next to its first picture. */
  end(project: Project, media: Map<Id, Media>, at: number, playing: boolean) {
    const soon = playing ? AHEAD : 0.4;
    for (const track of project.pictures) {
      if (track.hidden) continue;
      for (const clip of track.clips) {
        if (clip.start > at + soon) break;
        if (clip.start <= at || endOf(clip) <= at || clip.content.type !== "media") continue;
        const source = media.get(clip.content.media);
        if (!source) continue;
        if (source.kind === "image") {
          this.#still(source);
          continue;
        }
        const want = sourceTime(clip, 0, source.duration);
        // It simply goes on from the clip before, or already waits.
        if (this.#slots.some((slot) => slot.media === source.id && slot.used === this.#frame && Math.abs(slot.video.currentTime + (clip.start - at) * clip.speed - want) < 0.12)) continue;
        const slot = this.#slot(clip, source.id, want);
        slot.used = this.#frame;
        if (!slot.video.paused) slot.video.pause();
        this.#jump(slot, Math.min(want + (source.fps > 0 ? 0.5 / source.fps : 0), source.duration));
        // On the graphics card before it is needed.
        this.#look(slot, source);
      }
    }
    for (const slot of this.#slots) if (slot.used !== this.#frame && !slot.video.paused) slot.video.pause();
  }

  /** There is a lighter copy of a recording, or it can be played at last. */
  renew(media: Id) {
    this.#gone.delete(media);
    this.#versions.set(media, (this.#versions.get(media) ?? 0) + 1);
    for (const slot of this.#slots) if (slot.media === media) this.#load(slot, media);
    this.#changed();
  }

  /** The picture of this one cannot be shown yet. */
  isMissing(media: Id): boolean {
    return this.#slots.some((slot) => slot.media === media && slot.failed) || this.#stills.get(media)?.state === "failed";
  }

  /** It never will be, because the file is not there any more. */
  isGone(media: Id): boolean {
    return this.#gone.has(media);
  }

  close() {
    for (const slot of this.#slots.splice(0)) this.#close(slot);
    this.#stills.clear();
    this.#gone.clear();
    this.#rough = this.#renderer = null;
  }
}
