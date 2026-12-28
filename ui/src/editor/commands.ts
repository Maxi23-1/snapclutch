// Everything that can be done in the editor, with its keys. Buttons, menus, the list of keys and the command
// palette all take it from here, so that they never tell different stories.

import type { IconName } from "../components/Icon.svelte";
import { pickFiles } from "../lib/bridge";
import { t, type Key } from "../lib/i18n.svelte";
import { commandName, fromKeyboard, keyParts } from "../lib/keys";
import { nextMark } from "../lib/marks";
import type { MenuItem } from "../lib/menu.svelte";
import { sheets } from "../lib/sheets.svelte";
import type { Command } from "../lib/state.svelte";
import * as edit from "./edit";
import { editor } from "./editor.svelte";
import { player } from "./player.svelte";
import { newText } from "./text";
import { ui } from "./ui.svelte";

export type Group = "play" | "cut" | "arrange" | "view" | "project";

export interface EditorCommand {
  label: Key;
  icon?: IconName;
  /** The first one is shown. `Ctrl` stands for the command key of the system. */
  keys: string[];
  group: Group;
  /** Whether it can be done now. */
  can?: () => boolean;
  run: () => void;
}

const { view } = editor;
const any = () => !editor.empty;
const chosen = () => editor.clips.size > 0;
const seen = () => editor.pictures.length > 0;

export const VIDEO = ["mp4", "mov", "mkv", "webm", "avi", "m4v", "gif"];
export const PICTURE = ["png", "jpg", "jpeg", "webp", "bmp"];
export const SOUND = ["mp3", "wav", "flac", "ogg", "opus", "m4a", "aac", "wma"];

export async function pick() {
  const paths = await pickFiles({ many: true, filters: [{ name: t("editor.files"), extensions: [...VIDEO, ...PICTURE, ...SOUND] }] });
  if (paths.length) editor.addFiles(paths);
}

const marked = () => !!editor.project?.markers.length;
function toMark(way: 1 | -1) {
  const to = nextMark(editor.project!.markers, editor.now, way);
  if (to !== undefined) editor.go(to, true);
}

