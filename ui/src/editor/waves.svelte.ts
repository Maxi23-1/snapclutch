// Peaks of the recordings, for drawing them. Overviews come once for each recording. Closer looks come in
// tiles while somebody looks.

import { address } from "../lib/bridge";

const RATE = 48000;
/** Steps a second of an overview, unless the recording is so long that it has to do with fewer. */
const FINE = 187.5;
/** Most steps in one answer. */
const MOST_STEPS = 16_384;
/** Steps in a tile of the close look. */
const TILE = 1024;
const MOST_TILES = 128;

export interface Peaks {
  /** Lowest, highest and average for each step, -1 to 1. */
  low: Float32Array;
  high: Float32Array;
  level: Float32Array;
  /** Steps in a second. */
  rate: number;
}

const fetched = async (media: string, from: number, to: number, count: number) => {
  const answer = await fetch(address(`wave/${media}?from=${from}&to=${to}&count=${count}`));
  if (!answer.ok) throw answer.status;
  return new Int16Array(await answer.arrayBuffer());
};

class Waves {
  /** Goes up when there is something new to draw. */
  version = $state(0);
  #overviews = new Map<string, Peaks[] | "coming" | "failed">();
  #durations = new Map<string, number>();
  /** Seconds that are decoded, as far as there was news. Endless once that is all. */
  #decoded = new Map<string, number>();
  /** Seconds that the overview knew when it was asked for. The rest of it is silent for now. */
  #seen = new Map<string, number>();
  #tiles = new Map<string, Peaks | "coming">();

  /** Steps a second of the overview. For more there is the close look. */
  finest(media: string): number {
    const known = this.#overviews.get(media);
    return Array.isArray(known) ? known[0].rate : FINE;
  }

  /** How long a recording is, which has to be known before it is asked for. */
  learn(media: string, duration: number) {
    this.#durations.set(media, duration);
  }

