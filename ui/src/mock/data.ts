// A made-up user with a made-up library.

import type { Album, ClipKind, GameInfo, Hit, LibraryClip, Settings, SourceInfo, TrackInfo } from "../lib/api";
import type { SceneName } from "./scenes";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

/** Always the same numbers, so that two screenshots can be compared. */
export function dice(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

export const SCENE_OF: Record<string, SceneName> = {
  blockhaven: "blocks",
  "night-circuit": "race",
  "sandline-ops": "shooter",
  "skyward-tale": "jump",
  "outer-nine": "space",
  goalrush: "ball",
  "north-hollow": "winter",
};

const game = (id: string, name: string, programs: string[], offers: string[] = []): GameInfo => ({
  id, name, programs, custom: false, ignored: false, record: null, events: [], clips: 0, running: false, lastPlayed: null, icon: id, offers,
});

export const games: GameInfo[] = [
  game("blockhaven", "Blockhaven", ["blockhaven.exe"]),
  game("night-circuit", "Night Circuit", ["nightcircuit.exe", "nightcircuit-win64-shipping.exe"], ["raceWon", "personalBest"]),
  game("sandline-ops", "Sandline Ops", ["sandline.exe"], ["kill", "multiKill", "death", "roundWon"]),
  game("skyward-tale", "A Skyward Tale", ["skyward.exe"]),
  game("outer-nine", "Outer Nine", ["outer9.exe"], ["bossDefeated"]),
  game("goalrush", "Goalrush", ["goalrush.exe"], ["goal", "save", "matchWon"]),
  game("north-hollow", "North Hollow", ["northhollow.exe"]),
];

export const albums: Album[] = [
  { id: "best", name: "Best of December" },
  { id: "funny", name: "Funny" },
  { id: "builds", name: "Builds and ideas for the castle" },
];

const TITLES: Record<string, string[]> = {
  blockhaven: ["The bridge is finally done", "Fell into my own trap", "First night in the mountains"],
  "night-circuit": ["Overtake in the last corner", "Photo finish", "Lost it in the rain"],
  "sandline-ops": ["1 against 4 with a pistol", "Through the smoke", "He never looked back"],
  "skyward-tale": ["Skipped half the level", "All coins, no hits"],
  "outer-nine": ["Warden down on the first try", "Far too close to the sun"],
  goalrush: ["Goal from my own half", "Double touch", "Own goal, of course"],
  "north-hollow": ["Lights over the lake", "The bear came back"],
};

const tracksFor = (kind: ClipKind): TrackInfo[] =>
  kind === "screenshot"
    ? []
    : kind === "export" || kind === "imported"
      ? [{ index: 0, role: null, name: "" }]
      : [
          { index: 0, role: "game", name: "" },
          { index: 1, role: "mic", name: "" },
          { index: 2, role: "system", name: "" },
        ];

const stamp = (at: number) => {
  const d = new Date(at);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}-${two(d.getMinutes())}-${two(d.getSeconds())}`;
};

export function makeClip(id: string, gameId: string | null, kind: ClipKind, created: number, duration: number, random: () => number): LibraryClip {
  const name = games.find((one) => one.id === gameId)?.name ?? "Screen";
  const named = random() < 0.3 && gameId;
  const height = kind === "export" ? 720 : 1080;
  const own = gameId ? TITLES[gameId] : [];
  return {
    id,
    path: `C:\\Users\\You\\Videos\\Snapclutch\\${name}\\${name} ${stamp(created)}.${kind === "screenshot" ? "png" : "mp4"}`,
    title: named ? own[Math.floor(random() * own.length)] : `${name} ${stamp(created).slice(11).replaceAll("-", ":")}`,
    kind,
    game: gameId,
    created,
    duration: kind === "screenshot" ? 0 : duration,
    width: Math.round((height * 16) / 9),
    height,
    fps: kind === "screenshot" ? 0 : 60,
    codec: "h264",
    bytes: Math.round(kind === "screenshot" ? 2.1e6 + random() * 2e6 : duration * (kind === "export" ? 0.9e6 : 2.5e6) * (0.7 + random() * 0.5)),
    tracks: tracksFor(kind),
    favorite: random() < 0.14,
    albums: albums.filter(() => random() < 0.09).map((album) => album.id),
    trashed: null,
    markers: kind === "recording" ? [{ at: duration * 0.22, label: "" }, { at: duration * 0.4, label: "The jump", color: 2 }, { at: duration * 0.61, label: "Second try", color: 3 }] : random() < 0.12 ? [{ at: duration * 0.7, label: "" }] : [],
    project: null,
  };
}

export function makeClips(count: number, now: number): LibraryClip[] {
  const random = dice(count === 0 ? 1 : 7);
  const ids = Object.keys(SCENE_OF);
  const clips: LibraryClip[] = [];
  let at = now - 14 * MINUTE;
  let playing = 0;
  while (clips.length < count) {
    // An evening with one or two games.
    const session = 2 + Math.floor(random() * 8);
    for (let i = 0; i < session && clips.length < count; i++) {
      const roll = random();
      const kind: ClipKind = roll < 0.76 ? "replay" : roll < 0.86 ? "screenshot" : roll < 0.93 ? "recording" : roll < 0.98 ? "export" : "imported";
      const duration = kind === "recording" ? 240 + Math.floor(random() * 2400) : [15, 30, 30, 30, 60, 120][Math.floor(random() * 6)] - (random() < 0.4 ? random() * 6 : 0);
      clips.push(makeClip(`c${clips.length}`, random() < 0.04 ? null : ids[playing % ids.length], kind, at, duration, random));
      at -= (3 + random() * 40) * MINUTE;
    }
    playing += 1 + Math.floor(random() * 3);
    at -= random() < 0.35 ? (4 + random() * 5) * HOUR : (0.6 + random() * 1.6) * DAY;
  }
  for (const clip of clips.slice(20)) if (random() < 0.03) clip.trashed = now - random() * 9 * DAY;
  return clips;
}

export const settings: Settings = {
  version: 1,
  language: null,
  theme: "dark",
  accent: "#e8a401",
  scale: 1,
  animations: true,
  roundness: 0.6,
  compact: false,
  startWithSystem: true,
  startHidden: true,
  closeToTray: true,
  keepWindowReady: false,
  checkUpdates: true,
  mode: "games",
  record: {
    automatic: true,
    quality: "balanced",
    codec: "h264",
    encoder: null,
    height: 1080,
    fps: 60,
    bitrate: 20_000,
    cursor: true,
    replaySeconds: 60,
    audio: [
      { role: "game", enabled: true, volume: 1, device: null, program: null, mono: false },
      { role: "mic", enabled: true, volume: 1, device: null, program: null, mono: false },
      { role: "system", enabled: true, volume: 0.8, device: null, program: null, mono: false },
    ],
  },
  preferScreen: false,
  memoryLimit: 512,
  spillToDisk: true,
  clipsFolder: null,
  fileName: "{game} {date} {time}",
  folderPerGame: true,
  storageLimit: 0,
  hotkeys: [
    { action: "clip", keys: "F8", gesture: "tap", seconds: 30 },
    { action: "toggleRecording", keys: "Alt+F7", gesture: "tap", seconds: null },
    { action: "screenshot", keys: "F7", gesture: "tap", seconds: null },
    { action: "bookmark", keys: "Alt+F8", gesture: "tap", seconds: null },
    { action: "snip", keys: "Shift+F7", gesture: "tap", seconds: null },
    { action: "snipVideo", keys: "", gesture: "tap", seconds: null },
  ],
  sound: true,
  soundVolume: 0.6,
  notice: true,
  screenshots: { copy: true, save: true, after: "preview", format: "png", magnifier: true, countdown: 0 },
  voice: {
    enabled: false,
    phrases: [
      { text: "clip that", seconds: 30 },
      { text: "clip it", seconds: 30 },
    ],
    confidence: 0.5,
  },
  export: {
    targetMb: 20,
    margin: 0.03,
    codec: "h264",
    floor: 45,
    effort: "balanced",
    presets: [
      { name: "discordFree", mb: 20 },
      { name: "discordBasic", mb: 50 },
      { name: "discordNitro", mb: 1024 },
      { name: "discordServer2", mb: 50 },
      { name: "discordServer3", mb: 100 },
    ],
    copyWhenDone: true,
  },
  seen: [],
  welcomed: true,
};

export const sources: SourceInfo[] = [
  { id: "youtube", name: "YouTube", hasTrending: false, hasVideo: true, hasSearch: true },
  { id: "youtubemusic", name: "YouTube Music", hasTrending: false, hasVideo: false, hasSearch: true },
  { id: "tiktok", name: "TikTok", hasTrending: false, hasVideo: true, hasSearch: false },
  { id: "instagram", name: "Instagram", hasTrending: false, hasVideo: true, hasSearch: false },
  { id: "soundcloud", name: "SoundCloud", hasTrending: false, hasVideo: false, hasSearch: true },
  { id: "deezer", name: "Deezer", hasTrending: false, hasVideo: false, hasSearch: true },
  { id: "myinstants", name: "Myinstants", hasTrending: true, hasVideo: false, hasSearch: true },
];

const WORDS = ["for a long night", "in the rain", "without words", "slowed down", "live", "with choir", "8 bit", "for the last round", "short version", "from the old days"];

export function hits(source: SourceInfo, query: string, page: number, seed: number): Hit[] {
  const random = dice(seed + page * 97 + source.id.length * 13);
  return Array.from({ length: 8 }, (_, at) => {
    const short = source.id === "myinstants";
    return {
      source: source.id,
      id: `${source.id}-${page}-${at}-${query}`,
      title: `${query || "Wow"} ${WORDS[Math.floor(random() * WORDS.length)]}`.replace(/^./, (first) => first.toUpperCase()),
      author: short ? null : ["Lumen Hall", "Tape Garden", "Kestrel", "Ona Vega", "The Quiet Ones"][Math.floor(random() * 5)],
      duration: short ? null : Math.round(12 + random() * 300),
      pageUrl: `https://example.com/${source.id}/${page}/${at}`,
      audioUrl: short ? "/snap/clip-sound/c1.0" : null,
      thumbnail: source.hasVideo ? `/snap/clip-thumb/hit-${Math.floor(random() * 900)}` : null,
      license: null,
    };
  });
}
