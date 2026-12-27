// Everything that can be done to the picture, with its keys. Buttons, menus, the list of keys and the palette
// take it from here.

import type { IconName } from "../components/Icon.svelte";
import { t, type Key } from "../lib/i18n.svelte";
import { commandName, fromKeyboard, keyParts } from "../lib/keys";
import type { MenuItem } from "../lib/menu.svelte";
import { sheets } from "../lib/sheets.svelte";
import { app, attempt, type Command } from "../lib/state.svelte";
import { call, pickFiles } from "../lib/bridge";
import { studio } from "./studio.svelte";
import type { Tool } from "./styles";

export type Group = "tools" | "edit" | "arrange" | "view" | "file";
interface ImageCommand {
  label: Key;
  icon?: IconName;
  /** The first one is shown. */
  keys: string[];
  group: Group;
  can?: () => boolean;
  run: () => void;
}

const any = () => !!studio.sheet;
const chosen = () => studio.picked.length > 0;
const several = () => studio.picked.length > 1;
const tool = (id: Tool, icon: IconName, key: string): ImageCommand => ({ label: `image.tool.${id}`, icon, keys: [key], group: "tools", can: any, run: () => studio.use(id) });

/** For a tool that has a thickness. */
function thicker(by: number) {
  const { picked, sample, options, tool } = studio;
  if (tool === "eraser") return studio.set({ eraser: Math.min(400, Math.max(4, Math.round(options.eraser * by))) });
  const now = picked.find((item) => "size" in item) ?? (sample && "size" in sample ? sample : null);
  if (now && "size" in now) return studio.restyle({ size: Math.max(1, by > 1 ? Math.max(now.size + 1, Math.round(now.size * by)) : Math.min(now.size - 1, Math.round(now.size * by))) });
}

export async function pick() {
  const paths = await pickFiles({ many: true, filters: [{ name: t("image.pictures"), extensions: ["png", "jpg", "jpeg", "webp", "bmp", "gif"] }] });
  for (const path of paths) await studio.addFrom({ type: "file", path }, { name: path.split(/[\\/]/).at(-1)! });
}

/** Leaves a file on the way to another program. Only what is saved can be dragged. */
export async function dragOut() {
  const clip = studio.clip && !studio.isChanged ? app.clipById.get(studio.clip) : await studio.save();
  if (clip) await attempt(call("drag_clips", { ids: [clip.id], raw: true }));
}

