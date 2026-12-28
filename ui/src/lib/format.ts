// Numbers, sizes and times the way people read them.

import { locale, maybe, number, t, tn } from "./i18n.svelte";
import type { Codec, EncoderKind } from "./api";
import { dayOf } from "./day";

const KB = 1024;

/** Keeps a number in front of its Latin unit where people read from the right. */
const together = (text: string) => (document.documentElement.dir === "rtl" ? `\u2068${text}\u2069` : text);

/** Sizes as Windows and Discord count them. */
export const bytes = (value: number) => together(size(value));

function size(value: number): string {
  if (Math.round(value / KB) < KB) return t("unit.kb", { n: number(value / KB) });
  const mb = value / KB / KB;
  if (mb < 1000) return t("unit.mb", { n: number(mb, mb < 100 ? 1 : 0) });
  const gb = mb / KB;
  return gb < 1000 ? t("unit.gb", { n: number(gb, gb < 100 ? 1 : 0) }) : t("unit.tb", { n: number(gb / KB, 1) });
}

/** A limit in megabytes: `20 MB`, `1 GB`. */
export const megabytes = (mb: number) => bytes(mb * KB * KB);

const two = (value: number) => String(value).padStart(2, "0");

/** `0:30`, `1:04:10` */
export function clock(seconds: number): string {
  const whole = Math.max(0, Math.round(seconds));
  const minutes = Math.floor(whole / 60);
  if (minutes < 60) return `${minutes}:${two(whole % 60)}`;
  return `${Math.floor(minutes / 60)}:${two(minutes % 60)}:${two(whole % 60)}`;
}

/** `0:30.25`, for finding an exact place. */
export function fine(seconds: number): string {
  const hundredths = Math.max(0, Math.round(seconds * 100));
  return `${clock(Math.floor(hundredths / 100))}.${two(hundredths % 100)}`;
}

/** `30 seconds`, `2 minutes`, `1 minute 30 seconds` */
export function span(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  const rest = Math.round(seconds % 60);
  if (!minutes) return tn("time.seconds", rest);
  if (!rest) return tn("time.minutes", minutes);
  return `${tn("time.minutes", minutes)} ${tn("time.seconds", rest)}`;
}

/** `30 s`, `2 min` */
export function shortSpan(seconds: number): string {
  if (seconds < 60) return t("unit.s", { n: number(seconds) });
  return seconds % 60 ? clock(seconds) : t("unit.min", { n: number(seconds / 60) });
}

const formats = new Map<string, Intl.DateTimeFormat>();
function format(options: Intl.DateTimeFormatOptions, at: number): string {
  const key = locale() + JSON.stringify(options);
  let found = formats.get(key);
  if (!found) formats.set(key, (found = new Intl.DateTimeFormat(locale(), options)));
  return found.format(at);
}

const DAY = 86_400_000;

/** `Today`, `Yesterday`, `Thursday 24 December`, and the year once it is another one. */
export function day(at: number, now = Date.now()): string {
  const which = dayOf(at);
  if (which === dayOf(now)) return t("time.today");
  if (which === dayOf(now - DAY)) return t("time.yesterday");
  const year = new Date(at).getFullYear() === new Date(now).getFullYear() ? undefined : ("numeric" as const);
  return format({ weekday: year ? undefined : "long", day: "numeric", month: "long", year }, at);
}

export const timeOfDay = (at: number) => format({ hour: "numeric", minute: "2-digit" }, at);
export const dateTime = (at: number) => format({ dateStyle: "medium", timeStyle: "short" }, at);
export const shortDate = (at: number) => format({ day: "numeric", month: "short", year: "numeric" }, at);

/** `3 days ago` */
export function ago(at: number, now = Date.now()): string {
  const relative = new Intl.RelativeTimeFormat(locale(), { numeric: "auto" });
  const minutes = (at - now) / 60_000;
  if (minutes > -60) return relative.format(Math.round(minutes), "minute");
  if (minutes > -60 * 24) return relative.format(Math.round(minutes / 60), "hour");
  if (minutes > -60 * 24 * 60) return relative.format(Math.round(minutes / 60 / 24), "day");
  return relative.format(Math.round(minutes / 60 / 24 / 30), "month");
}

/** `one, two, and three` */
export const listOf = (names: string[]) => new Intl.ListFormat(locale(), { type: "conjunction" }).format(names);

const CODECS: Record<Codec, string> = { h264: "H.264", hevc: "HEVC", av1: "AV1" };
export const codecName = (codec: Codec) => CODECS[codec];

export const encoderName = (kind: EncoderKind) => maybe(`encoder.${kind}`, kind);

/** `1080p 60` */
export const pictureName = (height: number, fps: number) => `${height ? `${height}p` : t("picture.source")} ${number(fps)}`;

export const percent = (value: number) => new Intl.NumberFormat(locale(), { style: "percent" }).format(value);
