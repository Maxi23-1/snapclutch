// Taking something from the side panel to the timeline with the pointer.

import { editor, type Carried } from "./editor.svelte";
import { ui, type Landing } from "./ui.svelte";

const FAR = 5;

/** `drop` is told where it landed. `click` runs if it was never moved. */
export function carry(event: PointerEvent, what: Omit<Carried, "x" | "y">, drop: (at: Landing) => void, click?: () => void) {
  if (event.button !== 0) return;
  // Buttons on a card have work of their own.
  if ((event.target as Element).closest("button, input") !== event.currentTarget && (event.target as Element).closest("button, input")) return;
  const [x, y] = [event.clientX, event.clientY];
  let begun = false;
  const move = (event: PointerEvent) => {
    if (!begun && Math.hypot(event.clientX - x, event.clientY - y) < FAR) return;
    if (!begun) document.body.style.cursor = "grabbing";
    begun = true;
    editor.carried = { ...what, x: event.clientX, y: event.clientY };
  };
  const stop = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", stop);
    removeEventListener("keydown", key, true);
    document.body.style.cursor = "";
    editor.carried = null;
    // Taken with the mouse, it must not keep the keys. The space bar is for playing.
    (document.activeElement as HTMLElement | null)?.blur();
  };
  const up = () => {
    const at = begun ? ui.target() : null;
    stop();
    if (at) drop(at);
    else if (!begun) click?.();
  };
  const key = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.stopPropagation();
    stop();
  };
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", stop);
  addEventListener("keydown", key, true);
}