export const COMMANDS = {
  select: tool("select", "pointer", "KeyV"),
  area: tool("area", "area", "KeyM"),
  lasso: tool("lasso", "lasso", "KeyL"),
  crop: tool("crop", "crop", "KeyC"),
  pen: tool("pen", "pencil", "KeyP"),
  marker: tool("marker", "brush", "KeyB"),
  highlighter: tool("highlighter", "highlighter", "KeyH"),
  eraser: tool("eraser", "eraser", "KeyE"),
  arrow: tool("arrow", "arrow", "KeyA"),
  line: tool("line", "ruler", "KeyJ"),
  rect: tool("rect", "rect", "KeyR"),
  ellipse: tool("ellipse", "ellipse", "KeyO"),
  polygon: tool("polygon", "polygon", "KeyY"),
  text: tool("text", "text", "KeyT"),
  step: tool("step", "step", "KeyN"),
  bubble: tool("bubble", "bubble", "KeyS"),
  hide: tool("hide", "pixels", "KeyX"),
  spotlight: tool("spotlight", "spotlight", "KeyF"),
  magnifier: tool("magnifier", "magnifier", "KeyZ"),
  sticker: tool("sticker", "smile", "KeyW"),
  fill: tool("fill", "bucket", "KeyG"),
  picker: tool("picker", "dropper", "KeyI"),
  cutout: tool("cutout", "wand", "KeyK"),

  undo: { label: "action.undo", icon: "undo", keys: ["Ctrl+KeyZ"], group: "edit", can: () => studio.canUndo, run: () => studio.undo() },
  redo: { label: "editor.redo", icon: "redo", keys: ["Ctrl+Shift+KeyZ", "Ctrl+KeyY"], group: "edit", can: () => studio.canRedo, run: () => studio.redo() },
  copy: { label: "action.copy", icon: "copy", keys: ["Ctrl+KeyC"], group: "edit", can: any, run: () => void studio.copy() },
  copyAll: { label: "image.copyAll", icon: "copy", keys: ["Ctrl+Shift+KeyC"], group: "edit", can: any, run: () => void studio.copyAll() },
  cut: { label: "editor.cut", icon: "cutOut", keys: ["Ctrl+KeyX"], group: "edit", can: () => chosen() || !!studio.area, run: () => void studio.cut() },
  paste: { label: "editor.paste", icon: "paste", keys: ["Ctrl+KeyV"], group: "edit", run: () => void studio.paste() },
  duplicate: { label: "editor.duplicate", icon: "duplicate", keys: ["Ctrl+KeyD"], group: "edit", can: () => chosen() || !!studio.area, run: () => studio.duplicate() },
  delete: { label: "action.delete", icon: "trash", keys: ["Delete", "Backspace"], group: "edit", can: () => chosen() || !!studio.area, run: () => (studio.area ? studio.clearArea() : studio.remove()) },
  lift: { label: "image.lift", icon: "layer", keys: ["Ctrl+KeyJ"], group: "edit", can: () => !!studio.area, run: () => void studio.lift() },
  all: { label: "editor.selectAll", icon: "selectAll", keys: ["Ctrl+KeyA"], group: "edit", can: any, run: () => (studio.tool === "area" ? (studio.area = [[0, 0], [studio.sheet!.width, 0], [studio.sheet!.width, studio.sheet!.height], [0, studio.sheet!.height]]) : studio.chooseAll()) },
  none: { label: "image.none", keys: ["Escape"], group: "edit", can: any, run: () => stepBack() },
  thicker: { label: "image.thicker", keys: ["BracketRight"], group: "edit", can: any, run: () => thicker(1.2) },
  thinner: { label: "image.thinner", keys: ["BracketLeft"], group: "edit", can: any, run: () => thicker(1 / 1.2) },

  front: { label: "image.front", icon: "toFront", keys: ["Ctrl+Shift+BracketRight"], group: "arrange", can: chosen, run: () => studio.order("front") },
  forward: { label: "image.forward", icon: "forwards", keys: ["Ctrl+BracketRight"], group: "arrange", can: chosen, run: () => studio.order("up") },
  backward: { label: "image.backward", icon: "backwards", keys: ["Ctrl+BracketLeft"], group: "arrange", can: chosen, run: () => studio.order("down") },
  back: { label: "image.back", icon: "toBack", keys: ["Ctrl+Shift+BracketLeft"], group: "arrange", can: chosen, run: () => studio.order("back") },
  group: { label: "image.group", icon: "group", keys: ["Ctrl+KeyG"], group: "arrange", can: () => several() && !studio.isGrouped, run: () => studio.group() },
  ungroup: { label: "image.ungroup", icon: "unlink", keys: ["Ctrl+Shift+KeyG"], group: "arrange", can: () => studio.picked.some((item) => item.group), run: () => studio.ungroup() },
  lock: { label: "image.lock", icon: "lock", keys: ["Ctrl+KeyL"], group: "arrange", can: chosen, run: () => studio.toggle("locked") },
  hideLayer: { label: "image.hideLayer", icon: "eyeOff", keys: ["Ctrl+KeyH"], group: "arrange", can: chosen, run: () => studio.toggle("hidden") },
  alignLeft: { label: "image.align.left", icon: "alignLeft", keys: ["Alt+KeyA"], group: "arrange", can: chosen, run: () => studio.align("left") },
  alignCenter: { label: "image.align.center", icon: "alignCenter", keys: ["Alt+KeyH"], group: "arrange", can: chosen, run: () => studio.align("center") },
  alignRight: { label: "image.align.right", icon: "alignRight", keys: ["Alt+KeyD"], group: "arrange", can: chosen, run: () => studio.align("right") },
  alignTop: { label: "image.align.top", icon: "alignTop", keys: ["Alt+KeyW"], group: "arrange", can: chosen, run: () => studio.align("top") },
  alignMiddle: { label: "image.align.middle", icon: "alignMiddle", keys: ["Alt+KeyV"], group: "arrange", can: chosen, run: () => studio.align("middle") },
  alignBottom: { label: "image.align.bottom", icon: "alignBottom", keys: ["Alt+KeyS"], group: "arrange", can: chosen, run: () => studio.align("bottom") },
  spreadX: { label: "image.spread.x", icon: "spreadX", keys: ["Alt+Shift+KeyH"], group: "arrange", can: () => studio.picked.length > 2, run: () => studio.spread("x") },
  spreadY: { label: "image.spread.y", icon: "spreadY", keys: ["Alt+Shift+KeyV"], group: "arrange", can: () => studio.picked.length > 2, run: () => studio.spread("y") },
  turnRight: { label: "image.turnRight", icon: "turnRight", keys: ["Ctrl+KeyR"], group: "arrange", can: any, run: () => studio.quarter(1) },
  turnLeft: { label: "image.turnLeft", icon: "turnLeft", keys: ["Ctrl+Shift+KeyR"], group: "arrange", can: any, run: () => studio.quarter(-1) },
  flipX: { label: "image.flipX", icon: "flipX", keys: ["Shift+KeyH"], group: "arrange", can: any, run: () => studio.flip("x") },
  flipY: { label: "image.flipY", icon: "flipY", keys: ["Shift+KeyV"], group: "arrange", can: any, run: () => studio.flip("y") },

  zoomIn: { label: "player.zoomIn", icon: "plus", keys: ["Equal", "Ctrl+Equal", "NumpadAdd"], group: "view", can: any, run: () => studio.zoom(studio.view.zoom * 1.4) },
  zoomOut: { label: "player.zoomOut", icon: "minus", keys: ["Minus", "Ctrl+Minus", "NumpadSubtract"], group: "view", can: any, run: () => studio.zoom(studio.view.zoom / 1.4) },
  fit: { label: "image.fit", icon: "fit", keys: ["Shift+Digit1", "Ctrl+Digit0"], group: "view", can: any, run: () => studio.fit() },
  actual: { label: "image.actual", icon: "target", keys: ["Shift+Digit0"], group: "view", can: any, run: () => studio.zoom(1) },
  snapping: { label: "image.snapping", icon: "snap", keys: ["Shift+KeyN"], group: "view", run: () => studio.set({ snapping: !studio.options.snapping }) },
  library: { label: "image.panel.library", icon: "library", keys: ["Shift+KeyL"], group: "view", run: () => studio.show("library") },
  online: { label: "image.panel.online", icon: "discover", keys: ["Ctrl+KeyF"], group: "view", run: () => ((studio.panel !== "online" && studio.show("online")), (studio.asked = "online")) },
  stickers: { label: "image.panel.stickers", icon: "smile", keys: ["Shift+KeyW"], group: "view", run: () => studio.show("stickers") },

  save: { label: "action.save", icon: "save", keys: ["Ctrl+KeyS"], group: "file", can: any, run: () => void studio.save() },
  saveNew: { label: "image.saveNew", icon: "duplicate", keys: ["Ctrl+Shift+KeyS"], group: "file", can: any, run: () => void studio.save(true) },
  export: { label: "image.export", icon: "export", keys: ["Ctrl+KeyE"], group: "file", can: any, run: () => (studio.exporting = true) },
  add: { label: "image.addFile", icon: "import", keys: ["Ctrl+KeyO"], group: "file", run: () => void pick() },
  resize: { label: "image.resize", icon: "bigger", keys: ["Ctrl+Alt+KeyI"], group: "file", can: any, run: () => (studio.sizing = "picture") },
  canvas: { label: "image.canvas", icon: "background", keys: ["Ctrl+Alt+KeyC"], group: "file", can: any, run: () => (studio.sizing = "canvas") },
  follow: { label: "image.follow", icon: "link", keys: ["Ctrl+Alt+KeyA"], group: "file", run: () => studio.set({ follow: !studio.options.follow }) },
  keys: { label: "keys.title", icon: "keyboard", keys: ["?"], group: "view", run: () => (sheets.open = { type: "keys" }) },
} satisfies Record<string, ImageCommand>;

