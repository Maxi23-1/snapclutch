// Shortcuts made of several keys that are held down at once.

export const MODIFIERS = ["Control", "Shift", "Alt", "Meta", "AltGraph"];

export const held = (event: KeyboardEvent | MouseEvent) => [event.ctrlKey && "Ctrl", event.shiftKey && "Shift", event.altKey && "Alt", event.metaKey && "Meta"].filter((name) => name !== false);

/** Middle and side buttons can be shortcuts. Left and right have work to do. */
export const buttonOf = (event: MouseEvent): string | null => ({ 1: "MouseMiddle", 3: "Mouse4", 4: "Mouse5" })[event.button] ?? null;

/** The most keys at once, besides the modifiers. Many keyboards cannot tell of more. */
const MOST = 4;

/** Collects keys that are held down together, until the first of them is let go. */
export class Chord {
  #codes: string[] = [];
  #modifiers = "";

  /** Modifiers alone show up as well, but are no shortcut yet. */
  get keys() {
    return [this.#modifiers, ...this.#codes].filter(Boolean).join("+");
  }
  get isFull() {
    return this.#codes.length > 0;
  }

  press(event: KeyboardEvent | MouseEvent) {
    // What is held only grows, since fingers do not leave the keys all at once.
    this.#modifiers = held(event).join("+");
    const code = "code" in event ? (MODIFIERS.includes(event.key) ? null : event.code) : buttonOf(event);
    if (code && !this.#codes.includes(code) && this.#codes.length < MOST) this.#codes.push(code);
  }
  /** For modifiers that are let go before there was anything else. */
  release(event: KeyboardEvent) {
    if (!this.isFull) this.press(event);
  }
}

/** The order in which keys are named makes no difference. */
export const sameKeys = (a: string, b: string) => a.split("+").sort().join("+") === b.split("+").sort().join("+");
