// Dialogs that several places open. `Sheets.svelte` shows them and is loaded with the first one.

import type { FitPlan, LibraryClip } from "./api";

/** The part of a clip that something is about, with the volume of each sound. */
export interface Cut {
  clip: LibraryClip;
  from: number;
  to: number;
  volumes: number[] | null;
}

export type Sheet =
  | { type: "confirm"; title: string; text: string; action: string; danger: boolean; answer: (yes: boolean) => void }
  | { type: "name"; title: string; value: string; label: string; answer: (name: string | null) => void }
  | { type: "fit"; cut: Cut; mb: number; plan: FitPlan; /** Seconds of the end that fit, or 0. */ longest: number; /** Offers to move the handles instead of cutting blindly. */ shorten?: (seconds: number) => void }
  | { type: "game" }
  | { type: "keys" };

export const sheets = $state<{ open: Sheet | null }>({ open: null });

export const confirm = (question: { title: string; text: string; action: string; danger?: boolean }) =>
  new Promise<boolean>((answer) => (sheets.open = { type: "confirm", danger: false, ...question, answer }));

export const askName = (question: { title: string; label: string; value?: string }) =>
  new Promise<string | null>((answer) => (sheets.open = { type: "name", value: "", ...question, answer }));