export type CommandId = keyof typeof COMMANDS;
const IDS = Object.keys(COMMANDS) as CommandId[];

/** One thing after the other: what is going on, what is marked, what is chosen, the tool. */
function stepBack() {
  if (studio.area) studio.area = null;
  else if (studio.crop) studio.use("select");
  else if (studio.chosen.size) studio.choose([]);
  else if (studio.tool !== "select") studio.use("select");
}

const spelled = (keys: string) => keys.replace("Ctrl", commandName());
export const keysOf = (id: CommandId) => spelled(COMMANDS[id].keys[0]);
export const commandOf = (id: CommandId): ImageCommand => COMMANDS[id];
export const canRun = (id: CommandId) => commandOf(id).can?.() ?? true;
export const run = (id: CommandId) => canRun(id) && commandOf(id).run();
export function commandFor(event: KeyboardEvent): CommandId | null {
  const pressed = fromKeyboard(event);
  return (pressed && IDS.find((id) => COMMANDS[id].keys.some((keys) => spelled(keys) === pressed))) || null;
}
const REPEATS = new Set<CommandId>(["undo", "redo", "duplicate", "thicker", "thinner", "zoomIn", "zoomOut", "forward", "backward"]);
export const repeats = (id: CommandId) => REPEATS.has(id);

