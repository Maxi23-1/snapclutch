// The pulse of the recordings. Finding it takes a moment, so it is only done for those that somebody
// asks about.

import { call } from "../lib/bridge";

export interface Beats {
  bpm: number;
  /** Moment of every beat, in seconds of the recording. */
  beats: number[];
}

class Pulse {
  #known = $state.raw(new Map<string, Beats | null>());
  #coming = new Map<string, Promise<Beats | null>>();

  /** `undefined` while nobody knows yet, `null` if there is none. */
  of(media: string): Beats | null | undefined {
    return this.#known.get(media);
  }

  find(media: string): Promise<Beats | null> {
    const known = this.#known.get(media);
    if (known !== undefined) return Promise.resolve(known);
    const coming = this.#coming.get(media);
    if (coming) return coming;
    const search = call("sound_beats", { media })
      .then((found) => (found.bpm > 0 && found.beats.length > 3 ? found : null), () => null)
      .then((found) => {
        this.#known = new Map(this.#known).set(media, found);
        this.#coming.delete(media);
        return found;
      });
    this.#coming.set(media, search);
    return search;
  }

  forget() {
    this.#known = new Map();
  }
}

export const pulse = new Pulse();
