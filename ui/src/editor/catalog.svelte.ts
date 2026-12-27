// Every effect there is, as the Rust side tells it. Asked for once and kept.

import type { Catalog, EffectSpec, ParamSpec, ShaderSpec } from "../lib/api";
import { call } from "../lib/bridge";
import { maybe, number } from "../lib/i18n.svelte";

class Known {
  all = $state.raw<Catalog | null>(null);
  #effects = $derived(new Map(this.all?.pictures.map((spec) => [spec.kind, spec])));
  #transitions = $derived(new Map(this.all?.transitions.map((spec) => [spec.kind, spec])));
  #sounds = $derived(new Map(this.all?.sounds.map((spec) => [spec.kind, spec])));

  async load(): Promise<Catalog> {
    return (this.all ??= await call("catalog"));
  }
  effect = (kind: string): ShaderSpec | undefined => this.#effects.get(kind);
  transition = (kind: string): ShaderSpec | undefined => this.#transitions.get(kind);
  sound = (kind: string): EffectSpec | undefined => this.#sounds.get(kind);
}
export const catalog = new Known();

// The names come in English. Other languages can have their own.
export const effectName = (spec: { kind: string; name: string }) => maybe(`fx.${spec.kind}`, spec.name);
export const effectAbout = (spec: { kind: string; about: string }) => maybe(`fx.${spec.kind}.about`, spec.about);
export const transitionName = (spec: { kind: string; name: string }) => maybe(`transition.${spec.kind}`, spec.name);
export const soundName = (spec: { kind: string; name: string }) => maybe(`sfx.${spec.kind}`, spec.name);
export const groupName = (group: string) => maybe(`fxgroup.${group}`, group);
export const paramName = (param: ParamSpec) => maybe(`param.${param.name}`, param.name);
export const choiceName = (choice: string) => maybe(`choice.${choice}`, choice);

/** A value the way people read it: `40%`, `1.5 s`, `2 kHz`. */
export function showParam(param: Pick<ParamSpec, "step" | "unit" | "min">, value: number): string {
  if (param.unit === "Hz" && value >= 1000) return `${number(value / 1000, 1)} kHz`;
  const digits = param.step >= 1 ? 0 : param.step >= 0.1 ? 1 : 2;
  const sign = param.min < 0 && value > 0 ? "+" : "";
  const near = ["%", "°", ":1", "x"].includes(param.unit);
  return `${sign}${number(value, digits)}${param.unit === "x" ? "×" : param.unit ? `${near ? "" : " "}${param.unit}` : ""}`;
}