export const listed = (): Command[] =>
  IDS.filter((id) => id !== "keys").map((id) => {
    const { label, icon, group } = commandOf(id);
    return { id, label: t(label), group: t(`image.group.${group}`), icon, keys: keysOf(id), run: canRun(id) ? () => void run(id) : undefined };
  });
export const item = (id: CommandId, more: Partial<MenuItem> = {}): MenuItem => ({ label: t(COMMANDS[id].label), icon: commandOf(id).icon, note: keyParts(keysOf(id)).join(" "), disabled: !canRun(id), run: () => void run(id), ...more });

/** For a right click on the picture. */
export function menuItems(): MenuItem[] {
  if (studio.area) return [item("copy"), item("cut"), item("lift"), item("duplicate"), item("delete", { danger: true, divided: true })];
  if (!studio.picked.length) return [item("paste"), item("add"), item("copyAll", { divided: true }), item("all"), item("turnRight", { divided: true }), item("flipX"), item("resize"), item("canvas"), item("fit", { divided: true })];
  const same = (name: "locked" | "hidden") => studio.picked.every((one) => one[name]);
  return [
    item("copy"), item("cut"), item("paste"), item("duplicate"),
    item("front", { divided: true }), item("forward"), item("backward"), item("back"),
    ...(several() ? [item("group", { divided: true })] : []),
    ...(studio.picked.some((one) => one.group) ? [item("ungroup")] : []),
    { ...item("lock", { divided: true }), label: t(same("locked") ? "image.unlock" : "image.lock"), icon: same("locked") ? "unlock" : "lock" },
    { ...item("hideLayer"), label: t(same("hidden") ? "image.showLayer" : "image.hideLayer") },
    item("delete", { danger: true, divided: true }),
  ];
}
