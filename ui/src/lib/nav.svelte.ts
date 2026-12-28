// Where the user is, with a way back.

import type { Id } from "./api";

export type Page = "library" | "editor" | "image" | "games" | "discover" | "settings";

export interface Route {
  page: Page;
  /** Library: `all`, `favorites`, `recordings`, `screenshots`, `exports`, `trash` or `album:<id>`. */
  shelf?: string;
  /** Library: the clip that is open over it. Image: the picture that is open. */
  clip?: Id;
  /** Library: the second that the open clip begins at. */
  at?: number;
  game?: Id;
  /** Settings: a section, and the setting in it to point at. */
  section?: string;
  setting?: string;
}

const LONGEST = 100;

class Nav {
  #trail = $state.raw<Route[]>([{ page: "library", shelf: "all" }]);
  #at = $state(0);
  /** Where each page was left, for the rail. */
  #last = new Map<Page, Route>();

  now = $derived(this.#trail[this.#at]);
  canBack = $derived(this.#at > 0);
  canForward = $derived(this.#at < this.#trail.length - 1);

  go(route: Route) {
    if (JSON.stringify(route) === JSON.stringify(this.now)) return;
    this.#trail = [...this.#trail.slice(0, this.#at + 1), route].slice(-LONGEST);
    this.#at = this.#trail.length - 1;
    this.#remember();
  }

  /** Changes the place without leaving a step to go back to. */
  replace(route: Route) {
    this.#trail = this.#trail.with(this.#at, route);
    this.#remember();
  }

  /** To a page as it was left, or to its beginning if it is open already. */
  open(page: Page) {
    this.go(this.now.page === page ? { page } : (this.#last.get(page) ?? { page }));
  }

  back() {
    if (this.canBack) this.#at--;
    this.#remember();
  }

  forward() {
    if (this.canForward) this.#at++;
    this.#remember();
  }

  #remember() {
    const { clip: _, setting: __, at: ___, ...place } = this.now;
    this.#last.set(place.page, place);
  }
}

export const nav = new Nav();
