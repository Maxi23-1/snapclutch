// Turns the appearance settings into what app.css uses.

import type { Settings } from "./api";
import { setZoom } from "./bridge";

type Colour = [number, number, number];

export const ACCENTS = ["#e8a401", "#ff7a45", "#f2566b", "#d36ce0", "#8f86ff", "#4aa3ff", "#22b8c4", "#3fbf6f", "#a5c22b", "#c9ccd1"];

export const isColour = (text: string) => /^#[0-9a-f]{6}$/i.test(text);

function parse(hex: string): Colour {
  return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16)) as Colour;
}
const format = (colour: Colour) => "#" + colour.map((part) => Math.round(part).toString(16).padStart(2, "0")).join("");
const mix = (from: Colour, to: Colour, share: number) => from.map((part, at) => part + (to[at] - part) * share) as Colour;

function luminance(colour: Colour): number {
  const [r, g, b] = colour.map((part) => {
    const value = part / 255;
    return value <= 0.04045 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** From 1, the same, to 21, black on white. Text needs 4.5, everything else 3. */
export function contrast(a: string, b: string): number {
  const [one, two] = [luminance(parse(a)), luminance(parse(b))];
  return (Math.max(one, two) + 0.05) / (Math.min(one, two) + 0.05);
}

/** The colour itself if it can be seen on `ground`, or the nearest one towards black or white that can. */
export function readable(hex: string, ground: string, wanted: number): string {
  const towards: Colour = luminance(parse(ground)) > 0.3 ? [0, 0, 0] : [255, 255, 255];
  for (let share = 0; share < 1; share += 0.04) {
    const candidate = format(mix(parse(hex), towards, share));
    if (contrast(candidate, ground) >= wanted) return candidate;
  }
  return format(towards);
}

/** Text on a fill of this colour: a very dark version of it, or white. */
export function inkOn(hex: string): string {
  const dark = format(mix(parse(hex), [6, 6, 8], 0.9));
  return contrast(dark, hex) >= contrast("#ffffff", hex) ? dark : "#ffffff";
}

// The brightest and the darkest ground that text can lie on, from app.css.
const GROUND = { dark: "#212326", light: "#e0e4e6" };

const systemLight = matchMedia("(prefers-color-scheme: light)");
let current: Settings | null = null;
let zoom = 1;

export function applyLook(settings: Settings) {
  current = settings;
  const root = document.documentElement;
  const theme = settings.theme === "system" ? (systemLight.matches ? "light" : "dark") : settings.theme;
  root.dataset.theme = theme;
  root.dataset.density = settings.compact ? "compact" : "normal";
  root.dataset.motion = settings.animations ? "on" : "off";
  const accent = isColour(settings.accent) ? settings.accent : ACCENTS[0];
  for (const [name, value] of Object.entries({
    "--round": String(settings.roundness),
    "--accent": accent,
    "--on-accent": inkOn(accent),
    "--accent-text": readable(accent, GROUND[theme], 4.5),
    "--accent-line": readable(accent, GROUND[theme], 3),
    // Bars and switches show their state by their shape too, so they may stay closer to the colour itself.
    "--accent-fill": readable(accent, GROUND[theme], 1.9),
  })) {
    root.style.setProperty(name, value);
  }
  if (settings.scale !== zoom) setZoom((zoom = settings.scale)).catch(() => {});
}

systemLight.addEventListener("change", () => current && applyLook(current));
