// What the window knows. The Rust side is the owner: it sends what changed, and this mirrors it.

import type { IconName } from "../components/Icon.svelte";
import type { Album, AppError, AudioRole, Events, GameInfo, GameProfile, Id, Job, LibraryClip, Loss, Media, Recording, RecordSettings, Settings, Start } from "./api";
import { call, listen, type FileDrop } from "./bridge";
import { setLanguage, t, tn, type Key } from "./i18n.svelte";
import { applyLook } from "./look";
import { confirm } from "./sheets.svelte";
import { mark } from "./timing";

/** Something that the open page can do, for the list of shortcuts and for the command palette. */
export interface Command {
  id: string;
  label: string;
  /** Heading in the list of shortcuts. */
  group: string;
  icon?: IconName;
  keys: string;
  /** Can be found in the palette. */
  run?: () => void;
}

/** Lists come and go whole, so they are kept out of deep reactivity. */
class App {
  version = $state("");
  platform = $state<Start["platform"]>("windows");
  missing = $state.raw<string[]>([]);
  toolsReady = $state(true);
  settings = $state.raw<Settings>({} as Settings);
  recording = $state.raw<Recording>({ active: false, on: true, problem: null, game: null, target: null, micMuted: false, stats: null, silent: [], elsewhere: false, keysBlocked: false });
  /** Newest first, with the trash. */
  clips = $state.raw<LibraryClip[]>([]);
  albums = $state.raw<Album[]>([]);
  games = $state.raw<GameInfo[]>([]);
  jobs = $state.raw<Job[]>([]);
  levels = $state.raw<Partial<Record<AudioRole, number>>>({});

  clipById = $derived(new Map(this.clips.map((clip) => [clip.id, clip])));
  gameById = $derived(new Map(this.games.map((game) => [game.id, game])));
  /** The newest job of each clip. */
  jobByClip = $derived(new Map(this.jobs.flatMap((job) => job.clips.map((clip) => [clip, job] as const))));

  /** The command palette is open. */
  finding = $state(false);
  /** The project that is open in the editor, so that other pages can add to it. */
  project = $state.raw<{ id: Id; name: string } | null>(null);
  /** Added to the project from other pages. The editor puts them on the timeline once it is back. */
  arrivals: Media[] = [];
  /** What the open page can do. */
  commands = $state.raw<(() => Command[]) | null>(null);
  /** Takes files that are dropped on the window, instead of the library. */
  dropper: ((event: FileDrop) => void) | null = null;
}

export const app = new App();

// Short messages ---------------------------------------------------------------------------------------

export interface Toast {
  id: number;
  text: string;
  tone: "plain" | "good" | "bad";
  action?: { label: string; run: () => void };
}

let nextToast = 1;
export const toasts = $state<Toast[]>([]);

export function toast(text: string, options: Partial<Pick<Toast, "tone" | "action">> = {}) {
  const id = nextToast++;
  toasts.push({ id, text, tone: "plain", ...options });
  if (toasts.length > 3) toasts.shift();
  setTimeout(() => dismiss(id), options.action ? 7000 : 4500);
}

export function dismiss(id: number) {
  const at = toasts.findIndex((item) => item.id === id);
  if (at >= 0) toasts.splice(at, 1);
}

/** What went wrong, in words that say what to do next. */
export function describe(error: unknown): string {
  const kind = (error as AppError | null)?.kind ?? "other";
  return t(`error.${kind}` as Key);
}

/** Waits for something and turns a failure into a message. Answers `undefined` if it failed. */
export async function attempt<T>(work: Promise<T>): Promise<T | undefined> {
  try {
    return await work;
  } catch (error) {
    if ((error as AppError)?.kind !== "cancelled") toast(describe(error), { tone: "bad" });
    return undefined;
  }
}

// Settings ---------------------------------------------------------------------------------------------

const SAVE_AFTER = 180;
let saving: ReturnType<typeof setTimeout> | undefined;

function use(settings: Settings) {
  app.settings = settings;
  applyLook(settings);
}

/** Shows a change at once and hands it over when the hand rests, since sliders send many. */
export function saveSettings(change: Partial<Settings>) {
  use({ ...app.settings, ...change });
  clearTimeout(saving);
  saving = setTimeout(flushSettings, SAVE_AFTER);
}

export function flushSettings() {
  if (saving === undefined) return;
  clearTimeout(saving);
  saving = undefined;
  attempt(call("set_settings", { settings: app.settings }));
}

/**
 * Changes how things are recorded. A game holds a whole set of its own, so whatever it has not changed
 * must follow.
 */
export function saveRecord(change: Partial<RecordSettings>) {
  const before = app.settings.record;
  saveSettings({ record: { ...before, ...change } });
  for (const game of app.games) {
    if (!game.record) continue;
    const follows = Object.fromEntries(
      Object.entries(change).filter(([name]) => {
        const key = name as keyof RecordSettings;
        return JSON.stringify(game.record![key]) === JSON.stringify(before[key]);
      }),
    );
    if (Object.keys(follows).length) saveGame(game, { record: { ...game.record, ...follows } });
  }
}

