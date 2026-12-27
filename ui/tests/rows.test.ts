import { expect, test } from "bun:test";
import type { LibraryClip } from "../src/lib/api";
import { dayAt, layout, visible, walk, within, type Shape } from "../src/lib/rows";

const HOUR = 3_600_000;
const noon = new Date(2026, 11, 24, 12).getTime();
/** Clips per day, newest first. */
const clips = (...days: number[]) =>
  days.flatMap((count, day) => Array.from({ length: count }, (_, at) => ({ id: `${day}-${at}`, created: noon - day * 24 * HOUR - at * 60_000 }) as LibraryClip));
const shape: Shape = { columns: 3, card: 100, day: 40, gap: 10, between: 20 };

test("every day starts a row and has a heading", () => {
  const { rows, height } = layout(clips(4, 1), shape, true);
  expect(rows.map((row) => [row.type, row.top])).toEqual([["day", 0], ["clips", 40], ["clips", 150], ["day", 280], ["clips", 320]]);
  expect(height).toBe(420);
});

test("without days the rows are full", () => {
  expect(layout(clips(4, 3), shape, false).rows.map((row) => row.clips.length)).toEqual([3, 3, 1]);
});

test("only rows that touch the view are drawn", () => {
  const { rows } = layout(clips(...Array(400).fill(25)), shape, true);
  const shown = visible(rows, 50_000, 50_800);
  expect(shown.length).toBeLessThan(12);
  expect(shown[0].top).toBeLessThanOrEqual(50_000);
  expect(shown.at(-1)!.top).toBeLessThanOrEqual(50_800);
  expect(visible([], 0, 100)).toEqual([]);
});

test("the heading above a place is found", () => {
  const { rows } = layout(clips(4, 1), shape, true);
  expect(dayAt(rows, 200)?.top).toBe(0);
  expect(dayAt(rows, 330)?.top).toBe(280);
  expect(dayAt([], 10)).toBeNull();
});

test("up and down stay in the column and pass headings", () => {
  const plan = layout(clips(4, 2), shape, true);
  expect(walk(plan, 1, "down", 1)).toBe(3);
  expect(walk(plan, 3, "down", 1)).toBe(4);
  expect(walk(plan, 5, "up", 1)).toBe(3);
  expect(walk(plan, 0, "up", 1)).toBe(0);
  expect(walk(plan, 5, "down", 1)).toBe(5);
  expect(walk(plan, 0, "pageDown", 9)).toBe(4);
  expect(walk(plan, 5, "right", 1)).toBe(5);
});

test("a rectangle finds the cards under it", () => {
  const { rows } = layout(clips(6), shape, true);
  // 320 wide: cells of 100 with 10 between.
  expect(within(rows, shape, 320, { left: 105, top: 60, right: 215, bottom: 160 })).toEqual([1, 4]);
  expect(within(rows, shape, 320, { left: 101, top: 60, right: 109, bottom: 70 })).toEqual([]);
});
