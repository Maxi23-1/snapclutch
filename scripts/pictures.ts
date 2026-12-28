// Makes the pictures of the README and the guides in `docs/images`:
//
//   node scripts/pictures.ts               all of them, about three minutes
//   node scripts/pictures.ts editor clip   only those that begin like this
//
// Needs Node 22.18 or later, Edge or Chromium, and `bun install` in `ui`. It opens the interface with the invented
// library of `ui/src/mock` in a browser without a window. The games on the pictures are drawn by `scripts/pictures/scenes`.
// Nothing on them is a real game, a real person or real use.

import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { Edge, wait } from "./pictures/edge.ts";
import { serve } from "./pictures/serve.ts";
import { SHOTS, type Shot } from "./pictures/shots.ts";

const OUT = process.env.OUT ?? join(import.meta.dirname, "../docs/images");
const QUALITY = 84;
/** Pages at the same time. */
const LANES = Number(process.env.LANES ?? 3);
const LONGEST = 6 * 60_000;

const wanted = process.argv.slice(2);
const todo = SHOTS.filter((shot) => !wanted.length || wanted.some((name) => shot.name.startsWith(name))).flatMap((shot) =>
  (shot.both ? ["dark", "light"] : ["dark"]).map((theme) => ({ shot, theme, name: shot.both ? `${shot.name}-${theme}` : shot.name })),
);
if (!todo.length) throw new Error(`there is no such picture. There are: ${SHOTS.map((shot) => shot.name).join(", ")}`);

mkdirSync(OUT, { recursive: true });
const server = await serve(5297);
const edge = await Edge.start(join(import.meta.dirname, "../scratch/pictures/profile"));
const failed: string[] = [];

async function take({ shot, theme, name }: { shot: Shot; theme: string; name: string }) {
  const begun = Date.now();
  const page = await edge.page(shot.width ?? 1360, shot.height ?? 850, shot.sharp ?? 1.5);
  try {
    await page.open(`${server.address}?theme=${theme}${shot.options ? `&${shot.options}` : ""}`);
    await wait(500);
    const place = await shot.scene(page);
    // Nothing is caught halfway. What goes on for ever is not waited for.
    await page.run(`const ends = document.getAnimations().filter((one) => one.effect?.getComputedTiming().endTime < 5000).map((one) => one.finished.catch(() => {})); await Promise.race([Promise.all(ends), new Promise((done) => setTimeout(done, 6000))])`);
    const picture = await page.picture("webp", QUALITY, place ?? undefined);
    writeFileSync(join(OUT, `${name}.webp`), picture);
    console.log(`${name}: ${Math.round(picture.length / 1000)} kB, ${((Date.now() - begun) / 1000).toFixed(1)} s`, page.trouble.length ? [...new Set(page.trouble)].slice(0, 3) : "");
  } catch (error) {
    failed.push(name);
    console.error(`${name}: ${error}`, [...new Set(page.trouble)].slice(0, 3));
    writeFileSync(join(import.meta.dirname, `../scratch/pictures/${name}-failed.webp`), await page.picture("webp", 60));
  }
  await page.close();
}

const end = setTimeout(() => (console.error("this takes too long"), stop(1)), LONGEST);
async function stop(code: number) {
  clearTimeout(end);
  await edge.close();
  await server.close();
  process.exit(code);
}
// Shaders take long the first time, and all pages at once would each compile them.
const first = await edge.page(1360, 850, 1);
await first.open(server.address);
await first.until("window.painting && !window.painting.size", "the first pictures", 120_000);
await first.close();
await Promise.all(Array.from({ length: LANES }, async () => { for (let next = todo.shift(); next; next = todo.shift()) await take(next); }));
if (failed.length) console.error(`failed: ${failed.join(", ")}`);
await stop(failed.length ? 1 : 0);