const gameTimers = new Map<Id, ReturnType<typeof setTimeout>>();

export function saveGame(game: GameProfile, change: Partial<GameProfile>) {
  app.games = app.games.map((one) => (one.id === game.id ? { ...one, ...change } : one));
  clearTimeout(gameTimers.get(game.id));
  gameTimers.set(
    game.id,
    setTimeout(() => {
      const now = app.gameById.get(game.id);
      if (!now) return;
      const { id, name, programs, custom, ignored, record, events } = now;
      attempt(call("set_game", { game: { id, name, programs, custom, ignored, record, events } }));
    }, SAVE_AFTER),
  );
}

export const see = (name: string) =>
  app.settings.seen.includes(name) || saveSettings({ seen: [...app.settings.seen, name] });

// The clips --------------------------------------------------------------------------------------------

function changeClips({ added, changed, removed }: { added: LibraryClip[]; changed: LibraryClip[]; removed: Id[] }) {
  const news = new Map([...changed, ...added].map((clip) => [clip.id, clip]));
  const gone = new Set(removed);
  const kept = app.clips.filter((clip) => !gone.has(clip.id)).map((clip) => {
    const next = news.get(clip.id);
    news.delete(clip.id);
    return next ?? clip;
  });
  app.clips = news.size ? [...news.values(), ...kept].sort((a, b) => b.created - a.created) : kept;
}

/** Shows a change at once and takes it back if it could not be kept. */
export async function updateClip(id: Id, change: Partial<Pick<LibraryClip, "title" | "favorite" | "albums" | "game" | "markers">>) {
  const before = app.clipById.get(id);
  if (!before) return;
  changeClips({ added: [], changed: [{ ...before, ...change }], removed: [] });
  const done = await attempt(call("update_clip", { id, change }));
  changeClips({ added: [], changed: [done ?? before], removed: [] });
}

export function setAlbums(albums: Album[]) {
  app.albums = albums;
  attempt(call("set_albums", { albums }));
}

function changeJob(job: Job) {
  app.jobs = app.jobs.some((one) => one.id === job.id) ? app.jobs.map((one) => (one.id === job.id ? job : one)) : [...app.jobs, job];
  if (job.kind === "tools" && job.state === "done") app.toolsReady = true;
}

export function dismissJob(id: Id) {
  app.jobs = app.jobs.filter((job) => job.id !== id);
  call("dismiss_job", { id }).catch(() => {});
}

const offerUpdate = ({ version }: { version: string }) =>
  toast(t("about.new", { version }), { action: { label: t("about.install"), run: () => attempt(call("install_update")) } });

async function askToLeave({ making, unsaved }: Loss) {
  const text = [making ? tn("leave.making", making) : "", unsaved ? t("leave.unsaved") : ""].filter(Boolean).join(" ");
  if (await confirm({ title: t("leave.title"), text, action: t("leave.quit"), danger: true })) attempt(call("quit"));
  else attempt(call("stay"));
}

// The beginning ----------------------------------------------------------------------------------------

export async function start() {
  mark("page script");
  // The app looks for new clips as soon as it has answered, so what it says meanwhile waits here.
  let early: (() => void)[] | null = [];
  const hear = <K extends keyof Events>(event: K, handle: (news: Events[K]) => void) =>
    listen(event, (news) => (early ? early.push(() => handle(news)) : handle(news)));
  const [first] = await Promise.all([
    call("start"),
    hear("recording", (recording) => (app.recording = { ...recording, stats: recording.stats ?? (recording.active ? app.recording.stats : null) })),
    hear("stats", (stats) => (app.recording = { ...app.recording, stats })),
    hear("levels", (levels) => (app.levels = levels)),
    hear("clips", changeClips),
    hear("games", (games) => (app.games = games)),
    hear("job", changeJob),
    hear("settings", (settings) => {
      // Our own change is on its way and newer.
      if (saving === undefined) use(settings);
    }),
    hear("update", offerUpdate),
    hear("leaving", askToLeave),
    hear("unsaved", (error) => toast(`${t("projects.unsaved")} ${describe(error)}`, { tone: "bad" })),
  ]);
  mark("answer from the app");
  Object.assign(app, {
    version: first.version,
    platform: first.platform,
    missing: first.missing,
    toolsReady: first.toolsReady,
    recording: first.recording,
    clips: first.clips.toSorted((a, b) => b.created - a.created),
    albums: first.albums,
    games: first.games,
    jobs: first.jobs,
  });
  use(first.settings);
  await setLanguage(first.settings.language);

  const missed = early;
  early = null;
  missed.forEach((tell) => tell());
  if (first.update) offerUpdate(first.update);
  if (first.leaving) askToLeave(first.leaving);
  addEventListener("pagehide", flushSettings);
}