export const COMMANDS = {
  play: { label: "player.play", icon: "play", keys: ["Space", "KeyK"], group: "play", can: any, run: () => editor.playPause() },
  back: { label: "editor.windBack", keys: ["KeyJ"], group: "play", can: any, run: () => editor.wind(-1) },
  forward: { label: "editor.windOn", keys: ["KeyL"], group: "play", can: any, run: () => editor.wind(1) },
  frameBack: { label: "player.frameBack", icon: "frameBack", keys: ["ArrowLeft", "Comma"], group: "play", can: any, run: () => editor.step(-1) },
  frameNext: { label: "player.frameNext", icon: "frameNext", keys: ["ArrowRight", "Period"], group: "play", can: any, run: () => editor.step(1) },
  secondBack: { label: "editor.secondBack", keys: ["Shift+ArrowLeft"], group: "play", can: any, run: () => editor.go(editor.now - 1) },
  secondNext: { label: "editor.secondNext", keys: ["Shift+ArrowRight"], group: "play", can: any, run: () => editor.go(editor.now + 1) },
  previousCut: { label: "editor.previousCut", icon: "toStart", keys: ["ArrowUp", "PageUp"], group: "play", can: any, run: () => editor.jump(-1) },
  nextCut: { label: "editor.nextCut", icon: "toEnd", keys: ["ArrowDown", "PageDown"], group: "play", can: any, run: () => editor.jump(1) },
  start: { label: "editor.toStart", keys: ["Home"], group: "play", can: any, run: () => (editor.go(0), view.show(0)) },
  end: { label: "editor.toEnd", keys: ["End"], group: "play", can: any, run: () => (editor.go(editor.length), view.show(editor.length)) },
  loop: { label: "player.loop", icon: "loop", keys: ["KeyR"], group: "play", run: () => (editor.looping = !editor.looping) },

  split: { label: "editor.split", icon: "scissors", keys: ["KeyS", "Ctrl+KeyB"], group: "cut", can: any, run: () => editor.split() },
  trimStart: { label: "editor.trimStart", icon: "trimStart", keys: ["KeyQ"], group: "cut", can: any, run: () => editor.trimTo("start") },
  trimEnd: { label: "editor.trimEnd", icon: "trimEnd", keys: ["KeyW"], group: "cut", can: any, run: () => editor.trimTo("end") },
  delete: { label: "action.delete", icon: "trash", keys: ["Delete", "Backspace"], group: "cut", can: () => chosen() || !!editor.range, run: () => editor.delete() },
  deleteGap: { label: "editor.deleteOther", icon: "gap", keys: ["Shift+Delete", "Shift+Backspace"], group: "cut", can: () => chosen() || !!editor.range, run: () => editor.delete(editor.range ? false : !editor.isMagnetic(editor.clips)) },
  from: { label: "editor.markFrom", keys: ["KeyI"], group: "cut", can: any, run: () => editor.mark("from") },
  to: { label: "editor.markTo", keys: ["KeyO"], group: "cut", can: any, run: () => editor.mark("to") },
  keep: { label: "editor.keepRange", keys: ["Shift+KeyX"], group: "cut", can: () => !!editor.range, run: () => editor.keepRange() },
  freeze: { label: "editor.freeze", icon: "freeze", keys: ["Shift+KeyF"], group: "cut", can: any, run: () => editor.freeze() },
  reverse: { label: "editor.reverse", icon: "reverse", keys: ["Shift+KeyR"], group: "cut", can: chosen, run: () => editor.reverse() },
  join: { label: "editor.join", icon: "join", keys: ["Ctrl+KeyJ"], group: "cut", can: () => editor.clips.size > 1, run: () => editor.join() },

  undo: { label: "action.undo", icon: "undo", keys: ["Ctrl+KeyZ"], group: "arrange", can: () => editor.canUndo, run: () => editor.undo() },
  redo: { label: "editor.redo", icon: "redo", keys: ["Ctrl+Shift+KeyZ", "Ctrl+KeyY"], group: "arrange", can: () => editor.canRedo, run: () => editor.redo() },
  copy: { label: "action.copy", icon: "copy", keys: ["Ctrl+KeyC"], group: "arrange", can: () => chosen() || !!editor.range, run: () => copy() },
  cut: { label: "editor.cut", icon: "cutOut", keys: ["Ctrl+KeyX"], group: "arrange", can: () => chosen() || !!editor.range, run: () => (copy(), editor.delete()) },
  paste: { label: "editor.paste", icon: "paste", keys: ["Ctrl+KeyV"], group: "arrange", can: () => editor.holds, run: () => void editor.paste() },
  duplicate: { label: "editor.duplicate", icon: "duplicate", keys: ["Ctrl+KeyD"], group: "arrange", can: chosen, run: () => editor.duplicate() },
  all: { label: "editor.selectAll", icon: "selectAll", keys: ["Ctrl+KeyA"], group: "arrange", can: any, run: () => editor.selectAll() },
  later: { label: "editor.selectLater", keys: ["Ctrl+Shift+KeyA"], group: "arrange", can: any, run: () => editor.selectLater() },
  none: { label: "editor.selectNone", keys: ["Escape"], group: "arrange", can: () => chosen() || !!editor.range || !!editor.joint, run: () => (editor.range ? editor.setRange(null) : ((editor.joint = null), editor.select([]))) },
  left: { label: "editor.nudgeLeft", keys: ["Alt+ArrowLeft"], group: "arrange", can: chosen, run: () => editor.nudge(-1 / editor.fps) },
  right: { label: "editor.nudgeRight", keys: ["Alt+ArrowRight"], group: "arrange", can: chosen, run: () => editor.nudge(1 / editor.fps) },
  link: { label: "editor.link", icon: "link", keys: ["Ctrl+KeyL"], group: "arrange", can: () => editor.clips.size > 1 || editor.isLinked, run: () => (editor.isLinked ? editor.unlink() : editor.link()) },
  marker: { label: "player.addMarker", icon: "marker", keys: ["KeyM"], group: "arrange", can: any, run: () => editor.toggleMarker() },
  previousMark: { label: "mark.previous", keys: ["Shift+ArrowUp"], group: "play", can: marked, run: () => toMark(-1) },
  nextMark: { label: "mark.next", keys: ["Shift+ArrowDown"], group: "play", can: marked, run: () => toMark(1) },
  text: { label: "editor.addText", icon: "text", keys: ["KeyT"], group: "arrange", run: () => addText() },
  key: { label: "editor.addKeys", icon: "key", keys: ["Shift+KeyK"], group: "arrange", can: seen, run: () => addKeys() },

  zoomIn: { label: "player.zoomIn", icon: "plus", keys: ["Equal", "NumpadAdd"], group: "view", run: () => view.zoom(1.6, (editor.now - view.from) * view.scale) },
  zoomOut: { label: "player.zoomOut", icon: "minus", keys: ["Minus", "NumpadSubtract"], group: "view", run: () => view.zoom(1 / 1.6, (editor.now - view.from) * view.scale) },
  fit: { label: "editor.zoomFit", icon: "fit", keys: ["KeyF"], group: "view", run: () => view.fit(true) },
  magnet: { label: "editor.magnet", icon: "magnet", keys: ["KeyG"], group: "view", run: () => editor.setMagnet(!editor.magnet) },
  snapping: { label: "editor.snapping", icon: "snap", keys: ["KeyN"], group: "view", run: () => editor.setSnapping(!editor.snapping) },
  lines: { label: "editor.volumeLines", icon: "line", keys: ["KeyV"], group: "view", run: () => (editor.lines = !editor.lines) },
  fullscreen: { label: "player.fullscreen", icon: "fullscreen", keys: ["F11"], group: "view", run: () => ui.fullscreen() },

  add: { label: "editor.addFiles", icon: "import", keys: ["Ctrl+KeyO"], group: "project", run: () => void pick() },
  find: { label: "editor.findOnline", icon: "discover", keys: ["Ctrl+KeyF"], group: "project", run: () => (editor.show("online"), (ui.asked = "online")) },
  screenshot: { label: "editor.copyPicture", icon: "screenshot", keys: ["Ctrl+Shift+KeyC"], group: "project", can: any, run: () => void player.copyPicture() },
  export: { label: "editor.export", icon: "share", keys: ["Ctrl+KeyE"], group: "project", can: any, run: () => (ui.exporting = true) },
  rename: { label: "editor.renameProject", icon: "pencil", keys: ["F2"], group: "project", run: () => (ui.asked = "name") },
  save: { label: "editor.save", keys: ["Ctrl+KeyS"], group: "project", run: () => ui.saySaved() },
  keys: { label: "keys.title", icon: "keyboard", keys: ["?"], group: "project", run: () => (sheets.open = { type: "keys" }) },
} satisfies Record<string, EditorCommand>;

