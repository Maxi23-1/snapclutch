// Serves the interface with its mock data, with better pictures in it. Everything that has to be different is changed on
// the way to the browser, so `ui/` stays as it is.

import { createRequire } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const HERE = import.meta.dirname.replaceAll("\\", "/");
const UI = resolve(HERE, "../../ui").replaceAll("\\", "/");

/** Game, kind, minutes ago, seconds, title, favorite, bookmarks. */
const NEWEST = [
  ["blockhaven", "replay", 6, 30, "Lights on at the castle", true, []],
  ["night-circuit", "replay", 47, 30, "Overtake in the last corner", false, [19]],
  ["outer-nine", "replay", 58, 60, "Far too close to the sun", false, []],
  ["goalrush", "replay", 96, 30, "Goal from my own half", true, []],
  ["sandline-ops", "replay", 121, 30, "Four drones, one magazine", false, [12, 21]],
  ["north-hollow", "screenshot", 164, 0, "Lights over the lake", false, []],
  ["skyward-tale", "recording", 212, 1290, "All coins, no hits", false, [188, 540, 902]],
  ["night-circuit", "export", 260, 42, "Night Circuit, best of", false, []],
  ["north-hollow", "replay", 301, 15, "The bear came back", false, []],
  ["goalrush", "replay", 345, 30, "Off the post and in", false, []],
  ["outer-nine", "replay", 370, 30, "Warden down on the first try", false, []],
  ["blockhaven", "screenshot", 402, 0, "The bridge is finally done", false, []],
] as const;

/** By the file: what is replaced by what. A text that is gone is an error, so that no picture goes wrong quietly. */
const CHANGES: Record<string, [string, string][]> = {
  "mock/data.ts": [
    // Otherwise the pictures speak the language of whoever makes them.
    ["language: null,", `language: "en",`],
    // As in `crates/core/src/settings.rs`.
    [`{ action: "snip", keys: "Shift+F7"`, `{ action: "snip", keys: "Shift+Alt+KeyS"`],
    [`{ name: "discordNitro", mb: 1024 }`, `{ name: "discordNitro", mb: 1000 }`],
    // Only two real games report their moments. This one stands for the first of them.
    [`["kill", "multiKill", "death", "roundWon"]`, `["kill", "multiKill", "ace", "death", "mvp"]`],
    [`["raceWon", "personalBest"]`, `[]`],
    [`["bossDefeated"]`, `[]`],
    [`["goal", "save", "matchWon"]`, `[]`],
    ["1 against 4 with a pistol", "Four drones, one magazine"],
    ["He never looked back", "Under the last arch"],
    ["Double touch", "Off the post and in"],
    // The first ones are chosen by hand, so that a glance shows several games and kinds.
    [`  for (const clip of clips.slice(20))`, `  if (count) ${JSON.stringify(NEWEST)}.forEach(([game, kind, minutes, duration, title, favorite, marks], at) => Object.assign(clips[at], makeClip(\`c\${at}\`, game, kind as ClipKind, now - Number(minutes) * MINUTE, Number(duration), dice(at + 3)), { title, favorite, albums: favorite ? ["best"] : [], markers: (marks as number[]).map((at, color) => ({ at, label: color === 1 ? "The jump" : "", color })) }));\n  for (const clip of clips.slice(20))`],
  ],
  "mock/mock.ts": [
    [`{ program: "discord.exe", name: "Discord", icon: null },\n      { program: "chrome.exe", name: "Chrome", icon: null }`, `{ program: "emberfall.exe", name: "Emberfall", icon: null },\n      { program: "notes.exe", name: "Notes", icon: null }`],
    // The first computer that somebody thinks of should not be the one of whoever works on this.
    [`cpu: "AMD Ryzen 7 5800X", cores: 8,`.replace(" cores", "\n  cores"), `cpu: "AMD Ryzen 5 7600",\n  cores: 6,`],
    ["threads: 16,", "threads: 12,"],
    [`name: "NVIDIA GeForce RTX 3070", vendor`, `name: "NVIDIA GeForce RTX 4060", vendor`],
    [`codec: "h264", gpu: "NVIDIA GeForce RTX 3070"`, `codec: "h264", gpu: "NVIDIA GeForce RTX 4060"`],
    [`codec: "hevc", gpu: "NVIDIA GeForce RTX 3070"`, `codec: "hevc", gpu: "NVIDIA GeForce RTX 4060"`],
    // For whoever waits until everything is drawn.
    ["const waiting = new Map<number, (blob: Blob) => void>();", "const waiting = new Map<number, (blob: Blob) => void>();\n    Object.assign(window, { painting: waiting });"],
  ],
  "mock/artist.ts": [
    ["const [w, h] = [640, 360];", "const [w, h] = [1280, 720];"],
    ["Math.min(30, 600 / duration)", "Math.min(30, 240 / duration)"],
    ["bitrate: 2_500_000", "bitrate: 9_000_000"],
  ],
};

export async function serve(port: number): Promise<{ address: string; close: () => Promise<void> }> {
  const vite = await import(pathToFileURL(createRequire(join(UI, "x.js")).resolve("vite")).href);
  const { config } = await vite.loadConfigFromFile({ command: "serve", mode: "development" }, join(UI, "vite.config.ts"), UI);
  const pictures = {
    name: "pictures",
    enforce: "pre",
    resolveId(source: string, importer?: string) {
      const from = importer?.replaceAll("\\", "/") ?? "";
      if (source === "./scenes" && from.includes("/ui/src/mock/")) return `${HERE}/scenes.ts`;
    },
    transform(code: string, id: string) {
      const file = Object.keys(CHANGES).find((name) => id.split("?")[0].endsWith(`/ui/src/${name}`));
      if (!file) return;
      for (const [from, to] of CHANGES[file]) {
        if (!code.includes(from)) throw new Error(`${file} has changed: “${from}” is not in it`);
        code = code.replace(from, to);
      }
      return code;
    },
  };
  const server = await vite.createServer(
    vite.mergeConfig(config, {
      root: UI,
      configFile: false,
      cacheDir: join(HERE, "../../scratch/pictures/vite"),
      logLevel: "error",
      plugins: [pictures],
      server: { port, strictPort: true, hmr: false, watch: null, host: "127.0.0.1" },
    }),
  );
  await server.listen();
  return { address: `http://127.0.0.1:${port}/`, close: () => server.close() };
}
