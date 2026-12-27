// Finds what has the same colour as a place in a picture, for the fill bucket and for cutting out a background.

import type { Cut } from "./sheet";

/** Colours a little further away are taken in part, so that edges stay smooth. */
const SOFT = 0.07;

/** 0 is the same, 1 is black and white. Close to how different two colours look. */
export function differs(data: Uint8ClampedArray, a: number, r: number, g: number, b: number, alpha: number): number {
  const there = data[a + 3];
  if (there < 8 || alpha < 8) return there < 8 && alpha < 8 ? 0 : 1;
  const [dr, dg, db] = [data[a] - r, data[a + 1] - g, data[a + 2] - b];
  return Math.sqrt(2 * dr * dr + 4 * dg * dg + 3 * db * db) / 765 + Math.abs(there - alpha) / 510;
}

/** How much of each pixel belongs to it, 0 to 255. */
export function similar(data: Uint8ClampedArray, width: number, height: number, cut: Cut): Uint8ClampedArray {
  const [x, y] = [Math.min(width - 1, Math.floor(cut.x * width)), Math.min(height - 1, Math.floor(cut.y * height))];
  const mask = new Uint8ClampedArray(width * height);
  const start = (y * width + x) * 4;
  const [r, g, b, alpha] = [data[start], data[start + 1], data[start + 2], data[start + 3]];
  // From nothing but the same to half of all colours.
  const reach = 0.004 + cut.tolerance * 0.55;
  const soft = Math.min(SOFT, reach);
  const share = (at: number) => {
    const far = differs(data, at * 4, r, g, b, alpha);
    return far <= reach ? 255 : far < reach + soft ? 255 * (1 - (far - reach) / soft) : 0;
  };
  if (cut.everywhere) {
    for (let at = 0; at < mask.length; at++) mask[at] = share(at);
    return mask;
  }
  const seen = new Uint8Array(width * height);
  const waiting: number[] = [y * width + x];
  while (waiting.length) {
    const from = waiting.pop()!;
    if (seen[from]) continue;
    const row = from - (from % width);
    // As far as the row goes on, and then into the rows above and below where something new begins.
    let left = from;
    while (left >= row && !seen[left]) {
      const value = share(left);
      mask[left] = value;
      seen[left] = 1;
      if (value < 255) break;
      left--;
    }
    let right = from + 1;
    while (right < row + width && !seen[right]) {
      const value = share(right);
      mask[right] = value;
      seen[right] = 1;
      if (value < 255) break;
      right++;
    }
    for (const next of [-width, width]) {
      let open = false;
      for (let at = Math.max(row, left); at < Math.min(right + 1, row + width); at++) {
        const there = at + next;
        if (there < 0 || there >= seen.length || mask[at] < 255) {
          open = false;
          continue;
        }
        if (seen[there]) open = false;
        else if (!open) {
          waiting.push(there);
          open = true;
        }
      }
    }
  }
  return mask;
}

/** The part of a mask that is not empty. */
export function filled(mask: Uint8ClampedArray, width: number, height: number): { x: number; y: number; width: number; height: number } | null {
  let [left, top, right, bottom] = [width, -1, -1, -1];
  for (let y = 0; y < height; y++) {
    const row = y * width;
    let first = 0;
    while (first < width && !mask[row + first]) first++;
    if (first === width) continue;
    let last = width - 1;
    while (!mask[row + last]) last--;
    if (top < 0) top = y;
    bottom = y;
    left = Math.min(left, first);
    right = Math.max(right, last);
  }
  return top < 0 ? null : { x: left, y: top, width: right - left + 1, height: bottom - top + 1 };
}
