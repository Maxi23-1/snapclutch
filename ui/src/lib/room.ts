// How much fits onto the disk, and when that is a problem.

import type { RecordSettings, Storage } from "./api";

const GB = 1024 ** 3;
/** Below this a disk counts as nearly full, whatever is recorded. Windows gets slow then as well. */
const LITTLE = 10 * GB;
/** Some room stays free, so that the disk is never filled to the last byte. */
const USED = 0.9;

/** How many seconds of a recording fit, sound included. */
export const roomFor = (free: number, record: Pick<RecordSettings, "bitrate">) => (free * USED * 8) / ((record.bitrate + 3 * 192) * 1000);

export type FolderTrouble = "gone" | "locked" | "full";
export function troubleOf(storage: Storage, record: Pick<RecordSettings, "bitrate">): FolderTrouble | null {
  // A disk without a size is one that is not there.
  if (!storage.totalBytes) return "gone";
  if (storage.writable === false) return "locked";
  return storage.freeBytes < LITTLE || roomFor(storage.freeBytes, record) < 3600 ? "full" : null;
}
