// What stands for what on the timeline. The colours are in app.css, except for the two kinds of things that
// only exist in the editor, which are in EditorPage.svelte.

import type { IconName } from "../components/Icon.svelte";
import type { AudioRole } from "../lib/api";
import { TRACKS } from "../lib/colours";

/** For sound tracks, by the number that the project holds. The first ones belong to the sounds of a recording. */
export const COLOURS = ["--game", "--mic", "--system", "--app", "--import", "--export", "--marker", "--star"];
/** For music and other sounds that came from elsewhere. */
export const ELSEWHERE = 4;
const at = (colour: number) => ((colour % COLOURS.length) + COLOURS.length) % COLOURS.length;
export const colourName = (colour: number) => COLOURS[at(colour)];
export const colourOf = (colour: number) => `var(${colourName(colour)})`;

/** Recordings carry these names in their files, in English on every computer. */
const NAMES: Record<string, AudioRole> = { Game: "game", Microphone: "mic", System: "system" };
export const roleOf = (name: string): AudioRole | null => NAMES[name] ?? null;
/** Everything else that was recorded on its own is a program. */
export const colourFor = (name: string) => COLOURS.indexOf(TRACKS[roleOf(name) ?? "app"].colour);
export const iconFor = (name: string, colour: number): IconName => TRACKS[roleOf(name) ?? "app"].icon === TRACKS.app.icon && at(colour) !== 3 ? "music" : TRACKS[roleOf(name) ?? "app"].icon;
