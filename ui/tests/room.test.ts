import { expect, test } from "bun:test";
import type { Storage } from "../src/lib/api";
import { roomFor, troubleOf } from "../src/lib/room";

const GB = 1024 ** 3;
const record = { bitrate: 20_000 };
const disk = (free: number, change: Partial<Storage> = {}): Storage => ({ clipsBytes: 0, trashBytes: 0, cacheBytes: 0, freeBytes: free * GB, totalBytes: 900 * GB, folder: "D:\\Clips", ...change });

test("what fits onto the disk follows from the quality", () => {
  // 20 Mbit/s and three sounds are about 9.3 GB in an hour.
  expect(roomFor(100e9, record) / 3600).toBeCloseTo(9.7, 1);
  expect(roomFor(100e9, { bitrate: 80_000 })).toBeLessThan(roomFor(100e9, record) / 3.8);
  expect(roomFor(0, record)).toBe(0);
});

test("a folder is only complained about for a reason", () => {
  expect(troubleOf(disk(200), record)).toBeNull();
  expect(troubleOf(disk(200, { writable: true }), record)).toBeNull();
  expect(troubleOf(disk(5), record)).toBe("full");
  // Less than an hour in a very high quality, on a disk that would do otherwise.
  expect(troubleOf(disk(20), record)).toBeNull();
  expect(troubleOf(disk(20), { bitrate: 80_000 })).toBe("full");
  expect(troubleOf(disk(200, { writable: false }), record)).toBe("locked");
  expect(troubleOf(disk(0, { totalBytes: 0, writable: false }), record)).toBe("gone");
});
