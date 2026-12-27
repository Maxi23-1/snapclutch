// What can be chosen, shared by the settings and by the games.

import type { Codec, EncoderKind, RecordSettings } from "../lib/api";
import { codecName, encoderName, span } from "../lib/format";
import { number, t } from "../lib/i18n.svelte";

export const LENGTHS = [15, 30, 60, 120, 180, 300, 600, 1200];
export const lengthOptions = (current: number) => [...new Set([...LENGTHS, current])].sort((a, b) => a - b).map((value) => ({ value, label: span(value) }));

/** For shortcuts and phrases, which can also save everything. */
export const clipLengths = (current: number | null) => [
  { value: null as number | null, label: t("hotkey.everything") },
  ...[...new Set([5, 10, 15, 30, 45, 60, 90, 120, 180, 300, 600, ...(current ? [current] : [])])].sort((a, b) => a - b).map((value) => ({ value, label: span(value) })),
];

export const heightOptions = () => [
  { value: 0, label: t("height.source") },
  ...[2160, 1440, 1080, 720, 480].map((value) => ({ value, label: `${value}p` })),
];
export const fpsOptions = () => [30, 60, 90, 120, 144].map((value) => ({ value, label: `${number(value)} fps` }));
export const codecOptions = (): { value: Codec; label: string }[] => (["h264", "hevc", "av1"] as const).map((value) => ({ value, label: codecName(value) }));
export const encoderOptions = (there: EncoderKind[]) => [
  { value: null as EncoderKind | null, label: t("encoder.auto") },
  ...[...new Set(there)].map((value) => ({ value, label: encoderName(value) })),
];

/** Bytes that this many seconds take. */
export const sizeOf = (record: Pick<RecordSettings, "bitrate">, seconds: number) => ((record.bitrate + 3 * 192) * 1000 * seconds) / 8;

/** The parts of a recording's settings that belong together on the screen. */
export const PARTS = {
  quality: ["automatic", "quality", "height", "fps", "bitrate", "codec", "encoder"],
  replaySeconds: ["replaySeconds"],
  audio: ["audio"],
  cursor: ["cursor"],
} as const satisfies Record<string, (keyof RecordSettings)[]>;
export type Part = keyof typeof PARTS;

export const differs = (own: RecordSettings | null, general: RecordSettings, keys: readonly (keyof RecordSettings)[]) =>
  own !== null && keys.some((key) => JSON.stringify(own[key]) !== JSON.stringify(general[key]));
