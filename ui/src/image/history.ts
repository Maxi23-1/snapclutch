// Undo and redo. What is kept shares everything that did not change, so a step costs next to nothing.

const LONGEST = 2000;

export class History<T> {
  #past: T[] = [];
  #future: T[] = [];
  #now: T;
  /** What it was before the change that is still going on. */
  #before: T | null = null;

  constructor(now: T) {
    this.#now = now;
  }

  get now() {
    return this.#now;
  }
  get canUndo() {
    return this.#past.length > 0 || this.#before !== null;
  }
  get canRedo() {
    return this.#future.length > 0;
  }
  /** Something is being dragged and has not been let go. */
  get isOpen() {
    return this.#before !== null;
  }

  /** With `done` false the step stays open, and everything until `settle` becomes one. */
  change(next: T, done = true) {
    if (next === this.#now && !(done && this.#before !== null)) return;
    this.#before ??= this.#now;
    this.#now = next;
    if (done) this.settle();
  }

  /** Ends an open step. `keep` false takes it back. */
  settle(keep = true) {
    if (this.#before === null) return;
    const before = this.#before;
    this.#before = null;
    if (!keep) return void (this.#now = before);
    if (before === this.#now) return;
    this.#past.push(before);
    if (this.#past.length > LONGEST) this.#past.shift();
    this.#future = [];
  }

  undo(): T {
    this.settle();
    const last = this.#past.pop();
    if (last === undefined) return this.#now;
    this.#future.push(this.#now);
    return (this.#now = last);
  }

  redo(): T {
    if (this.#before !== null) this.settle();
    const next = this.#future.pop();
    if (next === undefined) return this.#now;
    this.#past.push(this.#now);
    return (this.#now = next);
  }

  /** Everything that undo and redo can still bring back. */
  all(): T[] {
    return [...this.#past, this.#now, ...this.#future, ...(this.#before === null ? [] : [this.#before])];
  }
}
