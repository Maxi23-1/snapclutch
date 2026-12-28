// The Rust side for a browser, only while developing. `?` options in the address choose a situation:
// clips=10000, state=waiting|recording|paused|problem|trouble|off, mode=manual, welcome, theme=light, seen=no, tools=missing, slow, leaving

import type { AppError, CaptureStats, Catalog, Commands, Events, FitPlan, GameInfo, Hardware, Job, LibraryClip, Media, Output, Project, ProjectInfo, RecordSettings, Start, Storage } from "../lib/api";
import type { Order } from "./artist";
import { documents, fromBase64, imageHits, keep as keepPicture, pictureAt, smaller } from "./images";
import { SCENE_OF, albums, dice, games, hits, makeClip, makeClips, settings, sources } from "./data";
import { SCENES, type SceneName } from "./scenes";
import { mix } from "./mixer";

const options = new URLSearchParams(location.search);
const now = Date.now();
const random = dice(99);
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));
const fail = (kind: AppError["kind"], detail?: string): never => {
  throw { kind, detail } satisfies AppError;
};

// Events -----------------------------------------------------------------------------------------------

const listeners = new Map<string, Set<(payload: never) => void>>();

export function onMock<K extends keyof Events>(event: K, handle: (payload: Events[K]) => void): () => void {
  const all = listeners.get(event) ?? new Set();
  listeners.set(event, all.add(handle as never));
  return () => all.delete(handle as never);
}
function emit<K extends keyof Events>(event: K, payload: Events[K]) {
  listeners.get(event)?.forEach((handle) => handle(structuredClone(payload) as never));
}

// What there is ----------------------------------------------------------------------------------------

let clips = makeClips(Number(options.get("clips") ?? 118), now);
let world = structuredClone(settings);
if (options.get("theme")) world.theme = options.get("theme") as "light";
if (options.has("welcome")) world.welcomed = false;
if (options.get("seen") !== "no") world.seen = ["library", "editor", "discover", "image"];
if (options.get("accent")) world.accent = `#${options.get("accent")}`;
if (options.has("compact")) world.compact = true;
if (options.get("mode")) world.mode = options.get("mode") as "manual";

const state = options.get("state") ?? "playing";
let replay = state !== "off" && world.mode !== "manual";
let jobs: Job[] = [];
let nextId = 1;

const known: GameInfo[] = games.map((game) => ({ ...game, running: state !== "waiting" && state !== "off" && game.id === "blockhaven" }));
known[1].record = { ...world.record, automatic: false, quality: "custom", fps: 120, bitrate: 45_000, replaySeconds: 120 };
known[2].events = ["multiKill"];
known[6].ignored = true;

function count() {
  for (const game of known) {
    const own = clips.filter((clip) => clip.game === game.id && !clip.trashed);
    game.clips = own.length;
    game.lastPlayed = own[0]?.created ?? null;
  }
}
count();

const stats: CaptureStats = {
  encoder: "nvenc", codec: "h264", width: 1920, height: 1080, fps: 60, frames: 0, dropped: 0, bitrate: 19_600,
  buffered: state === "playing" ? 41 : 60, memoryBytes: 0, diskBytes: 0, recording: ["recording", "paused", "region"].includes(state) ? 134 : null, paused: state === "paused",
};
/** Bookmarks of the running recording. */
let marks: LibraryClip["markers"] = [];
let muted = false;
/** Whether it is a part of the screen that is being recorded. */
let region = state === "region";

const situation = (): Events["recording"] => {
  const active = replay && state !== "waiting" && state !== "problem";
  return {
    active,
    on: replay,
    problem: state === "problem" ? { kind: "noEncoder" } : null,
    game: state === "waiting" || state === "off" ? null : { id: "blockhaven", name: "Blockhaven" },
    target: region ? "region" : active || stats.recording !== null ? "game" : null,
    micMuted: muted,
    stats: active || stats.recording !== null ? { ...stats } : null,
    silent: state === "trouble" ? ["mic", "sound"] : [],
    elsewhere: state === "trouble",
    keysBlocked: state === "trouble",
  };
};

setInterval(() => {
  if (!situation().stats) return;
  stats.buffered = replay ? Math.min(world.record.replaySeconds, stats.buffered + 1) : 0;
  stats.memoryBytes = (stats.buffered * stats.bitrate * 1000) / 8;
  stats.frames += 60;
  stats.fps = 59.4 + Math.random();
  stats.bitrate = 19_000 + Math.round(Math.random() * 1800);
  if (stats.recording !== null && !stats.paused) stats.recording += 1;
  emit("stats", stats);
}, 1000);

