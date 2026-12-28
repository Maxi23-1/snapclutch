// Shortcuts as text, such as `Ctrl+Shift+KeyA`, and the way people know them.

import { MODIFIERS, buttonOf, held } from "./chord";
import { t } from "./i18n.svelte";
import { app } from "./state.svelte";

const NAMES: Record<string, string> = {
  Escape: "Esc",
  Backquote: "`",
  Minus: "-",
  Equal: "=",
  BracketLeft: "[",
  BracketRight: "]",
  Backslash: "\\",
  Semicolon: ";",
  Quote: "'",
  Comma: ",",
  Period: ".",
  Slash: "/",
  IntlBackslash: "<",
  ArrowUp: "↑",
  ArrowDown: "↓",
  ArrowLeft: "←",
  ArrowRight: "→",
  NumpadAdd: "Num +",
  NumpadSubtract: "Num -",
  NumpadMultiply: "Num *",
  NumpadDivide: "Num /",
  NumpadDecimal: "Num .",
  NumpadEnter: "Num ↵",
  Enter: "↵",
  Backspace: "⌫",
  Delete: "Del",
  Insert: "Ins",
  PageUp: "PgUp",
  PageDown: "PgDn",
};

export function keyParts(keys: string): string[] {
  if (!keys) return [];
  const mac = app.platform === "macos";
  return keys.split("+").map((part) => {
    if (part === "Meta") return mac ? "⌘" : app.platform === "windows" ? "Win" : "Super";
    if (mac && part === "Alt") return "⌥";
    if (part.startsWith("Key")) return part.slice(3);
    if (part.startsWith("Digit")) return part.slice(5);
    if (/^Numpad\d$/.test(part)) return `Num ${part.slice(6)}`;
    if (part === "MouseMiddle") return t("keys.mouse", { n: 3 });
    if (/^Mouse\d$/.test(part)) return t("keys.mouse", { n: part.slice(5) });
    return NAMES[part] ?? part;
  });
}

function withModifiers(event: KeyboardEvent | MouseEvent, code: string): string {
  return [...held(event), code].join("+");
}

/** What a key press stands for, or `null` while only modifiers are down. */
export function fromKeyboard(event: KeyboardEvent): string | null {
  if (MODIFIERS.includes(event.key) || !event.code) return null;
  return withModifiers(event, event.code);
}

export function fromMouse(event: MouseEvent): string | null {
  const button = buttonOf(event);
  return button ? withModifiers(event, button) : null;
}

/** The key that commands inside the window go with. */
export const commandKey = (event: KeyboardEvent | MouseEvent) => (app.platform === "macos" ? event.metaKey : event.ctrlKey);
export const commandName = () => (app.platform === "macos" ? "Meta" : "Ctrl");

/** Ctrl+F and / lead to the search field of the page, for `{@attach searchKey}`. */
export function searchKey(field: HTMLInputElement) {
  const onkeydown = (event: KeyboardEvent) => {
    if (!(commandKey(event) && event.code === "KeyF") && (event.key !== "/" || isTyping(event))) return;
    event.preventDefault();
    field.focus();
    field.select();
  };
  addEventListener("keydown", onkeydown);
  return () => removeEventListener("keydown", onkeydown);
}

export const isTyping = (event: Event) => {
  const target = event.target as HTMLElement | null;
  return !!target?.closest?.("textarea, [contenteditable=true], input:not([type=range]):not([type=checkbox])");
};
