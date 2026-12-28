// Small texts that say what a button does. One host shows them all.

interface Tip {
  text: string;
  keys: string;
  box: DOMRect;
  side: "below" | "end";
}

class Tips {
  shown = $state.raw<Tip | null>(null);
}
export const tips = new Tips();

const FIRST = 450;
/** Moving on to the next button shows its text at once. */
const WARM = 400;
let timer: ReturnType<typeof setTimeout> | undefined;
let closed = 0;
/** The button that the text belongs to. */
let owner: HTMLElement | null = null;

export function tip(text: string, keys = "", side: "below" | "end" = "below") {
  return (node: HTMLElement) => {
    const open = () => {
      owner = node;
      tips.shown = { text, keys, box: node.getBoundingClientRect(), side };
    };
    const enter = (event: PointerEvent) => {
      if (event.pointerType === "touch" || event.buttons) return;
      clearTimeout(timer);
      owner = node;
      timer = setTimeout(open, performance.now() - closed < WARM ? 0 : FIRST);
    };
    const focus = () => node.matches(":focus-visible") && open();
    const leave = () => {
      clearTimeout(timer);
      if (tips.shown) closed = performance.now();
      tips.shown = owner = null;
    };
    // Something about the button changed while its text is there.
    if (owner === node && tips.shown) queueMicrotask(() => owner === node && tips.shown && open());
    node.addEventListener("pointerenter", enter);
    node.addEventListener("pointerleave", leave);
    node.addEventListener("pointerdown", leave);
    node.addEventListener("focus", focus);
    node.addEventListener("blur", leave);
    return () => {
      // A button may go in the middle of drawing, where nothing can be changed yet.
      if (owner === node) queueMicrotask(() => !node.isConnected && owner === node && leave());
      node.removeEventListener("pointerenter", enter);
      node.removeEventListener("pointerleave", leave);
      node.removeEventListener("pointerdown", leave);
      node.removeEventListener("focus", focus);
      node.removeEventListener("blur", leave);
    };
  };
}
