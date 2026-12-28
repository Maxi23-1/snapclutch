// Choosing the folder that everything is saved in.

import { call, pickFiles } from "./bridge";
import { app, describe, flushSettings, saveSettings } from "./state.svelte";

/**
 * Lets the user choose. Answers with the reason if the folder was refused, and then the old one stays: the settings
 * are kept as a whole, so a folder that cannot be used would keep every other change from being saved.
 */
export async function chooseFolder(): Promise<{ folder: string; reason: string } | null> {
  const [folder] = await pickFiles({ folder: true });
  if (!folder) return null;
  try {
    await call("set_settings", { settings: { ...app.settings, clipsFolder: folder } });
  } catch (error) {
    return { folder, reason: describe(error) };
  }
  saveSettings({ clipsFolder: folder });
  flushSettings();
  return null;
}
