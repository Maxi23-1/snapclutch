// Putting picture effects and transitions onto clips.

import type { PictureEffect, ShaderSpec, Transition } from "../lib/api";
import { editor } from "./editor.svelte";
import { still } from "./scene";
import type { Landing } from "./ui.svelte";

export const effectOf = (spec: ShaderSpec): PictureEffect => ({ kind: spec.kind, enabled: true, params: Object.fromEntries(spec.params.map((param) => [param.id, still(param.default)])) });
export const transitionOf = (spec: ShaderSpec, length = 0.6): Transition => ({ kind: spec.kind, length, ease: "inOut", params: Object.fromEntries(spec.params.map((param) => [param.id, param.default])) });

/** On the clip it was dropped on, on the selected ones, on the one under the cursor, or on a layer over everything. */
export function addEffects(effects: PictureEffect[], at?: Landing) {
  const news = () => effects.map((effect) => ({ ...structuredClone(effect), enabled: true }));
  if (at && !at.clip) return void editor.addDrawn({ type: "adjust" }, { effects: news() }, { at: at.at, track: at.track });
  const id = at?.clip ?? (editor.pictures.length ? null : under());
  if (id) editor.select([id]);
  if (!editor.pictures.length) return void editor.addDrawn({ type: "adjust" }, { effects: news() });
  editor.changePictures((clip) => ({ ...clip, effects: [...clip.effects, ...news()] }));
  editor.tab = "effects";
}
const under = () => editor.ground?.clips.find((clip) => editor.now >= clip.start - 1e-4 && editor.now < clip.start + clip.length)?.id ?? null;