/** Disks that something is wrong with. */
const DISKS: Record<string, Pick<Storage, "freeBytes" | "totalBytes" | "writable">> = {
  full: { freeBytes: 4.1e9, totalBytes: 931e9, writable: true },
  locked: { freeBytes: 233e9, totalBytes: 931e9, writable: false },
  gone: { freeBytes: 0, totalBytes: 0, writable: false },
};

let levelTimer: ReturnType<typeof setInterval> | undefined;

const hardware: Hardware = {
  cpu: "AMD Ryzen 7 5800X",
  cores: 8,
  threads: 16,
  memory: 16_384,
  gpus: [{ name: "NVIDIA GeForce RTX 3070", vendor: "NVIDIA", memory: 8192, integrated: false, driver: "591.44" }],
  monitors: [
    { id: "m1", name: "27G2W", width: 2560, height: 1440, refresh: 165, primary: true, hdr: false },
    { id: "m2", name: "P2419H", width: 1920, height: 1080, refresh: 60, primary: false, hdr: false },
  ],
  encoders: [
    { kind: "nvenc", codec: "h264", gpu: "NVIDIA GeForce RTX 3070", tested: true, speed: 742 },
    { kind: "nvenc", codec: "hevc", gpu: "NVIDIA GeForce RTX 3070", tested: true, speed: 598 },
    { kind: "software", codec: "h264", gpu: "", tested: true, speed: 164 },
  ],
  freeDisk: 233,
  onBattery: false,
};

// Jobs -------------------------------------------------------------------------------------------------

function run(job: Omit<Job, "id" | "state" | "progress" | "left" | "files" | "quality" | "error">, seconds: number, done: (job: Job) => void, error?: AppError): string {
  const id = `job${nextId++}`;
  let current: Job = { ...job, id, state: "running", progress: 0, left: null, files: [], quality: null, error: null };
  jobs.push(current);
  const tell = (change: Partial<Job>) => {
    current = { ...current, ...change };
    jobs = jobs.map((one) => (one.id === id ? current : one));
    emit("job", current);
  };
  const began = performance.now();
  tell({});
  const timer = setInterval(() => {
    if (jobs.find((one) => one.id === id)?.state === "cancelled") return clearInterval(timer);
    const progress = (performance.now() - began) / 1000 / seconds;
    if (progress < 1) return tell({ progress, left: Math.ceil(seconds * (1 - progress)) });
    clearInterval(timer);
    if (error) return tell({ state: "failed", error, left: null });
    done(current);
    tell({ state: "done", progress: 1, left: 0, quality: 84 });
  }, 120);
  return id;
}

function add(clip: LibraryClip) {
  clips = [clip, ...clips];
  count();
  emit("clips", { added: [clip], changed: [], removed: [] });
  emit("games", known);
}

function change(ids: string[], how: (clip: LibraryClip) => LibraryClip) {
  const changed: LibraryClip[] = [];
  clips = clips.map((clip) => {
    if (!ids.includes(clip.id)) return clip;
    changed.push(how(clip));
    return changed.at(-1)!;
  });
  count();
  emit("clips", { added: [], changed, removed: [] });
  emit("games", known);
  return changed;
}

const find = (id: string) => clips.find((clip) => clip.id === id) ?? fail("missing");

/** What the window handed over for the export, for tests. */
export const rasters: { clip: string; frame: number; bytes: number }[] = [];

/** Something like what the real one works out: picture size and frame rate go down until the bits suffice. */
function plan(seconds: number, targetMb: number, floor = world.export.floor): FitPlan {
  const targetBytes = targetMb * 1024 * 1024 * (1 - world.export.margin);
  const bitrate = Math.min(20_000, Math.round((targetBytes * 8) / seconds / 1000));
  const forms = [[1080, 60, 9000], [1080, 30, 6200], [720, 60, 4600], [720, 30, 3000], [540, 30, 1700], [480, 30, 1200]];
  const [height, fps, wants] = forms.find(([, , wants]) => bitrate >= wants) ?? forms.at(-1)!;
  const quality = Math.max(4, Math.min(98, 62 + ((height - 720) / 360) * 16 + (fps - 30) / 4 + Math.min(12, ((bitrate - wants) / wants) * 14) + Math.min(0, ((bitrate - wants) / wants) * 90)));
  const minimumBytes = Math.round((seconds * 1050 * 1000) / 8);
  const fits = quality >= floor;
  return { fits, targetBytes, minimumBytes, parts: fits ? 1 : Math.ceil(minimumBytes / targetBytes), height, fps, bitrate, quality: Math.round(quality) };
}