export type CommandId = keyof typeof COMMANDS;
export const GROUPS: Group[] = ["play", "cut", "arrange", "view", "project"];

const spelled = (keys: string) => keys.replace("Ctrl", commandName());
export const keysOf = (id: CommandId) => spelled(COMMANDS[id].keys[0]);
export const commandOf = (id: CommandId): EditorCommand => COMMANDS[id];
export const canRun = (id: CommandId) => commandOf(id).can?.() ?? true;
export const run = (id: CommandId) => canRun(id) && commandOf(id).run();

/** The command that a key press stands for. */
export function commandFor(event: KeyboardEvent): CommandId | null {
  const pressed = fromKeyboard(event);
  return (pressed && (Object.keys(COMMANDS) as CommandId[]).find((id) => COMMANDS[id].keys.some((keys) => spelled(keys) === pressed))) || null;
}
/** Moving and changing sizes go on while the key is held down. Nothing else does. */
const REPEATS = new Set<CommandId>(["frameBack", "frameNext", "secondBack", "secondNext", "previousCut", "nextCut", "undo", "redo", "left", "right", "zoomIn", "zoomOut", "duplicate"]);
export const repeats = (id: CommandId) => REPEATS.has(id);

/** For the palette and the list of keys, which belong to everybody. */
export const listed = (): Command[] =>
  // The key for the list itself is in every list already.
  (Object.keys(COMMANDS) as CommandId[]).filter((id) => id !== "keys").map((id) => {
    const { label, icon, group } = commandOf(id);
    return { id, label: t(label), group: t(`editor.group.${group}`), icon, keys: keysOf(id), run: canRun(id) ? () => void run(id) : undefined };
  });

export const item = (id: CommandId, more: Partial<MenuItem> = {}): MenuItem => ({ label: t(COMMANDS[id].label), icon: commandOf(id).icon, note: keyParts(keysOf(id)).join(" "), disabled: !canRun(id), run: () => void run(id), ...more });

export function addText(content = newText({ text: t("editor.sampleText") }), change: { x?: number; y?: number } = {}) {
  const id = editor.addDrawn(content, { x: { value: change.x ?? 0.5, keys: [] }, y: { value: change.y ?? 0.5, keys: [] } });
  // Everything of it is marked, so whoever types on writes their own text. It also shows a text that is still flying in.
  if (id) editor.typing = id;
}

/** Leaves its mark in the clipboard too, so that pasting brings back whatever was copied last. */
function copy() {
  if (editor.copy()) navigator.clipboard?.writeText(editor.chosen.map((clip) => clip.name).filter(Boolean).join(", ") || t("page.editor")).catch(() => {});
}

/** Notes where the picture is now, so that moving it later makes it travel. */
function addKeys() {
  const at = editor.now;
  editor.changePictures((clip) => {
    const local = at - clip.start;
    if (local < 0 || local > clip.length) return clip;
    return { ...clip, x: edit.addKey(clip.x, local), y: edit.addKey(clip.y, local), scale: edit.addKey(clip.scale, local), rotation: edit.addKey(clip.rotation, local) };
  });
}
