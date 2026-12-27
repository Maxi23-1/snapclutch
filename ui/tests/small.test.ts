import { expect, test } from "bun:test";
import { rulerStep, rulerTimes } from "../src/lib/ruler";
import { fileName } from "../src/settings/fileName";

test("ruler labels never touch each other", () => {
  for (const pixels of [0.01, 0.4, 3, 29, 160]) expect(rulerStep(pixels) * pixels).toBeGreaterThanOrEqual(pixels < 0.02 ? 30 : 72);
  expect(rulerTimes(0.9, 3.1, 1)).toEqual([1, 2, 3]);
  expect(rulerTimes(0, 0.5, 0.2)).toEqual([0, 0.2, 0.4]);
});

test("file names are made of their pieces and are safe", () => {
  const at = new Date(2026, 11, 24, 9, 5, 7);
  expect(fileName("{game} {date} {time}", { game: "A: B?" }, at)).toBe("A- B- 2026-12-24 09-05-07");
  expect(fileName("{title}  {nonsense}", { title: "Hi" }, at)).toBe("Hi {nonsense}");
});
