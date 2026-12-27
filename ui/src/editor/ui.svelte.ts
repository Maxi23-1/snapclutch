// What of the editor is open right now. Nothing of it is saved.

import type { Id } from "../lib/api";
import { t } from "../lib/i18n.svelte";
import { toast } from "../lib/state.svelte";
import type { Spot } from "./editor.svelte";

export interface Landing extends Spot {
  /** The clip that takes it, for effects and transitions, and at which end. */
  clip: Id | null;
  end: "enter" | "leave";
  /** The cut that it goes into. */
  cut: number | null;
}

class Ui {
  exporting = $state(false);
  /** The last video that was made, to show how far it is. */
  job = $state<Id | null>(null);
  /** Something that a key asked for and that another part puts the cursor into. */
  asked = $state<"online" | "name" | null>(null);
  tempo = $state(false);
  /** Asks where the camera is. */
  camera = $state(false);
  /** Where something that is carried would land. The timeline puts its own function here. */
  target: () => Landing | null = () => null;
  /** The preview puts its own function here. */
  fullscreen: () => void = () => {};

  /** People press it out of habit, and should not have to wonder. */
  saySaved() {
    toast(t("editor.savesItself"));
  }
}
export const ui = new Ui();
