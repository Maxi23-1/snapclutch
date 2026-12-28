// Bookmarks: moments in a recording that somebody wants to find again.

import type { Marker } from "./api";

/** A key is pressed after something happened, so more of what came before belongs to it. */
export const BEFORE = 20;
export const AFTER = 10;

/** The next one, or the one before. Right after passing one, "before" means the one before that. */
export function nextMark(markers: Marker[], now: number, way: 1 | -1): number | undefined {
  const times = markers.map((marker) => marker.at).sort((a, b) => a - b);
  return way > 0 ? times.find((at) => at > now + 0.05) : times.findLast((at) => at < now - 1);
}

/** The seconds around a moment, inside of what there is. */
export const around = (at: number, duration: number): [from: number, to: number] => [Math.max(0, at - BEFORE), Math.min(duration, at + AFTER)];