function exported(source: LibraryClip, from: number, to: number, output: Output): string {
  const [seconds, target] = [to - from, output.targetMb];
  return run({ kind: target ? "fit" : "export", title: source.title, clips: [source.id] }, options.has("slow") ? 60 : 1.6 + Math.min(6, seconds / 40), (job) => {
    job.files = [source.path];
    if (output.path) return;
    if (!output.copy) {
      const made = makeClip(`x${nextId++}`, source.game, "export", Date.now(), seconds, random);
      add({ ...made, title: source.title, bytes: (target ?? 60) * 1e6 });
    }
  });
}

// The editor -------------------------------------------------------------------------------------------

const still = (value: number) => ({ value, keys: [] });
let project: Project | null = null;
const projects = new Map<string, { project: Project; changed: number }>();
/** Media that is no clip of the library, by its id. */
const extra = new Map<string, Media>();
/** The clip that a media was made from. */
const origins = new Map<string, string>();

const mediaOf = (clip: LibraryClip): Media => {
  const id = `m${nextId++}`;
  origins.set(id, clip.id);
  return {
    id, name: clip.title, path: clip.path, kind: clip.kind === "screenshot" ? "image" : "video",
    duration: clip.duration, width: clip.width, height: clip.height, fps: clip.kind === "screenshot" ? 0 : Math.min(30, clip.fps), sounds: clip.tracks.map((track) => track.name || { game: "Game", mic: "Microphone", system: "System", app: "" }[track.role ?? "app"]),
  };
};

const drawn = (media: Media, link: string, start: number, length: number, from: number): Project["pictures"][number]["clips"][number] => ({
  id: `pc${nextId++}`, link, name: media.name, content: { type: "media", media: media.id }, start, length, from, speed: 1,
  reverse: false, freeze: false, crop: [0, 0, 0, 0], fit: "contain", x: still(0.5), y: still(0.5), scale: still(1), rotation: still(0), opacity: still(1),
  flipX: false, flipY: false, corners: 0, blend: "normal", effects: [], enter: null, leave: null,
});
const heard = (media: Media, stream: number, link: string, start: number, length: number, from: number): Project["sounds"][number]["clips"][number] => ({
  id: `sc${nextId++}`, link, name: media.name, media: `${media.id}.${stream}`, start, length, from, speed: 1, pitch: 0, reverse: false, gain: 1, fadeIn: 0, fadeOut: 0, points: [], effects: [],
});

function makeProject(clip: LibraryClip | null): Project {
  const media = clip ? mediaOf(clip) : null;
  const link = `link${nextId++}`;
  return {
    version: 1,
    id: `p${nextId++}`,
    name: clip?.title ?? "",
    clip: clip?.id ?? null,
    canvas: { width: clip?.width || 1920, height: clip?.height || 1080, fps: 60, background: "#000000", blur: 0.5 },
    pictures: media ? [{ id: `t${nextId++}`, name: "", hidden: false, locked: false, clips: [drawn(media, link, 0, media.duration || 5, 0)] }] : [],
    sounds: (media?.kind === "video" ? media.sounds : []).map((name, at) => ({
      id: `t${nextId++}`, name, color: at, volume: 1, pan: 0, muted: false, solo: false, effects: [], clips: [heard(media!, at, link, 0, media!.duration, 0)],
    })),
    media: media ? [media] : [],
    volume: 1,
    effects: [],
    markers: [],
    tempo: null,
  };
}

