// What is on each picture of the README and the guides: `name.webp`, or `name-dark.webp` and `name-light.webp`.

import { wait, type Page } from "./edge.ts";

type Place = { x: number; y: number; width: number; height: number };
export interface Shot {
  name: string;
  /** Options of the mock, see `ui/README.md`. */
  options?: string;
  width?: number;
  height?: number;
  /** Pixels of the picture for one of the page. */
  sharp?: number;
  /** In both themes. */
  both?: boolean;
  /** Leaves the page as it should be on the picture. An answer is the part of it to show. */
  scene: (page: Page) => Promise<void | Place>;
}

const go = (page: Page, route: object) => page.run(`(await import("/src/lib/nav.svelte.ts")).nav.go(${JSON.stringify(route)})`);
const inEditor = (page: Page, code: string) => page.run(`const { editor } = await import("/src/editor/editor.svelte.ts"); ${code}`);

/** Everything that is seen has its picture, and no page draws one any more. */
async function settled(page: Page) {
  const seen = `[...document.querySelectorAll("img")].filter((e) => { const b = e.getBoundingClientRect(); return b.width && b.bottom > 0 && b.top < innerHeight; }).every((e) => e.complete)`;
  const busy = async () => !(await page.run<boolean>(`return ${seen}`)) || (await Promise.all(page.all().map((one) => one.run<number>("return window.painting?.size ?? 0").catch(() => 0)))).some(Boolean);
  const end = Date.now() + 90_000;
  for (let calm = 0; calm < 6; calm++) {
    if (Date.now() > end) throw new Error("the pictures are never all there");
    await wait(130);
    if (await busy()) calm = -1;
  }
}

async function openClip(page: Page, id: string, at: number) {
  await go(page, { page: "library", shelf: "all", clip: id });
  await page.until(`document.querySelector(".view video")?.readyState >= 2`, "the video", 90_000);
  await page.run(`document.querySelector(".view video").pause()`);
  await seek(page, at);
  await settled(page);
}
/** Seconds after the start of the chosen part, with the keys that a person would use. */
async function seek(page: Page, seconds: number) {
  await wait(200);
  await page.key("Home");
  for (let i = 0; i < seconds; i++) await page.key("ArrowRight");
  await page.until(`!document.querySelector(".view video").seeking`, "the place in the video");
  await wait(300);
}
/** The clip with a part of it chosen. */
async function trimmed(page: Page, id: string, from: number, to: number, at: number) {
  await openClip(page, id, from);
  await page.key("KeyI");
  await seek(page, to - from);
  await page.key("KeyO");
  await seek(page, at - from);
}
/** The open editor, once everything in it is drawn. */
async function editor(page: Page, at: number) {
  await go(page, { page: "editor" });
  await page.until(`document.querySelector(".editor canvas")`, "the editor");
  await wait(1200);
  await inEditor(page, `editor.go(${at})`);
  await wait(1200);
  await settled(page);
  await wait(900);
}
/** The clips on the main track, from 0. */
const choose = (page: Page, ...at: number[]) => inEditor(page, `const { clips } = editor.project.pictures[0]; editor.clips = new Set([${at.map((one) => `clips[${one}].id`)}]); editor.tab = "picture"`);

const around = (page: Page, what: string, room = 0) => page.run<Place>(`const b = document.querySelector(${JSON.stringify(what)}).getBoundingClientRect(); return { x: Math.max(0, b.x - ${room}), y: Math.max(0, b.y - ${room}), width: b.width + ${room * 2}, height: b.height + ${room * 2} }`);

const settings = (section: string, height: number, then?: (page: Page) => Promise<void>): Shot => ({
  name: `settings-${section}`,
  width: 1120,
  height,
  async scene(page) {
    await go(page, { page: "settings", section });
    await wait(1300);
    await then?.(page);
    await page.mouse("mouseMoved", 5, height - 5);
    await wait(250);
  },
});

const welcome = (name: string, step: number, height: number): Shot => ({
  name: `welcome-${name}`,
  options: "welcome",
  width: 1000,
  height,
  async scene(page) {
    for (let i = 0; i < step; i++) {
      await page.click(".welcome footer .main");
      await wait(i === 0 ? 2200 : 500);
    }
    if (!step) for (let i = 0; i < 2; i++) await wait(1500), await page.key("F8");
    await wait(1500);
  },
});

/** An open picture to draw on. */
async function draw(page: Page) {
  await go(page, { page: "image", clip: "c5" });
  await page.until(`document.querySelector(".room canvas")?.width > 300`, "the picture");
  await settled(page);
  await wait(600);
  return around(page, ".room");
}

