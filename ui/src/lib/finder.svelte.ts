// Looks for something in several places at once. Each place answers when it is ready.

import type { AppError, Hit, SearchPage, SourceId, SourceInfo } from "./api";
import { call } from "./bridge";
import { app } from "./state.svelte";

export interface Shelf {
  source: SourceInfo;
  hits: Hit[];
  next: number | null;
  loading: boolean;
  error: AppError | null;
}

export const isLink = (text: string) => /^(https?:\/\/|www\.)\S+$/i.test(text.trim());

class Finder {
  sources = $state.raw<SourceInfo[]>([]);
  query = $state("");
  /** What the results are for. */
  asked = $state("");
  only = $state<SourceId | null>(null);
  video = $state(false);
  shelves = $state.raw<Shelf[]>([]);
  link = $state.raw<{ title: string; hits: Hit[] } | null>(null);
  linkError = $state.raw<AppError | null>(null);
  resolving = $state(false);
  #turn = 0;

  /** Places that can be searched for what is wanted. The others only take links. */
  searchable = $derived(this.sources.filter((source) => source.hasSearch && (!this.video || source.hasVideo)));
  linkOnly = $derived(this.sources.filter((source) => !source.hasSearch));

  async open() {
    if (!this.sources.length) this.sources = await call("sources");
  }

  search() {
    const query = this.query.trim();
    if (!query) return this.clear();
    if (isLink(query)) return this.#resolve(query);
    this.link = this.linkError = null;
    this.asked = query;
    const turn = ++this.#turn;
    this.shelves = this.searchable.map((source) => ({ source, hits: [], next: 0, loading: false, error: null }));
    for (const { source } of this.shelves) this.more(source.id, turn);
  }

  async more(id: SourceId, turn = this.#turn) {
    const shelf = this.shelves.find((one) => one.source.id === id);
    if (!shelf || shelf.loading || shelf.next === null) return;
    const change = (what: Partial<Shelf>) => {
      // The answer may belong to a search that was already replaced.
      if (turn === this.#turn) this.shelves = this.shelves.map((one) => (one.source.id === id ? { ...one, ...what } : one));
    };
    change({ loading: true, error: null });
    try {
      const page: SearchPage = await call("search", { source: id, query: this.asked, page: shelf.next });
      change({ loading: false, hits: [...shelf.hits, ...page.hits], next: page.next });
    } catch (error) {
      if ((error as AppError).kind === "needsTools") app.toolsReady = false;
      change({ loading: false, error: error as AppError });
    }
  }

  async #resolve(url: string) {
    const turn = ++this.#turn;
    this.shelves = [];
    this.link = this.linkError = null;
    this.asked = "";
    this.resolving = true;
    try {
      const link = await call("resolve", { url: url.startsWith("www.") ? `https://${url}` : url });
      if (turn === this.#turn) this.link = link;
    } catch (error) {
      if ((error as AppError).kind === "needsTools") app.toolsReady = false;
      if (turn === this.#turn) this.linkError = error as AppError;
    }
    this.resolving = false;
  }

  clear() {
    this.#turn++;
    this.query = this.asked = "";
    this.shelves = [];
    this.link = this.linkError = null;
    this.resolving = false;
  }
}

export const finder = new Finder();
