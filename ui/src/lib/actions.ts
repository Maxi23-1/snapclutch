// What can be done with clips and with the recorder, for buttons, menus, keys and the command palette alike.

import type { FitPlan, Id, LibraryClip, Marker, Output } from "./api";
import { call, pickFiles, pickSavePath } from "./bridge";
import { span } from "./format";
import { t, tn } from "./i18n.svelte";
import { library } from "./library.svelte";
import { around } from "./marks";
import { nav } from "./nav.svelte";
import { app, attempt, dismissJob, setAlbums, toast, updateClip } from "./state.svelte";
import { askName, confirm, sheets, type Cut } from "./sheets.svelte";

// The recorder -----------------------------------------------------------------------------------------

/** Length of the first clip shortcut, or everything there is. */
export const clipSeconds = () => app.settings.hotkeys.find((key) => key.action === "clip")?.seconds ?? null;

export async function saveClip(seconds = clipSeconds()) {
  const clip = await attempt(call("save_clip", { seconds }));
  if (!clip) return;
  const inView = nav.now.page === "library" && !nav.now.clip && library.shown.some((one) => one.id === clip.id);
  if (!inView) toast(t("clip.saved"), { tone: "good", action: { label: t("action.open"), run: () => openClip(clip.id) } });
}

export const toggleRecording = () => attempt(call("toggle_recording"));
export const setReplay = (on: boolean) => attempt(call("set_replay", { on }));
export const muteMic = (muted: boolean) => attempt(call("mute_mic", { muted }));

export async function takeScreenshot() {
  const clip = await attempt(call("take_screenshot"));
  if (clip) toast(t("clip.screenshotSaved"), { tone: "good", action: { label: t("action.open"), run: () => openClip(clip.id) } });
}

/** Opens the tool over the whole screen. What becomes of the picture is up to the settings. */
export const snip = () => attempt(call("snip", { mode: "photo" }));
/** The same tool, and the part that is chosen is recorded until it is stopped like any recording by hand. */
export const snipVideo = () => attempt(call("snip", { mode: "video" }));

export const pauseRecording = (paused: boolean) => attempt(call("pause_recording", { paused }));
export async function addMarker() {
  if ((await attempt(call("add_marker", { label: "" }).then(() => true))) === true) toast(t("clip.marked"));
}

// Going to a clip --------------------------------------------------------------------------------------

/** `at` is where it begins, if not at its start. */
export function openClip(id: Id, at?: number) {
  const { shelf } = nav.now;
  nav.go({ page: "library", shelf: nav.now.page === "library" ? shelf : "all", clip: id, at });
}

export async function openInEditor(clip: LibraryClip) {
  const project = await attempt(call("project_new", { clip: clip.id }));
  if (!project) return;
  app.project = { id: project.id, name: project.name };
  nav.go({ page: "editor" });
}

/** The picture with everything that can be drawn on it. */
export const editPicture = (id: Id) => nav.go({ page: "image", clip: id });

// Sharing ----------------------------------------------------------------------------------------------

export const whole = (clip: LibraryClip): Cut => ({ clip, from: 0, to: clip.duration, volumes: null });

export function output(change: Partial<Output> = {}): Output {
  const { codec, effort } = app.settings.export;
  return { targetMb: null, quality: 80, codec, height: 0, fps: 0, effort, split: false, path: null, copy: false, ...change };
}

export const exportCut = ({ clip, from, to, volumes }: Cut, change: Partial<Output>) =>
  attempt(call("quick_export", { id: clip.id, from, to, volumes, output: output(change) }));

/** Makes it small enough and copies it, or explains why that would look bad. */
export async function copyToFit(cut: Cut, mb = app.settings.export.targetMb, shorten?: (seconds: number) => void) {
  if (cut.clip.kind === "screenshot") return copyFiles([cut.clip.id]);
  const plan = await attempt(call("plan_fit", { id: cut.clip.id, from: cut.from, to: cut.to, targetMb: mb }));
  if (!plan) return;
  if (!plan.fits) return void (sheets.open = { type: "fit", cut, mb, plan, longest: await longestEnd(cut, mb, plan), shorten });
  await exportCut(cut, { targetMb: mb, copy: true });
}

/**
 * How many whole seconds of the end fit, or 0. The end can be harder than the clip as a whole, so it is asked about
 * itself: otherwise the same question would come back after the answer.
 */
async function longestEnd(cut: Cut, mb: number, plan: FitPlan): Promise<number> {
  let seconds = Math.floor(((cut.to - cut.from) * plan.targetBytes) / plan.minimumBytes);
  for (let tries = 0; tries < 5 && seconds >= 3; tries++) {
    const end = await attempt(call("plan_fit", { id: cut.clip.id, from: cut.to - seconds, to: cut.to, targetMb: mb }));
    if (!end) return 0;
    if (end.fits) return seconds;
    seconds = Math.min(seconds - 1, Math.floor((seconds * end.targetBytes) / end.minimumBytes));
  }
  return 0;
}

