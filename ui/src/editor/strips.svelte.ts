// Rows of small pictures of the recordings, for the clips on the timeline. Few of them at first, and more
// when somebody looks closer.

import type { Id, Media } from "../lib/api";
import { address } from "../lib/bridge";

/** Pictures in a row. The Rust side makes at most 60. */
const COUNTS = [6, 20, 60];
const HEIGHT = 72;
const MOST = 60;

interface Strip {
  picture: ImageBitmap | null;
  count: number;
}

class Strips {
  /** Goes up when there is something new to draw. */
  version = $state(0);
  #strips = new Map<string, Strip>();

  /**
   * The row to draw from when a picture is needed every `step` seconds, or the best one there is. The
   * right one is asked for meanwhile.
   */
  of(media: Media, step: number): { picture: ImageBitmap; count: number } | null {
    if (media.kind === "audio") return null;
    const counts = media.kind === "image" || !media.duration ? [1] : COUNTS;
    const wanted = counts.find((count) => media.duration / count <= step * 1.2) ?? counts.at(-1)!;
    // The coarse one first, because it is there sooner.
    const first = this.#get(media.id, counts[0]);
    const right = wanted === counts[0] || first.picture ? this.#get(media.id, wanted) : first;
    if (right.picture) return right as { picture: ImageBitmap; count: number };
    for (const count of counts.toReversed()) {
      const known = this.#strips.get(`${media.id}/${count}`);
      if (known?.picture) return known as { picture: ImageBitmap; count: number };
    }
    return null;
  }

  #get(media: Id, count: number): Strip {
    const key = `${media}/${count}`;
    const known = this.#strips.get(key);
    if (known) {
      // The ones used last are at the end.
      this.#strips.delete(key);
      this.#strips.set(key, known);
      return known;
    }
    const strip: Strip = { picture: null, count };
    this.#strips.set(key, strip);
    fetch(address(`strip/media:${media}?count=${count}&height=${HEIGHT}`))
      .then((answer) => (answer.ok ? answer.blob() : Promise.reject(answer.status)))
      .then(createImageBitmap)
      .then((picture) => {
        if (this.#strips.get(key) !== strip) return picture.close();
        strip.picture = picture;
        this.version++;
      })
      .catch(() => {});
    for (const [old, { picture }] of this.#strips) {
      if (this.#strips.size <= MOST) break;
      picture?.close();
      this.#strips.delete(old);
    }
    return strip;
  }

  /** What could not be made before may be there now. */
  retry(media: Id) {
    for (const [key, strip] of this.#strips) if (key.startsWith(`${media}/`) && !strip.picture) this.#strips.delete(key);
    this.version++;
  }

  forget() {
    for (const { picture } of this.#strips.values()) picture?.close();
    this.#strips.clear();
  }
}

export const strips = new Strips();
