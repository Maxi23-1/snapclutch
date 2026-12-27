import { expect, test } from "bun:test";
import { Glob } from "bun";
import english from "../src/i18n/en.json";

const root = new URL("../src/", import.meta.url);
const files = [...new Glob("**/*.{svelte,ts}").scanSync(Bun.fileURLToPath(root))].filter((file) => !file.startsWith("mock"));
const code = (await Promise.all(files.map((file) => Bun.file(new URL(file.replaceAll("\\", "/"), root)).text()))).join("\n");
/** Beginnings of keys that are put together, such as `kind.${kind}`. */
const built = [...code.matchAll(/`([a-zA-Z.]+\.)\$\{/g)].map((match) => match[1]);

test("no text is left over", () => {
  const unused = Object.keys(english).filter((key) => {
    const base = key.replace(/_(one|other)$/, "");
    return !code.includes(`"${base}"`) && !code.includes(`'${base}'`) && !built.some((start) => base.startsWith(start));
  });
  expect(unused).toEqual([]);
});

test("texts with a number have both forms", () => {
  const keys = new Set(Object.keys(english));
  for (const key of keys) {
    if (key.endsWith("_one")) expect(keys.has(key.replace(/_one$/, "_other"))).toBe(true);
    if (key.endsWith("_other")) expect(keys.has(key.replace(/_other$/, "_one"))).toBe(true);
  }
});

test("texts are written plainly", () => {
  for (const [key, text] of Object.entries(english)) {
    if (key.endsWith(".words")) continue;
    expect(text, key).not.toMatch(/!|please|successfully|—|\.\.\./i);
    expect(text, key).toBe(text.trim());
  }
});