  /** From fine to coarse, or null while they are on their way. */
  #levels(media: string): Peaks[] | null {
    const known = this.#overviews.get(media);
    if (Array.isArray(known)) return known;
    if (!known) {
      this.#overviews.set(media, "coming");
      this.#fetch(media);
    }
    return null;
  }

  async #fetch(media: string) {
    const duration = this.#durations.get(media) ?? 0;
    const decoded = this.#decoded.get(media);
    try {
      if (!duration) throw 0;
      const count = Math.min(MOST_STEPS, Math.max(1, Math.ceil(duration * FINE)));
      const peaks = pyramid(read(await fetched(media, 0, duration, count), count / duration));
      // An answer from earlier may come later.
      if ((this.#seen.get(media) ?? 0) > (decoded ?? 0)) return;
      this.#overviews.set(media, peaks);
      if (decoded) this.#seen.set(media, decoded);
      this.version++;
    } catch {
      // Decoding has not begun. `arrived` asks again.
      if (!Array.isArray(this.#overviews.get(media))) this.#overviews.set(media, "failed");
    }
  }

  /** There is more of a recording, or all of it. */
  arrived(media: string, complete: boolean, seconds: number) {
    const known = this.#overviews.get(media);
    this.#decoded.set(media, complete ? Infinity : seconds);
    if (complete) {
      this.#durations.set(media, seconds);
      if (this.#seen.get(media) === Infinity) return;
      for (const key of [...this.#tiles.keys()]) if (key.startsWith(`${media}/`)) this.#tiles.delete(key);
    }
    // What is drawn already stays until there is something better.
    if (known) this.#fetch(media);
  }

  /** Seconds that can be drawn, or none if that is not known yet. */
  known(media: string): number {
    const peaks = this.#levels(media)?.[0];
    if (!peaks) return 0;
    return Math.min(this.#seen.get(media) ?? Infinity, peaks.low.length / peaks.rate);
  }

  /** Whether that is certain. Without any news about a recording, what looks silent may only not be decoded yet. */
  isSure(media: string): boolean {
    return this.#seen.has(media);
  }

  /** The finest peaks worth drawing at `scale` steps a second. */
  overview(media: string, scale: number): Peaks | null {
    const levels = this.#levels(media);
    if (!levels) return null;
    let best = levels[0];
    for (const level of levels) if (level.rate >= scale * 1.5) best = level;
    return best;
  }

  /**
   * How loud a stretch is where there is something to hear, 0 to 1, and its loudest moment. Made of the
   * peaks, so it is close enough to bring sounds to the same level, and no measurement.
   */
  async loudness(media: string, from: number, to: number): Promise<{ level: number; peak: number }> {
    const count = Math.min(MOST_STEPS, Math.max(8, Math.round((to - from) * 40)));
    const peaks = read(await fetched(media, from, to, count), 1);
    const loud = Array.from(peaks.high, (high, at) => Math.max(high, -peaks.low[at])).sort((a, b) => b - a);
    const peak = loud[0] ?? 0;
    // Pauses say nothing about how loud somebody speaks.
    const heard = loud.filter((level) => level > peak * 0.12);
    return { level: Math.sqrt(heard.reduce((sum, level) => sum + level * level, 0) / Math.max(1, heard.length)), peak };
  }

  /**
   * The tile of the close look that covers a moment, with where it starts, or null while it is on its way
   * or when the overview is good enough.
   */
  detail(media: string, at: number, scale: number): { peaks: Peaks; from: number; to: number } | null {
    if (scale <= this.finest(media)) return null;
    const size = 2 ** Math.max(0, Math.floor(Math.log2(RATE / scale)));
    const seconds = (TILE * size) / RATE;
    const index = Math.floor(at / seconds);
    const [from, to] = [index * seconds, (index + 1) * seconds];
    const key = `${media}/${size}/${index}`;
    const known = this.#tiles.get(key);
    if (known === "coming") return null;
    if (known) return { peaks: known, from, to };
    if (index < 0 || !Array.isArray(this.#overviews.get(media))) return null;
    this.#tiles.set(key, "coming");
    fetched(media, from, to, TILE).then(
      (pairs) => {
        this.#tiles.set(key, read(pairs, RATE / size));
        for (const old of this.#tiles.keys()) {
          if (this.#tiles.size <= MOST_TILES) break;
          this.#tiles.delete(old);
        }
        this.version++;
      },
      () => this.#tiles.delete(key),
    );
    return null;
  }

  forget() {
    this.#overviews.clear();
    this.#decoded.clear();
    this.#seen.clear();
    this.#tiles.clear();
    this.#durations.clear();
  }
}

function read(pairs: Int16Array, rate: number): Peaks {
  const count = pairs.length >> 1;
  const peaks: Peaks = { low: new Float32Array(count), high: new Float32Array(count), level: new Float32Array(count), rate };
  for (let at = 0; at < count; at++) {
    peaks.low[at] = pairs[at * 2] / 32767;
    peaks.high[at] = pairs[at * 2 + 1] / 32767;
    // The answer has only the extremes. For most sounds the average is about half of them.
    peaks.level[at] = Math.max(peaks.high[at], -peaks.low[at]) * 0.5;
  }
  return peaks;
}

function pyramid(finest: Peaks): Peaks[] {
  const levels = [finest];
  for (let peaks = finest; peaks.low.length > 512; levels.push(peaks)) peaks = coarser(peaks);
  return levels;
}

function coarser(fine: Peaks): Peaks {
  const count = Math.ceil(fine.low.length / 2);
  const next: Peaks = { low: new Float32Array(count), high: new Float32Array(count), level: new Float32Array(count), rate: fine.rate / 2 };
  for (let at = 0; at < count; at++) {
    const [a, b] = [at * 2, Math.min(at * 2 + 1, fine.low.length - 1)];
    next.low[at] = Math.min(fine.low[a], fine.low[b]);
    next.high[at] = Math.max(fine.high[a], fine.high[b]);
    next.level[at] = Math.sqrt((fine.level[a] ** 2 + fine.level[b] ** 2) / 2);
  }
  return next;
}

export const waves = new Waves();