/** `?editor=montage` has something of everything, `?editor=200` as many clips. */
function makeMontage(count: number): Project {
  const sources = clips.filter((clip) => clip.kind === "replay" && clip.tracks.length > 1 && clip.duration > 14).slice(0, Math.min(6, Math.max(3, count)));
  const media = sources.map(mediaOf);
  const made: Project = { ...makeProject(null), id: "montage", name: "Goal montage", clip: sources[0].id, media, pictures: [], sounds: [] };
  const ground: Project["pictures"][number] = { id: "v1", name: "", hidden: false, locked: false, clips: [] };
  const [game, mic] = [0, 1].map((at): Project["sounds"][number] => ({ id: `s${at}`, name: media[0].sounds[at], color: at, volume: 1, pan: 0, muted: false, solo: false, effects: [], clips: [] }));
  let start = 0;
  for (let at = 0; at < count; at++) {
    const source = media[at % media.length];
    const length = count > 20 ? 1.5 + random() * 2 : [3.4, 2.2, 4.1, 2.8, 3.2, 2.6][at % 6];
    const from = random() * Math.max(0, source.duration - length);
    const link = `l${at}`;
    const clip = drawn(source, link, start, length, from);
    if (at && at % 2 === 0) clip.enter = { kind: ["slide", "zoom", "whip"][(at / 2) % 3], length: 0.5, ease: "inOut", params: {} };
    ground.clips.push(clip);
    game.clips.push(heard(source, 0, link, start, length, from));
    mic.clips.push(heard(source, 1, link, start, length, from));
    start += length;
  }
  if (count <= 20) ground.clips[1].effects = [{ kind: "zoompunch", enabled: true, params: {} }];
  const song: Media = { id: "song", name: "Night drive", path: "night drive.mp3", kind: "audio", duration: 184, width: 0, height: 0, fps: 0, sounds: ["Night drive"] };
  extra.set(song.id, song);
  made.media.push(song);
  const music = { id: "s2", name: "Night drive", color: 4, volume: 0.6, pan: 0, muted: false, solo: false, effects: [], clips: [{ ...heard(song, 0, "", 0, Math.min(song.duration, start), 0), link: null, fadeOut: Math.min(2, start / 4) }] };
  const title = {
    ...drawn(media[0], "", 0.5, 2.4, 0), link: null, name: "", y: still(0.8),
    content: { type: "text" as const, text: "WAIT FOR IT", font: "Anton", weight: 400, italic: false, size: 0.15, color: "#ffffff", align: "center" as const, outline: 0.55, outlineColor: "#000000", shadow: 0, boxColor: null, letterSpacing: 0.01, lineHeight: 1.15, animation: "pop" },
  };
  return { ...made, pictures: [ground, { id: "v2", name: "", hidden: false, locked: false, clips: [title] }], sounds: [game, mic, music], markers: [{ at: 5.6, label: "" }] };
}

for (const [at, clip] of clips.filter((clip) => clip.kind === "replay").slice(2, 7).entries()) {
  const made = { ...makeProject(clip), name: ["Goal montage", clip.title, "Trailer idea", clip.title, "Untitled"][at] };
  projects.set(made.id, { project: made, changed: now - at * 7.3e7 - 4e6 });
}

const info = ({ project, changed }: { project: Project; changed: number }): ProjectInfo => ({
  id: project.id, name: project.name, clip: project.clip, changed, thumbnail: project.clip ? `clip-thumb/${project.clip}` : null,
  duration: Math.max(0, ...[...project.pictures, ...project.sounds].flatMap((track) => track.clips.map((clip) => clip.start + clip.length))),
});

function keep() {
  if (project) projects.set(project.id, { project, changed: Date.now() });
}

const wanted = options.get("editor");
if (wanted) {
  project = makeMontage(wanted === "montage" ? 6 : Number(wanted) || 6);
  projects.set(project.id, { project, changed: now });
}

let head = { playing: false, at: 0 };
let headTimer: ReturnType<typeof setInterval> | undefined;
let quiet = () => {};

// Answers ----------------------------------------------------------------------------------------------

type Answers = { [K in keyof Commands]: (args: Commands[K][0]) => Commands[K][1] | Promise<Commands[K][1]> };

