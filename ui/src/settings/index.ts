// Every setting there is, by section. The names and explanations are `set.<id>` and `set.<id>.about` in the
// texts, and `set.<id>.words` has more words that people may look for.

import type { IconName } from "../components/Icon.svelte";
import { maybe, t, type Key } from "../lib/i18n.svelte";
import { app } from "../lib/state.svelte";

export type Section = "recording" | "quality" | "sound" | "screenshots" | "shortcuts" | "voice" | "notices" | "storage" | "sharing" | "appearance" | "system" | "about";
export type Group = "record" | "clips" | "app";
export type SettingId = Key extends infer K ? (K extends `set.${infer Id}.about` ? Id : never) : never;

export const SECTIONS: { id: Section; group: Group; icon: IconName; settings: SettingId[] }[] = [
  { id: "recording", group: "record", icon: "replay", settings: ["mode", "replaySeconds", "preferScreen", "cursor", "memoryLimit", "spillToDisk"] },
  { id: "quality", group: "record", icon: "chip", settings: ["automatic", "quality", "height", "fps", "bitrate", "codec", "encoder"] },
  { id: "sound", group: "record", icon: "speaker", settings: ["trackGame", "trackMic", "trackSystem", "trackApp", "micDevice", "micMono"] },
  { id: "screenshots", group: "record", icon: "screenshot", settings: ["shotKeys", "shotAfter", "shotCopy", "shotSave", "shotFormat", "shotCountdown", "shotMagnifier"] },
  { id: "shortcuts", group: "record", icon: "keyboard", settings: ["hotkeys"] },
  { id: "voice", group: "record", icon: "voice", settings: ["voice", "phrases", "confidence"] },
  { id: "notices", group: "record", icon: "bell", settings: ["sound", "soundVolume", "notice"] },
  { id: "storage", group: "clips", icon: "storage", settings: ["clipsFolder", "folderPerGame", "fileName", "storageLimit", "cache"] },
  { id: "sharing", group: "clips", icon: "share", settings: ["targetMb", "presets", "effort", "floor", "margin", "exportCodec", "copyWhenDone"] },
  { id: "appearance", group: "app", icon: "palette", settings: ["theme", "accent", "scale", "roundness", "compact", "animations"] },
  { id: "system", group: "app", icon: "power", settings: ["language", "startWithSystem", "startHidden", "closeToTray", "keepWindowReady", "checkUpdates"] },
  { id: "about", group: "app", icon: "info", settings: ["version", "hardware", "tours"] },
];

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** Best first: in the name, then in the other words, then in the explanation. */
export function searchSettings(query: string): { id: SettingId; section: Section }[] {
  const words = plain(query).split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const found: { id: SettingId; section: Section; rank: number }[] = [];
  for (const { id: section, settings } of SECTIONS) {
    for (const id of settings) {
      if (id === "notice" && app.platform !== "windows") continue;
      const [name, more, about] = [t(`set.${id}`), maybe(`set.${id}.words`, "") + " " + t(`section.${section}`), t(`set.${id}.about`)].map(plain);
      const all = `${name} ${more} ${about}`;
      if (!words.every((word) => all.includes(word))) continue;
      found.push({ id, section, rank: words.every((word) => name.includes(word)) ? 0 : words.every((word) => (name + more).includes(word)) ? 1 : 2 });
    }
  }
  return found.sort((a, b) => a.rank - b.rank);
}
