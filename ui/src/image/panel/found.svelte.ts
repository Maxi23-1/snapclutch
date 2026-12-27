// What was searched for stays while other panels are open.

import type { AppError, ImageHit } from "../../lib/api";
import { call } from "../../lib/bridge";

class Found {
  query = $state("");
  asked = $state("");
  hits = $state.raw<ImageHit[]>([]);
  loading = $state(false);
  error = $state.raw<AppError | null>(null);
  #next: number | null = 0;
  #turn = 0;

  async search() {
    this.asked = this.query.trim();
    this.hits = [];
    this.error = null;
    this.#next = this.asked ? 0 : null;
    this.loading = false;
    this.#turn++;
    await this.more();
  }

  async more() {
    if (this.loading || this.#next === null || !this.asked) return;
    const turn = this.#turn;
    this.loading = true;
    try {
      const page = await call("search_images", { query: this.asked, page: this.#next });
      // Another search may have begun.
      if (turn !== this.#turn) return;
      const known = new Set(this.hits.map((hit) => `${hit.source} ${hit.id}`));
      this.hits = [...this.hits, ...page.hits.filter((hit) => !known.has(`${hit.source} ${hit.id}`))];
      this.#next = page.next;
    } catch (error) {
      if (turn !== this.#turn) return;
      this.error = error as AppError;
      this.#next = null;
    }
    this.loading = false;
  }
}
export const found = new Found();