export const SHOTS: Shot[] = [
  // The README ------------------------------------------------------------------------------------------
  { name: "library", both: true, async scene(page) { await settled(page); await wait(700); } },
  { name: "clip", both: true, async scene(page) { await trimmed(page, "c1", 9, 23, 19); await page.click(`[aria-label="Share size"]`); await wait(900); } },
  { name: "editor", both: true, height: 900, options: "editor=montage", async scene(page) { await editor(page, 4.6); await choose(page, 1); await wait(600); } },

  // Install and first start -----------------------------------------------------------------------------
  welcome("hello", 0, 660),
  welcome("computer", 1, 700),
  welcome("mode", 2, 660),
  welcome("sound", 4, 640),
  welcome("folder", 5, 640),

  // Clips -----------------------------------------------------------------------------------------------
  { name: "status", width: 1000, height: 470, async scene(page) { await settled(page); await page.click(".status"); await wait(700); } },
  settings("shortcuts", 900),
  settings("recording", 830),

  // Recordings ------------------------------------------------------------------------------------------
  { name: "recording", options: "state=recording", width: 1000, height: 54, sharp: 2, async scene() { await wait(1200); } },
  { name: "bookmarks", async scene(page) { await openClip(page, "c6", 0); for (let i = 0; i < 2; i++) await page.key("ArrowDown"); await wait(2500); await settled(page); } },

  // Pictures of the screen ------------------------------------------------------------------------------
  { name: "pictures", height: 800, async scene(page) { await go(page, { page: "image" }); await wait(500); await settled(page); await wait(400); } },
  { name: "image", both: true, async scene(page) {
    const room = await draw(page);
    const at = (x: number, y: number): [number, number] => [room.x + room.width * x, room.y + room.height * y];
    await page.key("KeyF");
    await page.drag(at(0.43, 0.46), at(0.57, 0.67));
    await page.key("KeyA");
    await page.drag(at(0.32, 0.36), at(0.455, 0.51));
    await page.key("KeyT");
    await page.clickAt(...at(0.2, 0.29));
    await page.type("Someone is home");
    await page.key("Escape");
    await page.key("KeyN");
    await page.clickAt(...at(0.62, 0.755));
    await page.clickAt(...at(0.55, 0.7));
    await page.key("KeyV");
    await wait(300);
  } },
  settings("screenshots", 960),

  // The library -----------------------------------------------------------------------------------------
  { name: "select", height: 700, async scene(page) { await settled(page); for (const at of [1, 3, 4]) await page.run(`document.querySelectorAll('[aria-label="Select"]')[${at}]?.click()`); await wait(200); await page.click("=Add to album"); await wait(500); } },
  { name: "menu", height: 760, async scene(page) { await settled(page); const [x, y] = await page.find(`img[src*="clip-thumb/c1"]`); await page.clickAt(x, y - 60, "right"); await wait(500); } },
  { name: "find", width: 1000, height: 560, async scene(page) { await settled(page); await page.key("Ctrl+KeyK"); await wait(500); await page.type("replay"); await wait(500); } },

  // The editor ------------------------------------------------------------------------------------------
  { name: "editor-vertical", height: 900, options: "editor=montage", async scene(page) { await editor(page, 6.8); await page.click("=All of it, blurred edges"); await wait(2500); await settled(page); } },
  { name: "editor-text", height: 900, options: "editor=montage", async scene(page) { await editor(page, 1.8); await inEditor(page, `editor.show("texts"); editor.clips = new Set([editor.project.pictures[1].clips[0].id]); editor.tab = "picture"`); await wait(1800); } },
  { name: "editor-effects", height: 900, options: "editor=montage", async scene(page) { await editor(page, 7.5); await inEditor(page, `editor.show("effects")`); await choose(page, 2); await page.click("=Neon night"); await inEditor(page, `editor.tab = "effects"`); await wait(3500); await settled(page); } },
  { name: "editor-sound", height: 900, options: "editor=montage", async scene(page) { await editor(page, 11); await inEditor(page, `editor.lines = true; editor.clips = new Set([editor.project.sounds[1].clips[2].id]); editor.tab = "sound"`); await wait(1500); } },
  { name: "editor-online", height: 900, options: "editor=montage", async scene(page) { await editor(page, 13.5); await page.key("Ctrl+KeyF"); await wait(400); await page.type("wow"); await page.key("Enter"); await wait(2200); await settled(page); } },
  { name: "export", options: "editor=montage", async scene(page) { await editor(page, 4.6); await page.key("Ctrl+KeyE"); await wait(1500); return around(page, "dialog[open]", 24); } },

  // Sharing ---------------------------------------------------------------------------------------------
  { name: "too-long", height: 760, async scene(page) { await openClip(page, "c2", 21); await page.run(`const { app } = await import("/src/lib/state.svelte.ts"); const { copyToFit, whole } = await import("/src/lib/actions.ts"); await copyToFit(whole({ ...app.clipById.get("c2"), duration: 240 }), 20, () => {})`); await wait(1500); return around(page, "dialog[open]", 24); } },
  settings("sharing", 940),

  // Games -----------------------------------------------------------------------------------------------
  { name: "game", width: 1120, height: 1130, async scene(page) { await go(page, { page: "games", game: "sandline-ops" }); await wait(500); await settled(page); await wait(300); } },
  { name: "add-game", width: 1000, height: 560, async scene(page) { await go(page, { page: "games" }); await settled(page); await page.click(`[aria-label="Add a game"]`); await wait(900); return around(page, "dialog[open]", 24); } },

  // Performance and trouble -----------------------------------------------------------------------------
  settings("quality", 800),
  settings("sound", 730),
  { name: "folder-full", options: "disk=full", width: 1120, height: 560, async scene(page) { await go(page, { page: "settings", section: "storage" }); await wait(1300); } },
];
