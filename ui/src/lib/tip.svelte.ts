// Small texts that say what a button does. One host shows them all.

export const tips = $state<{ shown: { text: string; keys: string; box: DOMRect; side: "below" | "end" } | null }>({ shown: null });

const FIRST = 450;
/** Moving on to the next button shows its text at once. */
const WARM = 400;
let timer: ReturnType<typeof setTimeout> | undefined;
let closed = 0;

export function tip(text: string, keys = "", side: "below" | "end" = "below") {
  return (node: HTMLElement) => {
    const open = () => (tips.shown = { text, keys, box: node.getBoundingClientRect(), side });
    const enter = (event: PointerEvent) => {
      if (event.pointerType === "touch" || event.buttons) return;
      clearTimeout(timer);
      timer = setTimeout(open, performance.now() - closed < WARM ? 0 : FIRST);
    };
    const focus = () => node.matches(":focus-visible") && open();
    const leave = () => {
      clearTimeout(timer);
      if (tips.shown) closed = performance.now();
      tips.shown = null;
    };
    node.addEventListener("pointerenter", enter);
    node.addEventListener("pointerleave", leave);
    node.addEventListener("pointerdown", leave);
    node.addEventListener("focus", focus);
    node.addEventListener("blur", leave);
    return () => {
      leave();
      node.removeEventListener("pointerenter", enter);
      node.removeEventListener("pointerleave", leave);
      node.removeEventListener("pointerdown", leave);
      node.removeEventListener("focus", focus);
      node.removeEventListener("blur", leave);
    };
  };
}
