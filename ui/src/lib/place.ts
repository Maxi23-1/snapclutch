// Puts something that floats next to what it belongs to, and keeps it inside the window.

export interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

const EDGE = 8;

export function place(node: HTMLElement, anchor: Box, { end = false, gap = 6 }: { end?: boolean; gap?: number } = {}) {
  const { offsetWidth: w, offsetHeight: h } = node;
  const fromEnd = end !== (document.documentElement.dir === "rtl");
  const x = fromEnd ? anchor.right - w : anchor.left;
  const below = anchor.bottom + gap;
  const above = anchor.top - gap - h;
  const y = below + h + EDGE <= innerHeight || above < EDGE ? below : above;
  node.style.left = `${Math.max(EDGE, Math.min(x, innerWidth - w - EDGE))}px`;
  node.style.top = `${Math.max(EDGE, Math.min(y, innerHeight - h - EDGE))}px`;
}

/** Places it now and whenever its size changes. */
export const placed = (anchor: () => Box, options: { end?: boolean; gap?: number } = {}) => (node: HTMLElement) => {
  const put = () => place(node, anchor(), options);
  put();
  const watcher = new ResizeObserver(put);
  watcher.observe(node);
  addEventListener("resize", put);
  return () => {
    watcher.disconnect();
    removeEventListener("resize", put);
  };
};
