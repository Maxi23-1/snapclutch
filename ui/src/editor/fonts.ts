// The letters for titles. A few come with the app, so that a style looks the same on every computer. They
// are loaded with the editor and given back with it.

import anton from "@fontsource/anton/files/anton-latin-400-normal.woff2";
import antonMore from "@fontsource/anton/files/anton-latin-ext-400-normal.woff2";
import archivo from "@fontsource/archivo-black/files/archivo-black-latin-400-normal.woff2";
import archivoMore from "@fontsource/archivo-black/files/archivo-black-latin-ext-400-normal.woff2";
import bangers from "@fontsource/bangers/files/bangers-latin-400-normal.woff2";
import bangersMore from "@fontsource/bangers/files/bangers-latin-ext-400-normal.woff2";
import bebas from "@fontsource/bebas-neue/files/bebas-neue-latin-400-normal.woff2";
import bebasMore from "@fontsource/bebas-neue/files/bebas-neue-latin-ext-400-normal.woff2";
import luckiest from "@fontsource/luckiest-guy/files/luckiest-guy-latin-400-normal.woff2";
import pacifico from "@fontsource/pacifico/files/pacifico-latin-400-normal.woff2";
import pacificoMore from "@fontsource/pacifico/files/pacifico-latin-ext-400-normal.woff2";
import marker from "@fontsource/permanent-marker/files/permanent-marker-latin-400-normal.woff2";
import press from "@fontsource/press-start-2p/files/press-start-2p-latin-400-normal.woff2";
import pressMore from "@fontsource/press-start-2p/files/press-start-2p-latin-ext-400-normal.woff2";
import rubik from "@fontsource/rubik-mono-one/files/rubik-mono-one-latin-400-normal.woff2";
import rubikMore from "@fontsource/rubik-mono-one/files/rubik-mono-one-latin-ext-400-normal.woff2";
import titan from "@fontsource/titan-one/files/titan-one-latin-400-normal.woff2";
import titanMore from "@fontsource/titan-one/files/titan-one-latin-ext-400-normal.woff2";

const EXTENDED = "U+0100-02AF, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20CF, U+2113";

const OWN: Record<string, string[]> = {
  Anton: [anton, antonMore],
  "Archivo Black": [archivo, archivoMore],
  "Bebas Neue": [bebas, bebasMore],
  Bangers: [bangers, bangersMore],
  "Luckiest Guy": [luckiest],
  "Titan One": [titan, titanMore],
  "Rubik Mono One": [rubik, rubikMore],
  "Permanent Marker": [marker],
  Pacifico: [pacifico, pacificoMore],
  "Press Start 2P": [press, pressMore],
};
/** The letters of the window itself, which have every weight. */
export const PLAIN = "Sofia Sans Variable";
/** Offered if the computer has them. */
const SYSTEM = [
  "Segoe UI", "Segoe Print", "Segoe Script", "Bahnschrift", "Impact", "Arial Black", "Arial", "Verdana", "Trebuchet MS", "Tahoma", "Georgia", "Times New Roman", "Cambria", "Palatino Linotype",
  "Comic Sans MS", "Ink Free", "Consolas", "Courier New", "Lucida Console", "Franklin Gothic Medium", "Century Gothic", "Helvetica Neue", "Avenir Next", "Futura", "Menlo", "Chalkboard SE",
  "Marker Felt", "Noto Sans", "Noto Serif", "DejaVu Sans", "Ubuntu", "Cantarell", "Liberation Sans",
];

const faces: FontFace[] = [];
const added = new Set<string>();

export function openFonts() {
  if (faces.length) return;
  for (const [family, [latin, more]] of Object.entries(OWN)) {
    faces.push(new FontFace(family, `url(${latin})`));
    if (more) faces.push(new FontFace(family, `url(${more})`, { unicodeRange: EXTENDED }));
  }
  faces.forEach((face) => document.fonts.add(face));
}
export function closeFonts() {
  faces.splice(0).forEach((face) => document.fonts.delete(face));
  added.clear();
}

/** Letters have to be there before they can be drawn on a canvas. Answers whether they were already. */
export function ready(font: string, then: () => void): boolean {
  if (added.has(font)) return true;
  const known = `20px "${font}"`;
  if (document.fonts.check(known)) {
    added.add(font);
    return true;
  }
  document.fonts.load(known).then(() => (added.add(font), then()), () => added.add(font));
  return false;
}
export const allReady = (fonts: string[]) => Promise.all(fonts.map((font) => document.fonts.load(`20px "${font}"`).catch(() => [])));

let found: string[] | null = null;
/** Every family to choose from. What the system has is found out by how wide its letters are. */
export function fontNames(): string[] {
  if (!found) {
    const pen = new OffscreenCanvas(1, 1).getContext("2d")!;
    const wide = (font: string) => {
      pen.font = font;
      return pen.measureText("mmMwWLliI0O&1 aAgG").width;
    };
    const [serif, mono] = [wide("40px serif"), wide("40px monospace")];
    found = SYSTEM.filter((name) => wide(`40px "${name}", serif`) !== serif || wide(`40px "${name}", monospace`) !== mono);
  }
  return [PLAIN, ...Object.keys(OWN), ...found];
}
export const fontLabel = (font: string) => (font === PLAIN ? "Sofia Sans" : font);
/** These come in one weight only, and a made-up bold one looks bad. */
export const hasWeights = (font: string) => !(font in OWN) && font !== "Impact" && font !== "Arial Black";
