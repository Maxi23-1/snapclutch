// Colours of the clips. Quiet ones, because the pictures should stand out, and apart enough to tell the
// tracks from each other in both themes. The ink on top of them is dark.

/** For sound tracks, by the number that the project holds. */
export const COLORS = ["#7fa3b8", "#b39ac7", "#86b39a", "#c79f86", "#a9ad78", "#c48fa4", "#8f9fcf", "#7fb3b0"];
export const colorOf = (color: number) => COLORS[((color % COLORS.length) + COLORS.length) % COLORS.length];

/** For clips without pictures of their own. */
export const TEXT = "#d8cfb8";
export const ADJUST = "#a3a8b8";

export const INK = "#0f1113";