/** Several at once end up in the clipboard together. */
export async function copyManyToFit(ids: Id[]) {
  const clips = ids.map((id) => app.clipById.get(id)).filter((clip) => clip !== undefined);
  if (clips.length === 1) return copyToFit(whole(clips[0]));
  const mb = app.settings.export.targetMb;
  const jobs: Id[] = [];
  let tooLarge = 0;
  for (const clip of clips) {
    if (clip.kind === "screenshot") continue;
    const plan = await attempt(call("plan_fit", { id: clip.id, from: null, to: null, targetMb: mb }));
    if (!plan?.fits) {
      tooLarge++;
      continue;
    }
    const job = await exportCut(whole(clip), { targetMb: mb });
    if (job) jobs.push(job);
  }
  if (tooLarge) toast(tn("share.tooLarge", tooLarge), { tone: "bad" });
  if (!jobs.length) return;
  const watch = setInterval(() => {
    const mine = app.jobs.filter((job) => jobs.includes(job.id));
    if (mine.some((job) => job.state === "running" || job.state === "waiting")) return;
    clearInterval(watch);
    const paths = mine.flatMap((job) => job.files);
    if (paths.length) attempt(call("copy_files", { paths })).then(() => toast(tn("share.copied", paths.length), { tone: "good" }));
  }, 250);
}

/** In full quality, with all sounds mixed into one. `raw` keeps the files as they are. */
export async function copyFiles(ids: Id[], raw = false) {
  await attempt(call("copy_clips", { ids, raw }).then(() => toast(tn("share.copied", ids.length), { tone: "good" })));
}

export async function saveAs(cut: Cut, change: Partial<Output> = {}) {
  const extension = cut.clip.kind === "screenshot" ? "png" : "mp4";
  const path = await pickSavePath(`${cut.clip.title.replace(/[\\/:*?"<>|]/g, "-")}.${extension}`, extension);
  if (path) await exportCut(cut, { path, ...change });
}

/** A finished copy has been seen on its button, so its line in the list of jobs can go. */
export function forgetWhenDone(id: Id) {
  setTimeout(() => dismissJob(id), 6000);
}

/** The seconds around a bookmark, exactly as they were recorded. */
export async function clipAround(clip: LibraryClip, marker: Marker) {
  const [from, to] = around(marker.at, clip.duration);
  if (await exportCut({ clip, from, to, volumes: null }, { quality: 100 })) toast(t("mark.making", { length: span(to - from) }));
}

// Keeping order ----------------------------------------------------------------------------------------

export const setFavorite = (ids: Id[], favorite: boolean) => ids.forEach((id) => updateClip(id, { favorite }));

export async function trash(ids: Id[]) {
  if ((await attempt(call("trash_clips", { ids }).then(() => true))) !== true) return;
  library.clear();
  toast(tn("clip.trashed", ids.length), { action: { label: t("action.undo"), run: () => attempt(call("restore_clips", { ids })) } });
}

export const restore = (ids: Id[]) => attempt(call("restore_clips", { ids }).then(() => library.clear()));

export async function deleteForever(ids: Id[]) {
  const projects = await call("projects_with", { ids }).catch(() => []);
  const names = projects.map((name) => name || t("projects.untitled")).join(", ");
  const text = names ? `${t("clip.deleteText")} ${t("clip.deleteUsed", { names })}` : t("clip.deleteText");
  const sure = await confirm({ title: tn("clip.deleteTitle", ids.length), text, action: t("action.delete"), danger: true });
  if (!sure) return;
  library.clear();
  await attempt(call("delete_clips", { ids }));
}

export const emptyTrash = () => deleteForever(app.clips.filter((clip) => clip.trashed !== null).map((clip) => clip.id));

const VIDEO = ["mp4", "mov", "mkv", "webm", "avi", "m4v", "gif", "png", "jpg", "jpeg"];

export async function importFiles(paths?: string[]) {
  const from = paths ?? (await pickFiles({ many: true, filters: [{ name: t("library.videos"), extensions: VIDEO }] }));
  if (!from.length) return;
  const added = await attempt(call("import_clips", { paths: from }));
  if (added?.length) toast(tn("library.imported", added.length), { tone: "good" });
}

export async function newAlbum(ids: Id[] = []): Promise<Id | null> {
  const name = (await askName({ title: t("album.new"), label: t("album.name") }))?.trim();
  if (!name) return null;
  const id = crypto.randomUUID();
  setAlbums([...app.albums, { id, name }]);
  addToAlbum(ids, id);
  return id;
}

export async function renameAlbum(id: Id) {
  const album = app.albums.find((one) => one.id === id);
  if (!album) return;
  const name = (await askName({ title: t("album.rename"), label: t("album.name"), value: album.name }))?.trim();
  if (name) setAlbums(app.albums.map((one) => (one.id === id ? { ...one, name } : one)));
}

export async function deleteAlbum(id: Id) {
  const album = app.albums.find((one) => one.id === id);
  if (!album) return;
  const sure = await confirm({ title: t("album.deleteTitle", { name: album.name }), text: t("album.deleteText"), action: t("album.delete"), danger: true });
  if (!sure) return;
  for (const clip of app.clips) if (clip.albums.includes(id)) updateClip(clip.id, { albums: clip.albums.filter((one) => one !== id) });
  setAlbums(app.albums.filter((one) => one.id !== id));
  if (nav.now.shelf === `album:${id}`) nav.replace({ page: "library", shelf: "all" });
}

export function addToAlbum(ids: Id[], album: Id) {
  for (const id of ids) {
    const clip = app.clipById.get(id);
    if (clip && !clip.albums.includes(album)) updateClip(id, { albums: [...clip.albums, album] });
  }
}

/** On all of them if one was without it. */
export function toggleAlbum(ids: Id[], album: Id) {
  const clips = ids.map((id) => app.clipById.get(id)).filter((clip) => clip !== undefined);
  if (clips.some((clip) => !clip.albums.includes(album))) return addToAlbum(ids, album);
  for (const clip of clips) updateClip(clip.id, { albums: clip.albums.filter((one) => one !== album) });
}