const answers: Answers = {
  page_drawn: () => {},
  start: async () => {
    await serve();
    return {
      settings: world, recording: situation(), clips, albums, games: known, jobs, version: "0.1.0",
      platform: (options.get("platform") as Start["platform"]) ?? "windows", missing: [], toolsReady: options.get("tools") !== "missing", update: null, leaving: options.has("leaving") ? { making: 1, unsaved: false } : null,
    };
  },
  set_settings: ({ settings }) => {
    if (options.get("disk") === "refused" && settings.clipsFolder !== world.clipsFolder) fail("notAllowed");
    world = settings;
  },
  hardware: async ({ test }) => {
    await sleep(test ? 1400 : 60);
    return hardware;
  },
  recommend: ({ quality }) => {
    const [height, fps, bitrate] = { light: [720, 60, 8000], balanced: [1080, 60, 20_000], high: [1440, 60, 40_000], ultra: [1440, 120, 70_000], custom: [world.record.height, world.record.fps, world.record.bitrate] }[quality];
    const record: RecordSettings = { ...world.record, automatic: true, quality, height, fps, bitrate, codec: "h264", encoder: "nvenc" };
    return { record, reasons: ["encoderOnCard", "h264PlaysEverywhere", height === 1440 ? "screenSize" : "smallerThanScreen", "enoughMemory"] };
  },
  audio_devices: () => ({
    inputs: [{ id: "mic1", name: "Microphone (USB Audio Device)" }, { id: "mic2", name: "Headset (Arctis 7)" }],
    programs: [{ program: "discord.exe", name: "Discord" }, { program: "chrome.exe", name: "Chrome" }, { program: "spotify.exe", name: "Spotify" }],
  }),
  watch_levels: ({ on }) => {
    clearInterval(levelTimer);
    if (!on) return;
    levelTimer = setInterval(() => {
      const t = performance.now() / 1000;
      const talk = Math.sin(t * 0.8) > 0 ? 0.3 + 0.3 * Math.abs(Math.sin(t * 7)) + Math.random() * 0.15 : 0.02;
      emit("levels", { game: 0.35 + 0.25 * Math.abs(Math.sin(t * 2.2)) + Math.random() * 0.1, mic: talk, system: 0.18 + 0.1 * Math.abs(Math.sin(t * 5)), app: talk * 0.7 });
    }, 60);
  },
  suspend_hotkeys: () => {},

  set_replay: ({ on }) => {
    replay = on;
    if (!on) stats.buffered = 0;
    emit("recording", situation());
  },
  save_clip: async ({ seconds }) => {
    if (!situation().active) fail("nothingRecorded");
    await sleep(260);
    const clip = makeClip(`n${nextId++}`, "blockhaven", "replay", Date.now(), Math.max(3, Math.min(seconds ?? 999, stats.buffered)), random);
    add(clip);
    return clip;
  },
  toggle_recording: () => {
    if (state === "problem" && !region) fail("nothingRecorded");
    if (stats.recording === null) {
      stats.recording = 0;
      marks = [];
    } else {
      add({ ...makeClip(`n${nextId++}`, region ? null : "blockhaven", "recording", Date.now(), Math.max(2, stats.recording), random), markers: marks });
      stats.recording = null;
      region = false;
    }
    stats.paused = false;
    emit("recording", situation());
  },
  pause_recording: ({ paused }) => {
    stats.paused = paused && stats.recording !== null;
    emit("recording", situation());
    emit("stats", stats);
  },
  add_marker: ({ label }) => {
    if (stats.recording === null) return fail("nothingRecorded");
    marks = [...marks, { at: stats.recording, label }];
  },
  snip: async ({ mode }) => {
    await sleep(500);
    if (mode === "video") {
      if (stats.recording !== null) return;
      region = true;
      stats.recording = 0;
      stats.paused = false;
      marks = [];
      return emit("recording", situation());
    }
    const clip = makeClip(`n${nextId++}`, "blockhaven", "screenshot", Date.now(), 0, random);
    add(clip);
    emit("editImage", { id: clip.id });
  },
  take_screenshot: () => {
    const clip = makeClip(`n${nextId++}`, "blockhaven", "screenshot", Date.now(), 0, random);
    add(clip);
    return clip;
  },
  mute_mic: (args) => {
    muted = args.muted;
    emit("recording", situation());
  },

  update_clip: ({ id, change: how }) => change([id], (clip) => ({ ...clip, ...how }))[0] ?? fail("missing"),
  trash_clips: ({ ids }) => void change(ids, (clip) => ({ ...clip, trashed: Date.now() })),
  restore_clips: ({ ids }) => void change(ids, (clip) => ({ ...clip, trashed: null })),
  delete_clips: ({ ids }) => {
    clips = clips.filter((clip) => !ids.includes(clip.id));
    emit("clips", { added: [], changed: [], removed: ids });
  },
  projects_with: () => [],
  import_clips: async ({ paths }) => {
    await sleep(500);
    return paths.map((path) => {
      const clip = { ...makeClip(`n${nextId++}`, null, "imported", Date.now(), 24, random), title: path.split(/[\\/]/).at(-1)!.replace(/\.\w+$/, "") };
      add(clip);
      return clip;
    });
  },
  copy_clips: () => {},
  drag_clips: () => true,
  reveal_clip: () => {},
  set_albums: () => {},
  storage: () => ({
    clipsBytes: clips.filter((clip) => !clip.trashed).reduce((sum, clip) => sum + clip.bytes, 0),
    trashBytes: clips.filter((clip) => clip.trashed).reduce((sum, clip) => sum + clip.bytes, 0),
    cacheBytes: 412e6, ...DISKS[options.get("disk") ?? ""] ?? { freeBytes: 233e9, totalBytes: 931e9, writable: true }, folder: world.clipsFolder ?? "C:\\Users\\You\\Videos\\Snapclutch",
  }),
  clear_cache: () => sleep(300) as never,

  set_game: ({ game }) => {
    const at = known.findIndex((one) => one.id === game.id);
    if (at >= 0) Object.assign(known[at], game);
    else known.push({ ...game, clips: 0, running: true, lastPlayed: null, icon: null, offers: [] });
    emit("games", known);
  },
  forget_game: ({ id }) => {
    known.splice(known.findIndex((game) => game.id === id), 1);
    emit("games", known);
  },
  running_programs: async () => {
    await sleep(300);
    return [
      { program: "castlesmith.exe", name: "Castlesmith", icon: null },
      { program: "discord.exe", name: "Discord", icon: null },
      { program: "chrome.exe", name: "Chrome", icon: null },
      { program: "paintbox.exe", name: "Paintbox", icon: null },
    ];
  },

  quick_export: ({ id, from, to, output }) => exported(find(id), from, to, output),
  plan_fit: async ({ id, from, to, targetMb }) => {
    await sleep(180);
    const clip = find(id);
    return plan((to ?? clip.duration) - (from ?? 0), targetMb);
  },
  cancel_job: ({ id }) => {
    const job = jobs.find((one) => one.id === id);
    if (!job) return;
    jobs = jobs.map((one) => (one.id === id ? { ...one, state: "cancelled" } : one));
    emit("job", { ...job, state: "cancelled" });
  },
  dismiss_job: ({ id }) => void (jobs = jobs.filter((job) => job.id !== id)),
  copy_files: () => {},

  // What the Rust side answers, written down once.
  catalog: async () => (await import("./catalog.json")).default as unknown as Catalog,
  projects: () => [...projects.values()].sort((a, b) => b.changed - a.changed).map(info),
  project_new: ({ clip }) => {
    project = makeProject(clip ? find(clip) : null);
    keep();
    return project;
  },
  project_open: ({ id }) => (project = projects.get(id)?.project ?? fail("missing")),
  project_current: () => project,
  project_set: (args) => {
    project = args.project;
    keep();
  },
  project_delete: ({ id }) => void projects.delete(id),
  project_add: async ({ from }) => {
    if (from.type === "clip") return mediaOf(find(from.id));
    await sleep(from.type === "hit" ? 2600 : 600);
    const name = from.type === "hit" ? from.hit.title : from.path.split(/[\\/]/).at(-1)!;
    const kind = from.type === "hit" ? (from.video ? "video" : "audio") : /\.(png|jpe?g|webp|gif)$/i.test(name) ? "image" : /\.(mp3|wav|ogg|flac|m4a)$/i.test(name) ? "audio" : "video";
    const seen = kind === "audio" ? { width: 0, height: 0, fps: 0 } : { width: 1920, height: 1080, fps: kind === "video" ? 30 : 0 };
    const media: Media = { id: `m${nextId++}`, name: name.replace(/\.\w+$/, ""), path: name, kind, duration: kind === "image" ? 0 : from.type === "hit" ? (from.hit.duration ?? 30) : 30, ...seen, sounds: kind === "image" ? [] : [name] };
    extra.set(media.id, media);
    return media;
  },
  project_play: ({ at, from, to, looped }) => {
    clearInterval(headTimer);
    quiet();
    const start = performance.now();
    head = { playing: true, at };
    emit("playhead", head);
    if (project) quiet = mix(project, at, (media) => `/snap/clip-sound/media:${media}`);
    const end = to ?? (project ? info({ project, changed: 0 }).duration : 0);
    headTimer = setInterval(() => {
      // As a sound card would tell it: in steps, and never exactly on time.
      const passed = (performance.now() - start) / 1000 - 0.05;
      if (passed <= 0) return;
      let now = at + passed;
      if (now >= end && looped && from !== null) now = from + ((now - from) % (end - from));
      if (now >= end) {
        clearInterval(headTimer);
        quiet();
        return emit("playhead", (head = { playing: false, at: end }));
      }
      emit("playhead", (head = { playing: true, at: now }));
    }, 50);
  },
  project_pause: () => {
    clearInterval(headTimer);
    quiet();
    emit("playhead", (head = { ...head, playing: false }));
  },
  project_raster: ({ clip, frame, png }) => void rasters.push({ clip, frame, bytes: png.length }),
  project_prepare: () => {},
  project_export: ({ from, to, output }) => {
    if (!project) return fail("missing");
    const title = project.name;
    const seconds = (to ?? info({ project, changed: 0 }).duration) - (from ?? 0);
    return run({ kind: output.targetMb ? "fit" : "export", title, clips: [] }, 1.6 + Math.min(6, seconds / 20), (job) => void (job.files = [`${title}.mp4`]));
  },
  project_plan_fit: async ({ from, to, targetMb }) => {
    await sleep(260);
    return plan((to ?? (project ? info({ project, changed: 0 }).duration : 30)) - (from ?? 0), targetMb);
  },
  sound_tool: async ({ from, to }) => {
    await sleep(1200);
    const media: Media = { id: `m${nextId++}`, name: "", path: "", kind: "audio", duration: to - from, width: 0, height: 0, fps: 0, sounds: [""] };
    extra.set(media.id, media);
    return media;
  },
  sound_silences: ({ from, to }) => ([[3, 4.2], [9.5, 11]] as [number, number][]).filter(([a, b]) => a >= from && b <= to),
  sound_beats: async () => {
    await sleep(500);
    return { bpm: 118, beats: Array.from({ length: 360 }, (_, at) => 0.32 + (at * 60) / 118) };
  },

  image_document: ({ id }) => documents.get(id) ?? null,
  image_save: async ({ id, png, document, asNew, title }) => {
    const blob = fromBase64(png);
    const { width, height } = await createImageBitmap(blob);
    const old = id && !asNew ? find(id) : null;
    const clip: LibraryClip = { ...(old ?? makeClip(`n${nextId++}`, id ? find(id).game : null, "screenshot", Date.now(), 0, random)), width, height, bytes: blob.size };
    clip.title = title || clip.title;
    keepPicture(blob, `clip/${clip.id}`);
    keepPicture(await smaller(blob, 480, 270), `clip-thumb/${clip.id}`);
    documents.set(clip.id, document);
    if (old) change([clip.id], () => clip);
    else add(clip);
    return clip;
  },
  image_copy: async ({ png }) => {
    await navigator.clipboard.write([new ClipboardItem({ "image/png": fromBase64(png) })]).catch(() => {});
  },
  image_export: () => sleep(200) as never,
  image_fetch: async ({ from }) => {
    if (from.type === "clipboard") {
      for (const item of await navigator.clipboard.read().catch(() => [])) if (item.types.includes("image/png")) return keepPicture(await item.getType("image/png"));
      return null;
    }
    await sleep(from.type === "url" ? 700 : 150);
    const name = from.type === "url" ? from.url : from.path;
    if (/missing/.test(name)) return fail("offline");
    return `clip/${/hit-\d+/.exec(name)?.[0] ?? `hit-${hash(name) % 900}`}.picture`;
  },
  search_images: async ({ query, page }) => {
    await sleep(300 + Math.random() * 500);
    if (query === "offline") fail("offline");
    return { hits: query === "nothing" ? [] : imageHits(query, page), next: page < 3 ? page + 1 : null };
  },

  sources: () => sources,
  search: async ({ source, query, page }) => {
    await sleep(250 + Math.random() * 900);
    if (source === "deezer") fail("offline");
    return { hits: hits(sources.find((one) => one.id === source)!, query, page, 5), next: page < 3 ? page + 1 : null };
  },
  resolve: async ({ url }) => {
    await sleep(600);
    if (!/^https?:/.test(url)) fail("unsupported");
    return { title: "From a link", hits: hits(sources[0], "The video behind that link", 0, 11).slice(0, 1) };
  },
  preview: async ({ video }) => {
    await sleep(700);
    return video ? "clip/hit-12" : "clip-sound/c1.0";
  },
  download: ({ hit, video }) =>
    run({ kind: "download", title: hit.title, clips: [] }, 3, (job) => {
      const clip = { ...makeClip(`n${nextId++}`, null, "imported", Date.now(), hit.duration ?? 12, random), title: hit.title };
      if (video) add(clip);
      job.clips = [clip.id];
    }),
  install_tools: () => run({ kind: "tools", title: "", clips: [] }, 4, () => {}),

  open_link: ({ url }) => void open(url, "_blank"),
  check_update: async () => {
    await sleep(500);
    return options.has("update") ? { version: "0.2.0", notes: "Faster saves on older drives." } : null;
  },
  install_update: () => {},
  quit: () => {},
  stay: () => {},
};

