// A simple stand-in for the mixer of the Rust side: volumes, fades and speed, without effects.

import type { Project, SoundClip } from "../lib/api";
import { envelope } from "../editor/edit";

let context: AudioContext | null = null;
const decoded = new Map<string, Promise<AudioBuffer>>();

function load(name: string, address: string): Promise<AudioBuffer> {
  let known = decoded.get(name);
  if (!known) {
    known = fetch(address).then((answer) => answer.arrayBuffer()).then((bytes) => context!.decodeAudioData(bytes));
    decoded.set(name, known);
  }
  return known;
}

/** Plays from a moment on and answers with a way to stop. */
export function mix(project: Project, at: number, address: (media: string) => string): () => void {
  try {
    context ??= new AudioContext();
    context.resume().catch(() => {});
  } catch {
    return () => {};
  }
  const out = context.createGain();
  // Tests run in the background of somebody's day.
  out.gain.value = 0.25 * project.volume;
  out.connect(context.destination);
  const began = context.currentTime + 0.05;
  const playing: AudioBufferSourceNode[] = [];
  let stopped = false;
  const solo = project.sounds.some((track) => track.solo);
  const start = async (clip: SoundClip, volume: number) => {
    const buffer = await load(clip.media, address(clip.media)).catch(() => null);
    if (!buffer || stopped) return;
    const [source, gain] = [context!.createBufferSource(), context!.createGain()];
    source.buffer = buffer;
    source.playbackRate.value = clip.speed;
    source.connect(gain).connect(out);
    const skipped = Math.max(0, at - clip.start);
    const wait = Math.max(0, clip.start - at);
    const length = clip.length - skipped;
    const line = Float32Array.from({ length: 64 }, (_, step) => envelope(clip, skipped + (step / 63) * length) * clip.gain * volume);
    gain.gain.setValueCurveAtTime(line, Math.max(context!.currentTime, began + wait), Math.max(0.01, length));
    source.start(Math.max(context!.currentTime, began + wait), clip.from + skipped * clip.speed, length * clip.speed);
    playing.push(source);
  };
  for (const track of project.sounds) {
    if (track.muted || (solo && !track.solo)) continue;
    for (const clip of track.clips) if (clip.start + clip.length > at && clip.start < at + 60) void start(clip, track.volume);
  }
  return () => {
    stopped = true;
    playing.forEach((source) => source.stop());
    out.disconnect();
  };
}
