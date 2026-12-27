// Taking a picture from a panel onto the sheet with the pointer.

import type { Point } from "../sheet";
import { studio } from "../studio.svelte";

const FAR = 5;

/** The place on the sheet under the pointer, or `null` next to it. */
export function placeUnder(x: number, y: number): Point | null {
  const room = document.querySelector<HTMLElement>('[data-tour="stage"]');
  const box = room?.getBoundingClientRect();
  if (!box || x < box.left || y < box.top || x > box.right || y > box.bottom) return null;
  return [(x - box.left - studio.view.x) / studio.scale, (y - box.top - studio.view.y) / studio.scale];
}

/** `use` gets no place if it was only clicked. */
export function carry(event: PointerEvent, what: { picture: string; title: string }, use: (at?: Point) => void) {
  if (event.button !== 0) return;
  const [x, y] = [event.clientX, event.clientY];
  let begun = false;
  const move = (event: PointerEvent) => {
    if (!begun && Math.hypot(event.clientX - x, event.clientY - y) < FAR) return;
    begun = true;
    studio.carried = { ...what, x: event.clientX, y: event.clientY };
  };
  const stop = () => {
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", stop);
    removeEventListener("keydown", key, true);
    studio.carried = null;
    (document.activeElement as HTMLElement | null)?.blur();
  };
  const up = (event: PointerEvent) => {
    stop();
    if (!begun) return use();
    const at = placeUnder(event.clientX, event.clientY);
    if (at) use(at);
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
export const byKey = (event: KeyboardEvent, use: () => void) => {
  if (event.key !== "Enter" && event.key !== " ") return;
  event.preventDefault();
  event.stopPropagation();
  use();
};