if (options.has("jobs")) {
  setTimeout(() => {
    exported(clips[2], 0, 60, { targetMb: 20 } as Output);
    run({ kind: "download", title: "Rain on a tin roof", clips: [] }, 40, () => {});
    run({ kind: "export", title: "Goal montage", clips: [] }, 0.5, () => {}, { kind: "diskFull" });
  }, 300);
}

export async function mock<K extends keyof Commands>(command: K, args: Commands[K][0]): Promise<Commands[K][1]> {
  return structuredClone(await answers[command](args));
}

// Bytes ------------------------------------------------------------------------------------------------

const names = Object.keys(SCENES) as SceneName[];
const hash = (text: string) => [...text].reduce((sum, char) => (sum * 31 + char.charCodeAt(0)) >>> 0, 7);

function subject(id: string): { scene: SceneName; seed: number; duration: number; clip?: LibraryClip; media?: Media } {
  const name = id.replace(/^(clip:|media:)/, "");
  const plainId = origins.get(name) ?? name;
  const clip = clips.find((one) => one.id === plainId);
  const seed = hash(plainId) % 9973;
  if (clip) return { scene: clip.game ? SCENE_OF[clip.game] : clip.kind === "imported" ? names[seed % 7] : "desk", seed, duration: clip.duration, clip };
  const media = extra.get(name);
  return { scene: names[seed % names.length], seed, duration: media?.duration || 20, media };
}
/** Which kind of sound a stream is, for how it is heard and drawn. */
const roleOf = (of: ReturnType<typeof subject>, stream: number) => of.clip?.tracks[stream]?.role ?? (of.media?.kind === "audio" ? "music" : "game");

