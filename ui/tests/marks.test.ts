import { expect, test } from "bun:test";
import type { Marker } from "../src/lib/api";
import { Chord, sameKeys } from "../src/lib/chord";
import { around, nextMark } from "../src/lib/marks";

const marks: Marker[] = [40, 10, 25].map((at) => ({ at, label: "" }));

test("bookmarks are walked through by time, whatever order they were made in", () => {
  expect(nextMark(marks, 0, 1)).toBe(10);
  expect(nextMark(marks, 10, 1)).toBe(25);
  expect(nextMark(marks, 40, 1)).toBeUndefined();
  expect(nextMark(marks, 40, -1)).toBe(25);
  expect(nextMark(marks, 25.5, -1)).toBe(10);
  expect(nextMark(marks, 10, -1)).toBeUndefined();
});

test("a clip around a bookmark stays inside of the recording", () => {
  expect(around(60, 100)).toEqual([40, 70]);
  expect(around(5, 100)).toEqual([0, 15]);
  expect(around(98, 100)).toEqual([78, 100]);
});

const key = (code: string, held: Partial<KeyboardEvent> = {}, name = code) => ({ code, key: name, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...held }) as KeyboardEvent;

test("a shortcut can be several keys, and only grows while they are held", () => {
  const chord = new Chord();
  chord.press(key("ControlLeft", { ctrlKey: true }, "Control"));
  expect([chord.keys, chord.isFull]).toEqual(["Ctrl", false]);
  chord.press(key("KeyA", { ctrlKey: true }));
  chord.press(key("KeyA", { ctrlKey: true }));
  chord.press(key("KeyS", { ctrlKey: true }));
  expect([chord.keys, chord.isFull]).toEqual(["Ctrl+KeyA+KeyS", true]);
  chord.release(key("KeyS"));
  expect(chord.keys).toBe("Ctrl+KeyA+KeyS");
});

test("the order of the keys does not make another shortcut", () => {
  expect(sameKeys("Ctrl+KeyA+KeyS", "KeyS+Ctrl+KeyA")).toBe(true);
  expect(sameKeys("Ctrl+KeyA", "Ctrl+KeyS")).toBe(false);
});
