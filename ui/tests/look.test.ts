import { expect, mock, test } from "bun:test";

mock.module("../src/lib/bridge", () => ({ setZoom: async () => {} }));
globalThis.matchMedia ??= (() => ({ matches: false, addEventListener() {} })) as never;
const { ACCENTS, contrast, inkOn, readable } = await import("../src/lib/look");

const DARK = "#212326";
const LIGHT = "#e0e4e6";

test("every accent stays readable as text, as a line and under text", () => {
  for (const colour of [...ACCENTS, "#000000", "#ffffff", "#0000ff", "#ffff00"]) {
    for (const ground of [DARK, LIGHT]) {
      expect(contrast(readable(colour, ground, 4.5), ground)).toBeGreaterThanOrEqual(4.5);
      expect(contrast(readable(colour, ground, 3), ground)).toBeGreaterThanOrEqual(3);
    }
    expect(contrast(inkOn(colour), colour)).toBeGreaterThanOrEqual(4.5);
  }
});

test("our own colour is not changed in the dark", () => {
  expect(readable("#e8a401", DARK, 4.5)).toBe("#e8a401");
});

test("the greys of app.css can be read where they are used", async () => {
  const css = await Bun.file(new URL("../src/app.css", import.meta.url)).text();
  const [dark, light] = css.split(':root[data-theme="light"]');
  for (const theme of [dark, light]) {
    const of = (name: string) => theme.match(new RegExp(`--${name}: (#[0-9a-f]{6})`))![1];
    for (const ground of ["stage", "chrome", "card"]) {
      expect(contrast(of("text"), of(ground))).toBeGreaterThan(10);
      expect(contrast(of("dim"), of(ground))).toBeGreaterThan(5.5);
      expect(contrast(of("faint"), of(ground))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(of("bad"), of(ground))).toBeGreaterThanOrEqual(4.5);
      expect(contrast(of("good"), of(ground))).toBeGreaterThanOrEqual(4.5);
    }
    // Fixed colours stand for something, as icons everywhere and as words on a card.
    for (const name of ["recording", "marker", "shot", "export", "import", "star", "game", "mic", "system", "app"]) {
      expect(contrast(of(name), of("raised"))).toBeGreaterThanOrEqual(3);
      expect(contrast(of(name), of("card"))).toBeGreaterThanOrEqual(4.5);
    }
  }
});