function order(path: string): Order | null {
  const url = new URL(path, "http://snap/");
  const [kind, id = ""] = url.pathname.slice(1).split("/");
  if (id.endsWith(".picture")) return { type: "thumb", ...subject(id.slice(0, -8)), at: 10, width: 1600, height: 900 };
  const of = subject(id.replace(/\.\d+$/, ""));
  const middle = of.duration / 2;
  if (kind === "clip" || kind === "media") {
    if (of.clip?.kind === "screenshot" || of.media?.kind === "image") return { type: "thumb", scene: of.scene, seed: of.seed, at: 0, width: 1920, height: 1080 };
    return { type: "video", scene: of.scene, seed: of.seed, duration: of.duration };
  }
  if (kind === "clip-thumb") return { type: "thumb", scene: of.scene, seed: of.seed, at: middle, width: 480, height: 270 };
  if (kind === "strip") return { type: "strip", scene: of.scene, seed: of.seed, duration: of.duration, count: Number(url.searchParams.get("count") ?? 10), height: Number(url.searchParams.get("height") ?? 60) };
  if (kind === "icon") return SCENE_OF[id] ? { type: "icon", scene: SCENE_OF[id] } : null;
  if (kind === "clip-sound") return { type: "sound", seed: of.seed, duration: of.duration, role: roleOf(of, Number(id.split(".").at(-1))) };
  return null;
}

