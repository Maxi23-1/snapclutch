// The colour of a game, taken from its icon. It says which hue and how strong, and app.css says how light, so the
// same answer works in both themes.

import { SvelteMap } from "svelte/reactivity";
import { address } from "./bridge";
import { app } from "./state.svelte";

const SIZE = 24;
/** Strong enough to be seen in a mix, and never loud. */
const MOST = 0.13;

/** `[hue in degrees, chroma]` in OKLCH of the colour that an icon is remembered by, or `null` for a grey one. */
export function mainColour(pixels: Uint8ClampedArray): [number, number] | null {
  const bins = Array.from({ length: 24 }, () => ({ weight: 0, a: 0, b: 0 }));
  let seen = 0;
  for (let at = 0; at < pixels.length; at += 4) {
    if (pixels[at + 3] < 128) continue;
    seen++;
    const [r, g, b] = [0, 1, 2].map((part) => {
      const value = pixels[at + part] / 255;
      return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
    const long = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const middle = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const short = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    const A = 1.9779984951 * long - 2.428592205 * middle + 0.4505937099 * short;
    const B = 0.0259040371 * long + 0.7827717662 * middle - 0.808675766 * short;
    const chroma = Math.hypot(A, B);
    if (chroma < 0.035) continue;
    const hue = (Math.atan2(B, A) / Math.PI) * 180;
    const bin = bins[Math.floor((((hue % 360) + 360) % 360) / 15)];
    // A strong colour counts for more than a large dull area.
    bin.weight += chroma;
    bin.a += A * chroma;
    bin.b += B * chroma;
  }
  const best = bins.reduce((one, other) => (other.weight > one.weight ? other : one));
  if (!seen || best.weight / seen < 0.006) return null;
  const [a, b] = [best.a / best.weight, best.b / best.weight];
  return [Math.round((((Math.atan2(b, a) / Math.PI) * 180) + 360) % 360), Math.round(Math.min(MOST, Math.hypot(a, b)) * 1000) / 1000];
}

const found = new SvelteMap<string, string | null>();
const asked = new Set<string>();

async function look(id: string) {
  try {
    const answer = await fetch(address(`icon/${id}`));
    if (!answer.ok) return;
    const picture = await createImageBitmap(await answer.blob(), { resizeWidth: SIZE, resizeHeight: SIZE });
    const pen = new OffscreenCanvas(SIZE, SIZE).getContext("2d", { willReadFrequently: true })!;
    pen.drawImage(picture, 0, 0);
    picture.close();
    const colour = mainColour(pen.getImageData(0, 0, SIZE, SIZE).data);
    if (colour) found.set(id, `--tint: oklch(var(--tint-light) ${colour[1]} ${colour[0]}); --tint-ink: oklch(var(--tint-text) ${Math.min(colour[1], 0.1)} ${colour[0]})`);
  } catch {
    // Without a colour it stays grey, which is fine.
  }
}

/** For the `style` of something that belongs to a game: `--tint` to mix into a surface, `--tint-ink` for words. */
export function tintOf(id: string | null | undefined): string | undefined {
  if (!id || !app.gameById.get(id)?.icon) return undefined;
  if (!asked.has(id)) {
    asked.add(id);
    look(id);
  }
  return found.get(id) ?? undefined;
}
