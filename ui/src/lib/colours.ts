// Which sign and which colour stand for what. The colours are in app.css.

import type { IconName } from "../components/Icon.svelte";
import type { Action, AudioRole, ClipKind } from "./api";

export interface Sign {
  icon: IconName;
  /** Name of a colour in app.css. */
  colour: string;
}

export const KINDS: Record<ClipKind, Sign> = {
  replay: { icon: "clip", colour: "--clip" },
  recording: { icon: "recording", colour: "--recording" },
  screenshot: { icon: "screenshot", colour: "--shot" },
  export: { icon: "export", colour: "--export" },
  imported: { icon: "import", colour: "--import" },
};

export const TRACKS: Record<AudioRole, Sign> = {
  game: { icon: "games", colour: "--game" },
  mic: { icon: "mic", colour: "--mic" },
  system: { icon: "system", colour: "--system" },
  app: { icon: "program", colour: "--app" },
};

export const ACTIONS: Record<Action, Sign> = {
  clip: { icon: "clip", colour: "--clip" },
  toggleRecording: { icon: "recording", colour: "--recording" },
  pauseRecording: { icon: "pause", colour: "--recording" },
  bookmark: { icon: "marker", colour: "--marker" },
  screenshot: { icon: "screenshot", colour: "--shot" },
  snip: { icon: "snip", colour: "--shot" },
  toggleReplay: { icon: "replay", colour: "--clip" },
  toggleMic: { icon: "mic", colour: "--mic" },
  openWindow: { icon: "library", colour: "--dim" },
};
