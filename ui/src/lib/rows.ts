// Where every row of the library lies, so that only the ones in view have to exist.

import type { LibraryClip } from "./api";
import { dayOf } from "./format";

export type Row =
  | { type: "day"; key: string; at: number; clips: LibraryClip[]; top: number; height: number }
  | { type: "clips"; key: string; first: number; clips: LibraryClip[]; top: number; height: number };

export interface Shape {
  columns: number;
  card: number;
  day: number;
  gap: number;
  /** Extra room above every day but the first. */
  between: number;
}

export interface Layout {
  rows: Row[];
  height: number;
  /** Row of each clip, by its place in the list. */
  rowOf: Int32Array;
}

/** `clips` must be sorted already. With `byDay` every day starts a row of its own. */
export function layout(clips: LibraryClip[], shape: Shape, byDay: boolean): Layout {
  const rows: Row[] = [];
  const rowOf = new Int32Array(clips.length);
  let top = 0;
  let from = 0;
  while (from < clips.length) {
    let to = clips.length;
    if (byDay) {
      const day = dayOf(clips[from].created);
      to = from + 1;
      while (to < clips.length && dayOf(clips[to].created) === day) to++;
      if (from) top += shape.between;
      rows.push({ type: "day", key: `day ${day}`, at: clips[from].created, clips: clips.slice(from, to), top, height: shape.day });
      top += shape.day;
    }
    for (let first = from; first < to; first += shape.columns) {
      const last = Math.min(to, first + shape.columns);
      rowOf.fill(rows.length, first, last);
      rows.push({ type: "clips", key: clips[first].id, first, clips: clips.slice(first, last), top, height: shape.card });
      top += shape.card + shape.gap;
    }
    from = to;
  }
  return { rows, height: Math.max(0, top - shape.gap), rowOf };
}

/** The first row that reaches below `top`. */
function rowAt(rows: Row[], top: number): number {
  let low = 0;
  let high = rows.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (rows[middle].top + rows[middle].height < top) low = middle + 1;
    else high = middle;
  }
  return low;
}

/** Rows that touch the stretch from `top` to `bottom`. */
export function visible(rows: Row[], top: number, bottom: number): Row[] {
  const first = rowAt(rows, top);
  let end = first;
  while (end < rows.length && rows[end].top <= bottom) end++;
  return rows.slice(first, end);
}

/** The day that the clips at this height belong to. */
export function dayAt(rows: Row[], top: number): Extract<Row, { type: "day" }> | null {
  for (let at = Math.min(rowAt(rows, top), rows.length - 1); at >= 0; at--) {
    const row = rows[at];
    if (row.type === "day" && row.top <= top) return row;
  }
  return null;
}

export type Step = "left" | "right" | "up" | "down" | "home" | "end" | "pageUp" | "pageDown";

/** The clip that a key leads to, starting at `from`. Up and down stay in the column, across days too. */
export function walk({ rows, rowOf }: Layout, from: number, step: Step, page: number): number {
  const last = rowOf.length - 1;
  if (step === "left") return Math.max(0, from - 1);
  if (step === "right") return Math.min(last, from + 1);
  if (step === "home") return 0;
  if (step === "end") return last;
  const down = step === "down" || step === "pageDown";
  let left = step === "pageUp" || step === "pageDown" ? page : 1;
  let at = rowOf[from];
  let row = rows[at] as Extract<Row, { type: "clips" }>;
  const column = from - row.first;
  while (left > 0) {
    do at += down ? 1 : -1;
    while (rows[at]?.type === "day");
    const next = rows[at];
    if (!next || next.type !== "clips") break;
    row = next;
    left--;
  }
  return row.first + Math.min(column, row.clips.length - 1);
}

/** The clips whose pictures touch a rectangle, for choosing many with the pointer. */
export function within(
  rows: Row[],
  shape: Shape,
  width: number,
  box: { left: number; top: number; right: number; bottom: number },
): number[] {
  const step = (width + shape.gap) / shape.columns;
  const cell = step - shape.gap;
  const found: number[] = [];
  for (const row of visible(rows, box.top, box.bottom)) {
    if (row.type !== "clips") continue;
    row.clips.forEach((_, column) => {
      const left = column * step;
      if (left <= box.right && left + cell >= box.left) found.push(row.first + column);
    });
  }
  return found;
}
