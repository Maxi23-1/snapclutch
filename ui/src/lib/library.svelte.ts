// What the library shows, in which order, and what is chosen in it.

import type { ClipKind, Id, LibraryClip } from "./api";
import { app } from "./state.svelte";
import { nav } from "./nav.svelte";

export type Sort = "newest" | "oldest" | "longest" | "largest" | "title";
export type LengthRange = "short" | "medium" | "long";
export type DateRange = "today" | "week" | "month" | "year";

export interface Filter {
  text: string;
  games: Id[];
  kinds: ClipKind[];
  albums: Id[];
  favorites: boolean;
  length: LengthRange | null;
  date: DateRange | null;
}

export const NO_FILTER: Filter = { text: "", games: [], kinds: [], albums: [], favorites: false, length: null, date: null };

const LENGTHS: Record<LengthRange, [number, number]> = { short: [0, 30], medium: [30, 120], long: [120, Infinity] };

/** The first moment that still counts. */
function since(range: DateRange, now: number): number {
  const date = new Date(now);
  date.setHours(0, 0, 0, 0);
  if (range === "week") date.setDate(date.getDate() - 6);
  if (range === "month") date.setMonth(date.getMonth() - 1);
  if (range === "year") date.setFullYear(date.getFullYear() - 1);
  return date.getTime();
}

export function onShelf(clip: LibraryClip, shelf: string): boolean {
  if (shelf === "trash") return clip.trashed !== null;
  if (clip.trashed !== null) return false;
  if (shelf === "favorites") return clip.favorite;
  if (shelf === "recordings") return clip.kind === "recording";
  if (shelf === "screenshots") return clip.kind === "screenshot";
  if (shelf === "exports") return clip.kind === "export";
  if (shelf.startsWith("album:")) return clip.albums.includes(shelf.slice(6));
  return true;
}

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

export function find(clips: LibraryClip[], filter: Filter, gameName: (id: Id) => string, now = Date.now()): LibraryClip[] {
  const words = plain(filter.text).split(/\s+/).filter(Boolean);
  const from = filter.date ? since(filter.date, now) : 0;
  const [shortest, longest] = filter.length ? LENGTHS[filter.length] : [0, Infinity];
  return clips.filter((clip) => {
    if (filter.favorites && !clip.favorite) return false;
    if (filter.games.length && !filter.games.includes(clip.game ?? "")) return false;
    if (filter.kinds.length && !filter.kinds.includes(clip.kind)) return false;
    if (filter.albums.length && !filter.albums.some((album) => clip.albums.includes(album))) return false;
    if (filter.date && clip.created < from) return false;
    if (filter.length && (clip.kind === "screenshot" || clip.duration < shortest || clip.duration > longest)) return false;
    if (!words.length) return true;
    const text = plain(`${clip.title} ${clip.game ? gameName(clip.game) : ""} ${clip.markers.map((marker) => marker.label).join(" ")}`);
    return words.every((word) => text.includes(word));
  });
}

export function sort(clips: LibraryClip[], by: Sort): LibraryClip[] {
  // The library is kept with the newest first.
  if (by === "newest") return clips;
  if (by === "oldest") return clips.toReversed();
  if (by === "longest") return clips.toSorted((a, b) => b.duration - a.duration);
  if (by === "largest") return clips.toSorted((a, b) => b.bytes - a.bytes);
  return clips.toSorted((a, b) => a.title.localeCompare(b.title, undefined, { numeric: true }));
}

const SIZE = "library.size";
const SIDE = "library.side";

function remembered(name: string): string | null {
  try {
    return localStorage.getItem(name);
  } catch {
    return null;
  }
}
function remember(name: string, value: string) {
  try {
    localStorage.setItem(name, value);
  } catch {
    // Not worth a message: the next start has the usual size.
  }
}

class Library {
  filter = $state.raw<Filter>(NO_FILTER);
  sort = $state<Sort>("newest");
  /** Smallest width of a card. */
  #size = $state(Number(remembered(SIZE)) || 260);
  #side = $state(remembered(SIDE) !== "closed");
  chosen = $state.raw<Set<Id>>(new Set());
  /** Clip that the keyboard is on. */
  focus = $state<Id | null>(null);
  /** Where a stretch of chosen clips starts. */
  anchor: Id | null = null;
  /** Kept while other pages are open. */
  scroll = 0;

  shelf = $derived(nav.now.page === "library" ? (nav.now.shelf ?? "all") : "all");
  shown = $derived(
    sort(
      find(
        app.clips.filter((clip) => onShelf(clip, this.shelf)),
        this.filter,
        (id) => app.gameById.get(id)?.name ?? "",
      ),
      this.sort,
    ),
  );
  indexOf = $derived(new Map(this.shown.map((clip, at) => [clip.id, at])));
  filtered = $derived(this.filter !== NO_FILTER);
  byDay = $derived(this.sort === "newest" || this.sort === "oldest");

  get size() {
    return this.#size;
  }
  set size(value: number) {
    this.#size = value;
    remember(SIZE, String(value));
  }
  get side() {
    return this.#side;
  }
  set side(open: boolean) {
    this.#side = open;
    remember(SIDE, open ? "open" : "closed");
  }

  narrow(change: Partial<Filter>) {
    const next = { ...this.filter, ...change };
    this.filter = JSON.stringify(next) === JSON.stringify(NO_FILTER) ? NO_FILTER : next;
    this.scroll = 0;
  }

  /** What an action on `id` is about: everything chosen, or just this one if it is not among it. */
  about(id: Id): Id[] {
    return this.chosen.has(id) ? [...this.chosen] : [id];
  }

  toggle(id: Id) {
    const next = new Set(this.chosen);
    if (!next.delete(id)) next.add(id);
    this.chosen = next;
    this.anchor = id;
  }

  /** From the anchor to here, like every list on every system. */
  reach(id: Id, more = false) {
    const from = this.indexOf.get(this.anchor ?? id) ?? 0;
    const to = this.indexOf.get(id) ?? 0;
    const stretch = this.shown.slice(Math.min(from, to), Math.max(from, to) + 1).map((clip) => clip.id);
    this.chosen = new Set([...(more ? this.chosen : []), ...stretch]);
  }

  all() {
    this.chosen = new Set(this.shown.map((clip) => clip.id));
  }

  clear() {
    this.chosen = new Set();
    this.anchor = null;
  }
}

export const library = new Library();
