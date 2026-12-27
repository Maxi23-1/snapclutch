// How long opening takes. The marks show up in the browser's own performance tools and in `timeline()`.

export function mark(step: string) {
  performance.mark(step);
}

/** Milliseconds since the page was asked for, by step. */
export const timeline = () => performance.getEntriesByType("mark").map(({ name, startTime }) => [name, Math.round(startTime)] as const);