/** The same loudness that the sound has, as the lowest and highest value of each piece. */
async function wave(path: string): Promise<Blob> {
  const { loudness } = await import("./loudness");
  const url = new URL(path, "http://snap/");
  const id = url.pathname.split("/").at(-1)!;
  const of = subject(id.replace(/\.\d+$/, ""));
  const role = roleOf(of, Number(id.split(".").at(-1)));
  const count = Number(url.searchParams.get("count") ?? 600);
  const from = Number(url.searchParams.get("from") ?? 0);
  const to = Number(url.searchParams.get("to") ?? of.duration);
  const peaks = new Int16Array(count * 2);
  for (let i = 0; i < count; i++) {
    const value = loudness(role, of.seed, from + ((i + 0.5) / count) * (to - from)) * (0.72 + 0.28 * Math.abs(Math.sin(i * 12.9898)));
    peaks[i * 2] = -value * 32_000;
    peaks[i * 2 + 1] = value * 32_000;
  }
  return new Blob([peaks], { type: "application/octet-stream" });
}

let served: Promise<void> | undefined;

function serve(): Promise<void> {
  return (served ??= (async () => {
    const artists = Array.from({ length: 3 }, () => new Worker(new URL("./artist.ts", import.meta.url), { type: "module" }));
    const waiting = new Map<number, (blob: Blob) => void>();
    let asked = 0;
    for (const artist of artists) {
      artist.onmessage = ({ data }) => {
        waiting.get(data.id)?.(data.blob);
        waiting.delete(data.id);
      };
    }
    // One of them only films, so that pictures never wait for a video.
    const paint = (order: Order) =>
      new Promise<Blob>((done) => {
        waiting.set(++asked, done);
        (order.type === "video" ? artists[0] : artists[1 + (asked % 2)]).postMessage({ id: asked, order });
      });
    navigator.serviceWorker.addEventListener("message", async ({ data, ports }) => {
      const path = data.snap as string;
      const picture = pictureAt(path);
      if (picture) return ports[0].postMessage(picture);
      const what = path.startsWith("wave/") ? null : order(path);
      ports[0].postMessage(path.startsWith("wave/") ? await wave(path) : what ? await paint(what) : null);
    });
    navigator.serviceWorker.startMessages();
    await navigator.serviceWorker.register("/src/mock/serve.js", { scope: "/" });
    await navigator.serviceWorker.ready;
    if (!navigator.serviceWorker.controller) await new Promise((done) => navigator.serviceWorker.addEventListener("controllerchange", done, { once: true }));
  })());
}
