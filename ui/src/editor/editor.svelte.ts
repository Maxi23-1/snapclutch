// The open project: what is selected, every change with its undo, and playing. The window owns the project
// and sends it whole after each change. The Rust side plays the sound, saves and exports.

import type { AppError, Commands, Content, EffectConfig, Events, FitPlan, Hit, Id, Media, Output, PictureClip, Project, SoundClip, SoundTrack, Transition } from "../lib/api";
import { call, listen } from "../lib/bridge";
import { t, tn, type Key } from "../lib/i18n.svelte";
import { app, attempt, describe, toast } from "../lib/state.svelte";
import { pulse, type Beats } from "./beats.svelte";
import * as edit from "./edit";
import { animate } from "./frames";
import { COLOURS, ELSEWHERE, colourFor } from "./palette";
import { mediaOf } from "./scene";
import { strips } from "./strips.svelte";
import { BAR, beatOf, firstBar, firstBeatIn, fitting, nearestLine, type Tempo } from "./tempo";
import { tiles } from "./tiles";
import { forgetSent, sendTitles } from "./titles";
import { even, shaped, type Shape } from "./upright";
import { View } from "./view.svelte";
import { waves } from "./waves.svelte";

/** A marked stretch, on some tracks or on all of them. */
export interface Range {
  from: number;
  to: number;
  tracks: Set<Id> | null;
}

/** Something on its way from the side panel, or from another program, to the timeline. */
export interface Carried {
  title: string;
  picture: string | null;
  duration: number | null;
  /** What it becomes, so that it only goes where it can be. */
  as: "video" | "picture" | "sound" | "transition" | "effect";
  x: number;
  y: number;
}
/** Where on the timeline something is let go. A track of `null` asks for a new one. */
export interface Spot {
  at: number;
  track: Id | null;
  side: edit.Side;
}
/** A download that will be a clip soon. */
export interface Coming extends Spot {
  id: number;
  title: string;
  duration: number;
}

export type From = Commands["project_add"][0]["from"];
export type Panel = "clips" | "online" | "texts" | "effects" | "transitions";
export type Tab = "picture" | "effects" | "sound" | "canvas" | "mix";
export type SoundTool = Commands["sound_tool"][0]["tool"]["type"];

/** The part that a hand holds, as long as it does. */
type Held = { pictures: { track: Id; clips: PictureClip[] }[]; sounds: { track: Id; clips: SoundClip[] }[]; length: number; project: Id };

const MOST_STEPS = 500;
const remember = (name: string, value: string) => {
  try {
    localStorage.setItem(`editor.${name}`, value);
  } catch {
    // Only a convenience.
  }
};
const recall = (name: string) => {
  try {
    return localStorage.getItem(`editor.${name}`);
  } catch {
    return null;
  }
};

class Editor {
  project = $state.raw<Project | null>(null);
  loaded = $state(false);
  clips = $state.raw<Set<Id>>(new Set());
  /** The selected clip that was pointed at. The others may only be linked to it. */
  main = $state<Id | null>(null);
  range = $state.raw<Range | null>(null);
  /** Seconds. Where playing starts and new things go. */
  cursor = $state(0);
  /** The moment that is seen, which moves while it plays. */
  now = $state(0);
  playing = $state(false);
  looping = $state(false);
  /** Whether deleting and trimming on the main track pulls the rest together. */
  magnet = $state(recall("magnet") !== "off");
  snapping = $state(recall("snapping") !== "off");
  /** Shows the volume line of every sound. */
  lines = $state(false);
  grid = $state(true);
  /** Recordings whose beats are shown on their clips. */
  beaten = $state.raw<Set<string>>(new Set());
  panel = $state<Panel | null>((recall("panel") as Panel | null) ?? "clips");
  tab = $state<Tab>("canvas");
  /** One of the selected sounds, or all of them. */
  sound = $state<Id | null>(null);
  /** A transition on the timeline that is selected. */
  joint = $state.raw<{ clip: Id; side: "enter" | "leave" } | null>(null);
  /** A moment to look at while something is dragged, instead of the playhead. */
  peek = $state<number | null>(null);
  /** What the pointer is over, for the hint. */
  pointed = $state<"edge" | "picture" | "sound" | null>(null);
  /** The sound track whose settings are open. */
  track = $state<Id | null>(null);
  /** What is being worked on, to say so. */
  busy = $state<Key | null>(null);
  carried = $state.raw<Carried | null>(null);
  coming = $state.raw<Coming[]>([]);
  /** Text that is being typed in the preview. */
  typing = $state<Id | null>(null);
  /** An effect whose place is moved in the preview. */
  aiming = $state<number | null>(null);

  readonly view = new View(() => this.length);

  #past = $state.raw<Project[]>([]);
  #future = $state.raw<Project[]>([]);
  /** Before the drag or slider that is still going on. */
  #before: Project | null = null;
  #timer: ReturnType<typeof setTimeout> | undefined;
  #sent: Promise<unknown> = Promise.resolve();
  #unsent = false;
  #held: Held | null = null;
  #unlisten: (() => void)[] = [];
  /** How long sounds turned out to be, in seconds. */
  #lengths = new Map<string, number>();
  /** Told about a media that can be shown better now. */
  renewed: (media: Id) => void = () => {};

  length = $derived(this.project ? edit.lengthOf(this.project) : 0);
  empty = $derived(!this.project || edit.clipsOf(this.project).length === 0);
  canUndo = $derived(this.#past.length > 0);
  canRedo = $derived(this.#future.length > 0);
  fps = $derived(this.project?.canvas.fps ?? 60);
  media = $derived(new Map(this.project?.media.map((media) => [media.id, media])));
  chosen = $derived(this.project ? edit.clipsOf(this.project).filter((clip) => this.clips.has(clip.id)) : []);
  pictures = $derived(this.chosen.filter(edit.isPicture));
  sounds = $derived(this.chosen.filter((clip): clip is SoundClip => !edit.isPicture(clip)));
  /** The picture whose numbers are shown. */
  picture = $derived(this.pictures.find((clip) => clip.id === this.main) ?? this.pictures[0] ?? null);
  /** The sounds that a change is for. */
  tuned = $derived(this.sound ? this.sounds.filter((clip) => clip.id === this.sound) : this.sounds);
  /** Where a video goes that says nothing else. */
  ground = $derived(this.project?.pictures[0] ?? null);

  // Opening --------------------------------------------------------------------------------------------

  async open() {
    this.#unlisten = await Promise.all([listen("media", (news) => this.#hear(news)), listen("playhead", (news) => this.#follow(news))]);
    const project = await attempt(call("project_current"));
    if (project && project.id === app.project?.id) this.#enter(project);
    this.loaded = true;
    // There is nothing to put an effect on yet.
    if (this.empty) this.panel = "clips";
    // Found on the page for finding things while the editor was closed.
    for (const media of app.arrivals.splice(0)) this.place(media);
  }

  #enter(project: Project) {
    this.forgetPictures();
    forgetSent();
    this.project = edit.ordered(project);
    this.#past = this.#future = [];
    this.#before = null;
    this.#held = null;
    this.clips = new Set();
    this.main = this.range = this.sound = null;
    this.cursor = this.now = 0;
    this.tab = "canvas";
    this.beaten = new Set();
    this.view.fit();
  }

  /** Everything that costs memory. */
  close() {
    this.settle();
    this.pause();
    this.flush();
    this.#unlisten.splice(0).forEach((stop) => stop());
    this.forgetPictures();
    this.project = null;
    this.#past = this.#future = [];
    this.#held = null;
    this.carried = null;
    this.typing = this.aiming = this.joint = this.track = this.peek = null;
    this.clips = new Set();
    this.loaded = false;
  }

  /** Pictures of the sounds and videos are only of use while they are on screen. */
  forgetPictures() {
    waves.forget();
    tiles.forget();
    strips.forget();
    pulse.forget();
  }

  /** Recordings can be worked with while they are still being decoded. */
  #hear({ name, state, duration }: Events["media"]) {
    if (!name.includes(".")) {
      if (state === "ready") {
        strips.retry(name);
        this.renewed(name);
      }
      return;
    }
    if (state === "failed") return;
    waves.arrived(name, state === "ready", duration);
    if (state === "ready") {
      this.#lengths.set(name, duration);
      this.#correct(name, duration);
    }
  }

  /** The file did not tell the exact length. This is no change of the user, so no step of undo has the old one. */
  #correct(name: string, duration: number) {
    const id = name.slice(0, name.lastIndexOf("."));
    const known = this.media.get(id);
    // A video goes by its pictures.
    if (!known || known.kind !== "audio" || Math.abs(known.duration - duration) < 1e-4) return;
    const right = (project: Project): Project => {
      const ids = new Set(edit.clipsOf(project).filter((clip) => edit.sourceOf(clip) === id).map((clip) => clip.id));
      return edit.mapClips({ ...project, media: project.media.map((media) => (media.id === id ? { ...media, duration } : media)) }, ids, (clip) => edit.remeasure(clip, known.duration, duration));
    };
    this.#past = this.#past.map(right);
    this.#future = this.#future.map(right);
    this.#before &&= right(this.#before);
    this.project = right(this.project!);
    this.send();
  }

  show(panel: Panel | null) {
    this.panel = panel;
    remember("panel", panel ?? "");
  }
  setMagnet(on: boolean) {
    this.magnet = on;
    remember("magnet", on ? "on" : "off");
  }
  setSnapping(on: boolean) {
    this.snapping = on;
    remember("snapping", on ? "on" : "off");
  }

  // Changes --------------------------------------------------------------------------------------------

  /** One step that can be undone. */
  commit(project: Project) {
    const before = this.#before ?? this.project;
    this.#before = null;
    if (!before) return;
    const next = edit.ordered(project);
    if (next !== before) {
      this.#past = [...this.#past.slice(-MOST_STEPS), before];
      this.#future = [];
    }
    this.#take(next);
    this.send();
  }

  /** Shown while something is still being dragged. `heard` for what can change while it plays. */
  preview(project: Project, heard = false) {
    this.#before ??= this.project;
    this.#take(edit.ordered(project));
    if (heard) this.send();
  }

  /** Ends what `preview` began: as one step, or not at all. */
  settle(keep = true) {
    if (!this.#before) return;
    if (keep) return this.commit(this.project!);
    this.#take(this.#before);
    this.#before = null;
    this.send();
  }

  /** What the project was before the drag that is going on. */
  get base(): Project {
    return this.#before ?? this.project!;
  }

  #apply(project: Project, done: boolean) {
    done ? this.commit(project) : this.preview(project, true);
  }

  #take(project: Project) {
    this.project = project;
    if (!this.clips.size) return;
    const there = new Set(edit.clipsOf(project).map((clip) => clip.id));
    if ([...this.clips].some((id) => !there.has(id))) this.clips = new Set([...this.clips].filter((id) => there.has(id)));
    if (this.main && !this.clips.has(this.main)) this.main = this.clips.values().next().value ?? null;
    if (this.sound && !this.clips.has(this.sound)) this.sound = null;
  }

  #step(from: Project[]): [Project[], Project] | null {
    const next = from.at(-1);
    // Recordings that were added since stay known, so that every step has what it needs.
    return next && this.project ? [from.slice(0, -1), { ...next, media: this.project.media }] : null;
  }

  undo() {
    this.settle();
    const step = this.#step(this.#past);
    if (!step) return;
    this.#future = [...this.#future, this.project!];
    this.#past = step[0];
    this.#take(step[1]);
    this.send();
  }

  redo() {
    this.settle();
    const step = this.#step(this.#future);
    if (!step) return;
    this.#past = [...this.#past, this.project!];
    this.#future = step[0];
    this.#take(step[1]);
    this.send();
  }

  /** Soon, so that a slider does not send a hundred of them. */
  send() {
    this.#unsent = true;
    this.#timer ??= setTimeout(() => this.flush(), 60);
  }

  /** At once, for whoever is about to use the project on the other side. */
  flush(): Promise<unknown> {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    if (this.#unsent && this.project) {
      this.#unsent = false;
      const project = this.project;
      this.#sent = this.#sent.then(() => attempt(call("project_set", { project })));
    }
    return this.#sent;
  }

  // Selecting ------------------------------------------------------------------------------------------

  /** Whatever is linked comes along, unless somebody wants only this one. */
  select(ids: Iterable<Id>, { alone = false, main = null as Id | null } = {}) {
    if (!this.project) return;
    const wanted = [...ids];
    this.clips = alone ? new Set(wanted) : edit.withLinked(this.project, wanted);
    this.main = main ?? wanted[0] ?? null;
    this.sound = null;
    this.typing = this.aiming = null;
    const first = this.chosen.find((clip) => clip.id === this.main);
    if (!first) this.tab = "canvas";
    else if (!edit.isPicture(first)) {
      this.tab = "sound";
      // The one that was pointed at, not the others of the same recording.
      this.sound = this.sounds.length > 1 && wanted.length === 1 ? first.id : null;
    } else if (this.tab !== "effects" && !(this.tab === "sound" && this.sounds.length)) this.tab = "picture";
  }

  toggle(id: Id, alone = false) {
    if (!this.project) return;
    const group = alone ? new Set([id]) : edit.withLinked(this.project, [id]);
    const next = new Set(this.clips);
    const isOn = next.has(id);
    for (const one of group) isOn ? next.delete(one) : next.add(one);
    this.select(next, { alone: true, main: isOn ? null : id });
  }

  selectAll() {
    if (this.project) this.select(edit.tracksOf(this.project).filter((track) => !edit.isLocked(track)).flatMap((track) => track.clips.map((clip) => clip.id)), { alone: true });
  }
  /** Everything on all tracks from the cursor on. */
  selectLater() {
    if (this.project) this.select(edit.tracksOf(this.project).filter((track) => !edit.isLocked(track)).flatMap((track) => track.clips.filter((clip) => clip.start >= this.now - 1e-3).map((clip) => clip.id)), { alone: true });
  }

  setRange(range: Range | null) {
    this.range = range && range.to - range.from >= edit.LEAST ? range : null;
  }
  /** Marks from here, or up to here. */
  mark(side: "from" | "to") {
    const at = this.now;
    const range = this.range ?? { from: 0, to: this.length, tracks: null };
    const next = { ...range, [side]: at };
    if (next.to <= next.from) this.setRange(side === "from" ? { ...next, to: this.length } : { ...next, from: 0 });
    else this.setRange(next);
  }
  #ranged(): Set<Id> {
    return this.range?.tracks ?? new Set(edit.tracksOf(this.project!).filter((track) => !edit.isLocked(track)).map((track) => track.id));
  }

  /** The clips a change is for. If a stretch is marked, they are cut free first, so that only it changes. */
  #free(clips: edit.AnyClip[]): { project: Project; ids: Set<Id> } {
    const { range, project } = this;
    const ids = new Set(clips.map((clip) => clip.id));
    if (!range || !clips.some((clip) => edit.overlaps(clip, range.from, range.to) && !edit.within(clip, range.from, range.to))) return { project: project!, ids };
    const links: [edit.Links, edit.Links] = [new Map(), new Map()];
    const free = new Set<Id>();
    const next = edit.mapTracks(project!, (track) => {
      if (!track.clips.some((clip) => ids.has(clip.id))) return track;
      return edit.withClips(track, (all) => edit.splitAt(edit.splitAt(all, range.from, links[0], ids), range.to, links[1]));
    });
    for (const clip of edit.clipsOf(next)) {
      const was = clips.some((one) => edit.sourceOf(one) === edit.sourceOf(clip) && edit.overlaps(one, clip.start, edit.endOf(clip)) && edit.isPicture(one) === edit.isPicture(clip));
      if (was && edit.within(clip, range.from, range.to)) free.add(clip.id);
    }
    return { project: next, ids: free };
  }

  /** Changes the selected pictures. While a slider moves, `done` is false. */
  changePictures(change: (clip: PictureClip) => PictureClip, done = true) {
    if (!this.project || !this.pictures.length) return;
    const ids = new Set(this.pictures.map((clip) => clip.id));
    this.#apply(edit.mapClips(this.project, ids, (clip) => (edit.isPicture(clip) ? (change(clip) as typeof clip) : clip)), done);
  }

  /** Changes one picture, for handles in the preview. */
  changePicture(id: Id, change: (clip: PictureClip) => PictureClip, done = true) {
    if (this.project) this.#apply(edit.mapClips(this.project, new Set([id]), (clip) => (edit.isPicture(clip) ? (change(clip) as typeof clip) : clip)), done);
  }

  /** Changes the sounds that are being tuned, or the marked stretch of them. */
  changeSounds(change: (clip: SoundClip) => SoundClip, done = true) {
    if (!this.project || !this.tuned.length) return;
    const { project, ids } = this.#free(this.tuned);
    this.#apply(edit.mapClips(project, ids, (clip) => (edit.isPicture(clip) ? clip : (change(clip) as typeof clip))), done);
    this.#keepTuned(ids);
  }
  #keepTuned(ids: Set<Id>) {
    if ([...ids].every((id) => this.clips.has(id))) return;
    const [first] = ids;
    this.select(ids, { main: first });
    this.sound = ids.size === 1 && this.sounds.length > 1 ? first : null;
    // The stretch is a clip of its own now.
    this.range = null;
  }

  patch(change: Partial<Pick<Project, "name" | "canvas" | "volume" | "effects" | "markers" | "tempo">>, done = true) {
    if (!this.project) return;
    this.#apply({ ...this.project, ...change }, done);
    if (change.name !== undefined && app.project) app.project = { ...app.project, name: change.name };
  }

  setShape(shape: Shape) {
    if (!this.project) return;
    const { canvas } = this.project;
    const next = shaped(canvas, shape);
    // Next to a wide video in a tall shape, the video itself, blurred, looks better than black bars.
    const bars = canvas.width > canvas.height && next.width / next.height < canvas.width / canvas.height && !!this.ground?.clips.length;
    this.patch({ canvas: bars && canvas.background === "#000000" ? { ...next, background: "blur" } : next });
  }

  durationOf = (clip: edit.AnyClip): number => {
    const media = this.media.get(edit.sourceOf(clip) ?? "");
    return !media || media.kind === "image" ? Infinity : media.duration;
  };

  // Tracks ---------------------------------------------------------------------------------------------

  /** In a colour that no other track has, the ones for sounds from elsewhere first. */
  makeSoundTrack = (project = this.project): SoundTrack => {
    const used = new Set(project?.sounds.map((track) => track.color));
    const order = COLOURS.map((_, at) => (at + ELSEWHERE) % COLOURS.length);
    return edit.newSoundTrack(order.find((colour) => !used.has(colour)) ?? order[(project?.sounds.length ?? 0) % order.length]);
  };

  addTrack(side: edit.Side) {
    if (!this.project) return;
    if (side === "pictures") this.commit({ ...this.project, pictures: [...this.project.pictures, edit.newPictureTrack()] });
    else this.commit({ ...this.project, sounds: [...this.project.sounds, this.makeSoundTrack()] });
  }

  patchTrack(id: Id, patch: Partial<Omit<SoundTrack, "id" | "clips">> & { hidden?: boolean; locked?: boolean }, done = true) {
    if (this.project) this.#apply(edit.mapTracks(this.project, (track) => (track.id === id ? { ...track, ...patch } : track)), done);
  }

  removeTrack(id: Id) {
    const { project } = this;
    if (project) this.commit({ ...project, pictures: project.pictures.filter((track) => track.id !== id), sounds: project.sounds.filter((track) => track.id !== id) });
  }

  duplicateTrack(id: Id) {
    const { project } = this;
    if (!project) return;
    const links: edit.Links = new Map();
    const twin = <T extends edit.AnyTrack>(tracks: T[]) => tracks.flatMap((track) => (track.id === id ? [track, { ...track, id: edit.newId(), clips: (track.clips as edit.AnyClip[]).map((clip) => edit.copied(clip, 0, links)) } as T] : [track]));
    this.commit({ ...project, pictures: twin(project.pictures), sounds: twin(project.sounds) });
  }

  /** To another place among the tracks of its kind. */
  moveTrack(id: Id, to: number, done = true) {
    const { project } = this;
    if (!project) return;
    const moved = <T extends edit.AnyTrack>(tracks: T[]): T[] => {
      const at = tracks.findIndex((track) => track.id === id);
      return at < 0 || to < 0 || to >= tracks.length || to === at ? tracks : tracks.toSpliced(at, 1).toSpliced(to, 0, tracks[at]);
    };
    this.#apply({ ...project, pictures: moved(project.pictures), sounds: moved(project.sounds) }, done);
  }

  /** Whether changes to these clips pull the rest along: the ones on the main track, if the magnet is on. */
  isMagnetic(ids: Iterable<Id>): boolean {
    const all = new Set(ids);
    return this.magnet && !!this.ground?.clips.some((clip) => all.has(clip.id));
  }

  // Cutting --------------------------------------------------------------------------------------------

  /** Clips that are cut: the selected ones under the cursor, or all of them. */
  split(at = this.now) {
    if (!this.project) return;
    const { project, range } = this;
    const moments = range ? [range.from, range.to] : [at];
    const under = this.chosen.filter((clip) => moments.some((moment) => edit.canSplit(clip, moment)));
    const only = under.length ? new Set(under.map((clip) => clip.id)) : null;
    let next = project;
    const news = new Set<Id>();
    for (const moment of moments) {
      const links: edit.Links = new Map();
      next = edit.mapTracks(next, (track) => (edit.isLocked(track) ? track : edit.withClips(track, (clips) => {
        const cut = edit.splitAt(clips, moment, links, only && moment === moments[0] ? only : only ? new Set([...only, ...news]) : undefined);
        for (const clip of cut) if (!clips.includes(clip) && Math.abs(clip.start - moment) < 1e-4) news.add(clip.id);
        return cut;
      })));
    }
    if (next === project) return;
    this.commit(next);
    // What comes after the cut, ready to be moved or deleted.
    if (!range) {
      const lead = this.project!.pictures.flatMap((track) => track.clips).find((clip) => news.has(clip.id));
      this.select(news, { alone: true, main: lead?.id ?? null });
    }
  }

  /** `close` says whether to pull the rest together. By default the magnet decides. */
  delete(close?: boolean) {
    if (!this.project) return;
    const { range, clips, project } = this;
    if (range) {
      this.commit(edit.cutStretch(project, range.from, range.to, this.#ranged(), close ?? true));
      this.go(range.from, true);
      this.range = null;
    } else if (clips.size) {
      const start = Math.min(...this.chosen.map((clip) => clip.start));
      const closes = close ?? this.isMagnetic(clips);
      const gone = this.chosen.filter(edit.isPicture);
      this.commit(edit.remove(project, clips, closes));
      if (closes && gone.length && this.now > start && gone.some((clip) => edit.overlaps(clip, this.now, this.now + 0.001))) this.go(start, true);
      this.select([]);
    }
  }

  keepRange() {
    const { range } = this;
    if (!this.project || !range) return;
    this.commit(edit.keepStretch(this.project, range.from, range.to));
    this.range = null;
    this.go(0);
    this.view.fit(true);
  }

  /** Cuts away what is before or after the cursor, on the clip under it. */
  trimTo(side: "start" | "end") {
    if (!this.project) return;
    const at = this.now;
    const under = (clips: edit.AnyClip[]) => clips.filter((clip) => edit.canSplit(clip, at));
    let clips = under(this.chosen);
    if (!clips.length) clips = under(this.ground?.clips ?? []);
    if (!clips.length) clips = under(this.project.pictures.flatMap((track) => (track.locked ? [] : track.clips))).slice(0, 1);
    if (!clips.length) return;
    const ids = edit.withLinked(this.project, clips.map((clip) => clip.id));
    const lead = clips[0];
    const by = side === "start" ? at - lead.start : at - edit.endOf(lead);
    const work = this.isMagnetic(ids) ? edit.rippleTrim : edit.trimBy;
    const start = lead.start;
    this.commit(work(this.project, ids, side, by, this.durationOf).project);
    if (side === "start" && this.isMagnetic(ids)) this.go(start, true);
  }

  join() {
    if (!this.project) return;
    const ids = this.clips;
    const next = edit.mapTracks(this.project, (track) => edit.withClips(track, (clips) => edit.join(clips, ids)));
    if (next === this.project) return void toast(t("editor.cannotJoin"));
    this.commit(next);
  }

  freeze() {
    if (!this.project) return;
    const at = this.now;
    const under = (clips: PictureClip[]) => clips.find((clip) => at >= clip.start - 1e-4 && at <= edit.endOf(clip) + 1e-4 && edit.isMedia(clip));
    const clip = under(this.pictures) ?? under(this.ground?.clips ?? []);
    const done = clip && edit.freeze(this.project, clip.id, at, 2);
    if (!done) return void toast(t("editor.nothingToFreeze"));
    this.commit(done.project);
    this.select([done.id]);
  }

  setSpeed(speed: number, done = true) {
    if (!this.project || !this.chosen.length) return;
    // The other half of the recording has to keep up.
    this.#apply(edit.withSpeed(this.base, this.clips, () => speed), done);
  }
  reverse() {
    if (!this.project) return;
    const reverse = !(this.picture ?? this.sounds[0])?.reverse;
    this.commit(edit.mapClips(this.project, this.clips, (clip) => ({ ...clip, reverse })));
  }

  link() {
    if (!this.project || this.clips.size < 2) return;
    const link = edit.newId();
    this.commit(edit.mapClips(this.project, this.clips, (clip) => ({ ...clip, link })));
  }
  unlink() {
    if (!this.project) return;
    const sounds = new Set(this.sounds.map((clip) => clip.id));
    this.commit(edit.mapClips(this.project, edit.withLinked(this.project, this.clips), (clip) => ({ ...clip, link: null })));
    if (sounds.size && this.picture) this.select(sounds, { alone: true });
  }
  isLinked = $derived(this.chosen.some((clip) => clip.link && this.chosen.some((other) => other !== clip && other.link === clip.link)));

  /** Puts the sounds of a recording back under its picture. */
  restoreSound() {
    const { picture } = this;
    const media = picture && mediaOf(picture, this.media);
    if (!this.project || !picture || !media?.sounds.length) return;
    const link = picture.link ?? edit.newId();
    let project = edit.mapClips(this.project, new Set([picture.id]), (clip) => ({ ...clip, link }));
    media.sounds.forEach((name, stream) => {
      const sound = { ...edit.newSound(`${media.id}.${stream}`, picture.name, picture.start, picture.length, link), from: picture.from, speed: picture.speed, reverse: picture.reverse };
      project = this.#withSound(project, sound, name, null);
    });
    this.commit(project);
    this.select([picture.id]);
  }

  // Copying --------------------------------------------------------------------------------------------

  /** Moves the clips by some time, also with the arrow keys. */
  nudge(by: number) {
    if (!this.project || !this.clips.size) return;
    const first = Math.min(...this.chosen.map((clip) => clip.start));
    const real = Math.max(-first, by);
    const moved = edit.mapClips(this.project, this.clips, (clip) => ({ ...clip, start: edit.whole(clip.start + real) }));
    this.commit(edit.settle(moved, this.clips, this.makeSoundTrack));
  }

  copy(): boolean {
    if (!this.project || (!this.clips.size && !this.range)) return false;
    let { project } = this;
    let ids = this.clips;
    let start = Math.min(...this.chosen.map((clip) => clip.start));
    let length = Math.max(...this.chosen.map(edit.endOf)) - start;
    if (this.range) {
      const { from, to } = this.range;
      const tracks = this.#ranged();
      project = edit.mapTracks(project, (track) => (tracks.has(track.id) ? edit.withClips(track, (clips) => edit.divide(clips, from, to).inside) : { ...track, clips: [] }));
      ids = new Set(edit.clipsOf(project).map((clip) => clip.id));
      [start, length] = [from, to - from];
    }
    const pieces = <C extends edit.AnyClip>(tracks: { id: Id; clips: C[] }[]) =>
      tracks.map((track) => ({ track: track.id, clips: track.clips.filter((clip) => ids.has(clip.id)).map((clip) => ({ ...clip, start: clip.start - start })) })).filter((piece) => piece.clips.length);
    this.#held = { pictures: pieces(project.pictures), sounds: pieces(project.sounds), length, project: project.id };
    return ids.size > 0;
  }
  get holds() {
    return !!this.#held;
  }

  paste(at = this.now) {
    if (!this.#held || !this.project) return false;
    this.#insert(this.#held, at);
    return true;
  }

  duplicate() {
    if (!this.project || !this.chosen.length) return;
    const held = this.#held;
    const end = Math.max(...this.chosen.map(edit.endOf));
    this.range = null;
    this.copy();
    this.#insert(this.#held!, end);
    this.#held = held;
  }

  /** Puts pieces back on the tracks they came from. On the main track the rest makes room for them. */
  #insert(held: Held, at: number) {
    let project = this.project!;
    const links: edit.Links = new Map();
    const ids = new Set<Id>();
    const start = edit.whole(at);
    const copies = <C extends edit.AnyClip>(clips: C[]) => clips.map((clip) => edit.copied(clip, start, links));
    const ground = held.pictures.find((piece) => piece.track === this.ground?.id);
    if (ground && this.magnet && this.ground && !edit.isFree(this.ground.clips, start, start + held.length)) project = edit.openGap(project, start, held.length, new Set([this.ground.id, ...held.sounds.map((piece) => piece.track)]));
    for (const { track, clips } of held.pictures) {
      const news = copies(clips);
      news.forEach((clip) => ids.add(clip.id));
      const home = Math.max(0, project.pictures.findIndex((one) => one.id === track));
      project = { ...project, pictures: project.pictures.length ? project.pictures.with(home, { ...project.pictures[home], clips: [...project.pictures[home].clips, ...news] }) : [edit.newPictureTrack(news)] };
    }
    for (const { track, clips } of held.sounds) {
      const news = copies(clips);
      news.forEach((clip) => ids.add(clip.id));
      const home = project.sounds.findIndex((one) => one.id === track);
      project = { ...project, sounds: home >= 0 ? project.sounds.with(home, { ...project.sounds[home], clips: [...project.sounds[home].clips, ...news] }) : [...project.sounds, { ...this.makeSoundTrack(), clips: news }] };
    }
    this.commit(edit.settle(project, ids, this.makeSoundTrack));
    this.select(ids, { alone: true });
    this.go(start + held.length, true);
  }

  // Adding ---------------------------------------------------------------------------------------------

  /** Brings a recording in. Until it is there, its place is shown. */
  async add(from: From, spot: Partial<Spot> & { only?: "sound" } = {}, about: { title: string; duration: number | null } = { title: "", duration: null }): Promise<void> {
    if (!this.project) return;
    const { id } = this.project;
    const side = spot.only === "sound" || (from.type === "hit" && !from.video) ? "sounds" : "pictures";
    const at = spot.at ?? (side === "sounds" ? this.now : this.#endOfGround());
    const coming: Coming = { id: performance.now() + Math.random(), title: about.title, duration: about.duration ?? 5, at, track: spot.track ?? null, side };
    const isSlow = from.type !== "clip";
    if (isSlow) {
      this.coming = [...this.coming, coming];
      if (about.duration) this.view.show(at, at + Math.min(about.duration, this.view.seen * 0.5));
    }
    const media = await attempt(call("project_add", { from }));
    this.coming = this.coming.filter((one) => one !== coming);
    if (media && this.project?.id === id) this.place(media, { ...spot, at: spot.at === undefined ? undefined : at });
  }

  #endOfGround = () => Math.max(0, ...(this.ground?.clips.map(edit.endOf) ?? []));

  /** Puts a recording on the timeline: its picture, and every sound of it on a track of its own. */
  place(media: Media, { at, track = undefined, only }: { at?: number; track?: Id | null; only?: "sound" } = {}) {
    if (!this.project) return;
    let { project } = this;
    const known = project.media.some((one) => one.id === media.id);
    if (!known) project = { ...project, media: [...project.media, media] };
    const wasEmpty = this.empty;
    const isStill = media.kind === "image";
    const length = isStill ? edit.STILL_LENGTH : (this.#lengths.get(`${media.id}.0`) ?? media.duration);
    const link = media.kind === "video" && media.sounds.length && !only ? edit.newId() : null;
    const seen = media.kind !== "audio" && !only;
    let start = edit.whole(Math.max(0, wasEmpty && at === undefined ? 0 : (at ?? (seen ? this.#endOfGround() : this.now))));
    const ids: Id[] = [];
    if (seen) {
      const clip = edit.newPicture({ type: "media", media: media.id }, media.name, start, length, link);
      if (wasEmpty && media.width && media.height) project = { ...project, canvas: { ...project.canvas, width: even(media.width), height: even(media.height), fps: media.fps >= 20 ? Math.min(120, Math.round(media.fps * 100) / 100) : project.canvas.fps } };
      [project, start] = this.#withPicture(project, clip, track);
      ids.push(clip.id);
    }
    if (media.kind !== "image") {
      media.sounds.forEach((name, stream) => {
        if (only && stream) return;
        const sound = edit.newSound(`${media.id}.${stream}`, media.name, start, length, link);
        project = this.#withSound(project, sound, seen ? name : "", seen ? undefined : track);
        ids.push(sound.id);
      });
    }
    if (!project.name && media.name) {
      project = { ...project, name: media.name };
      if (app.project) app.project = { ...app.project, name: media.name };
    }
    this.commit(project);
    this.select(ids.slice(0, 1));
    if (wasEmpty) this.view.fit();
    else this.view.show(start, start + length);
  }

  /** Answers with the project and where the clip starts now. */
  #withPicture(project: Project, clip: PictureClip, track: Id | null | undefined): [Project, number] {
    if (!project.pictures.length || track === null) return [{ ...project, pictures: [...project.pictures, edit.newPictureTrack([clip])] }, clip.start];
    const at = track ? project.pictures.findIndex((one) => one.id === track) : 0;
    const home = project.pictures[Math.max(0, at)];
    const put = (project: Project, clip: PictureClip) => ({ ...project, pictures: project.pictures.map((one) => (one.id === home.id ? { ...one, clips: [...one.clips, clip] } : one)) });
    if (edit.isFree(home.clips, clip.start, edit.endOf(clip)) && !home.locked) return [put(project, clip), clip.start];
    // On the main track it goes in between, at the closest cut.
    if (home === project.pictures[0] && this.magnet && !home.locked) {
      const cuts = [home.clips[0].start, ...home.clips.map(edit.endOf)];
      const start = cuts.reduce((best, cut) => (Math.abs(cut - clip.start) < Math.abs(best - clip.start) ? cut : best));
      return [put(edit.openGap(project, start, clip.length, new Set([home.id])), { ...clip, start }), start];
    }
    return [edit.settle(put(project, clip), new Set([clip.id]), this.makeSoundTrack), clip.start];
  }

  /** On the track that has sounds of this name already, on the wanted one, or on one with room. */
  #withSound(project: Project, clip: SoundClip, name: string, track: Id | null | undefined, recorded = name !== ""): Project {
    const isFree = (one: SoundTrack) => edit.isFree(one.clips, clip.start, edit.endOf(clip));
    const at = track
      ? project.sounds.findIndex((one) => one.id === track)
      : track === null && !name
        ? -1
        : project.sounds.findIndex((one) => isFree(one) && one.name === name && (name !== "" || !one.clips.some((other) => other.link)));
    // Where something else is heard it gets a track of its own, right below. A long fade from one to the other
    // is nothing that anybody asked for.
    if (at < 0 || (track && !isFree(project.sounds[at]))) {
      const made = this.makeSoundTrack(project);
      return { ...project, sounds: project.sounds.toSpliced(at < 0 ? project.sounds.length : at + 1, 0, { ...made, color: recorded ? colourFor(name) : made.color, name, clips: [clip] }) };
    }
    const next = { ...project, sounds: project.sounds.with(at, { ...project.sounds[at], clips: [...project.sounds[at].clips, clip] }) };
    return edit.settle(next, new Set([clip.id]), this.makeSoundTrack);
  }

  async addFiles(paths: string[], spot: Partial<Spot> = {}) {
    let { at } = spot;
    for (const path of paths) {
      const before = this.project;
      await this.add({ type: "file", path }, { ...spot, at }, { title: path.split(/[\\/]/).at(-1) ?? "", duration: null });
      // One after the other, in the order they came in.
      const last = this.project !== before && this.chosen[0];
      if (at !== undefined && last) at = edit.endOf(last);
    }
  }
  addHit = (hit: Hit, video: boolean, spot: Partial<Spot> = {}) => this.add({ type: "hit", hit, video }, spot, { title: hit.title, duration: hit.duration });
  addClip = (id: Id, spot: Partial<Spot> & { only?: "sound" } = {}) => {
    const clip = app.clipById.get(id);
    return this.add({ type: "clip", id }, spot, { title: clip?.title ?? "", duration: clip?.duration ?? null });
  };

  /** Something that is drawn and has no recording: a text, a colour, or a layer of effects. */
  addDrawn(content: Content, change: Partial<PictureClip> = {}, spot: Partial<Spot> = {}): Id | null {
    if (!this.project) return null;
    const start = edit.whole(spot.at ?? this.now);
    const clip = { ...edit.newPicture(content, "", start, content.type === "adjust" ? Math.max(1, Math.min(5, (this.length || 5) - start) || 5) : content.type === "text" ? 3 : edit.STILL_LENGTH), ...change };
    const { pictures } = this.project;
    let at = spot.track ? pictures.findIndex((track) => track.id === spot.track) : -1;
    // Above what is there, never on the main track, where it would push things away.
    if (at < 0 && spot.track !== null) at = pictures.findIndex((track, index) => index > 0 && !track.locked && edit.isFree(track.clips, start, edit.endOf(clip)) && !pictures.slice(index + 1).some((above) => !edit.isFree(above.clips, start, edit.endOf(clip))));
    const next = at >= 0
      ? edit.settle({ ...this.project, pictures: pictures.with(at, { ...pictures[at], clips: [...pictures[at].clips, clip] }) }, new Set([clip.id]), this.makeSoundTrack)
      : { ...this.project, pictures: [...(pictures.length ? pictures : [edit.newPictureTrack()]), edit.newPictureTrack([clip])] };
    this.commit(next);
    this.select([clip.id]);
    this.view.show(clip.start, edit.endOf(clip));
    return clip.id;
  }

  // Transitions ----------------------------------------------------------------------------------------

  setTransition(id: Id, side: "enter" | "leave", transition: Transition | null, done = true) {
    this.changePicture(id, (clip) => ({ ...clip, [side]: transition }), done);
  }

  /** At the cut next to the cursor, or at both ends of the selected clip. */
  addTransition(transition: Transition) {
    const { picture, project } = this;
    if (!project) return;
    if (picture) return this.setTransition(picture.id, "enter", fitTransition(transition, picture));
    const cuts = (this.ground?.clips ?? []).slice(1);
    const nearest = cuts.reduce<PictureClip | null>((best, clip) => (!best || Math.abs(clip.start - this.now) < Math.abs(best.start - this.now) ? clip : best), null);
    if (!nearest) return void toast(t("editor.noCut"));
    this.setTransition(nearest.id, "enter", fitTransition(transition, nearest));
    this.go(Math.max(0, nearest.start - 0.4));
  }

  /** The same between all clips of the main track. */
  transitionEverywhere(transition: Transition) {
    const { ground } = this;
    if (!this.project || !ground) return;
    const ids = new Set(ground.clips.filter((clip, at) => at > 0 && Math.abs(edit.endOf(ground.clips[at - 1]) - clip.start) < 0.01).map((clip) => clip.id));
    this.commit(edit.mapClips(this.project, ids, (clip) => (edit.isPicture(clip) ? { ...clip, enter: fitTransition(transition, clip) } : clip)));
  }

  // Markers --------------------------------------------------------------------------------------------

  toggleMarker(at = this.now) {
    if (!this.project) return;
    const near = this.project.markers.find((marker) => Math.abs(marker.at - at) < 5 / this.view.scale);
    const markers = near ? this.project.markers.filter((marker) => marker !== near) : [...this.project.markers, { at, label: "" }].sort((a, b) => a.at - b.at);
    this.patch({ markers });
  }
  /** Every place that somebody may want to go to. */
  #places(): number[] {
    const { project } = this;
    if (!project) return [];
    return [0, this.length, ...project.markers.map((marker) => marker.at), ...project.pictures.flatMap((track) => (track.hidden ? [] : track.clips.flatMap((clip) => [clip.start, edit.endOf(clip)])))].sort((a, b) => a - b);
  }
  jump(way: 1 | -1) {
    const near = 0.5 / this.fps;
    const next = way > 0 ? this.#places().find((at) => at > this.now + near) : this.#places().findLast((at) => at < this.now - near);
    if (next !== undefined) this.go(next, true);
  }

  // Sound tools ----------------------------------------------------------------------------------------

  /** Runs a tool on the recordings behind the chosen sounds. */
  async run(type: SoundTool, strength: number, label: Key) {
    if (!this.project || this.busy || !this.tuned.length) return;
    const free = this.#free(this.tuned);
    const clips = edit.clipsOf(free.project).filter((clip): clip is SoundClip => free.ids.has(clip.id) && !edit.isPicture(clip));
    // Pieces of one recording are worked on together, so that they still fit each other.
    const stretches = new Map<string, [number, number]>();
    for (const clip of clips) {
      const [from, to] = edit.stretchOf(clip);
      const known = stretches.get(clip.media) ?? [from, to];
      stretches.set(clip.media, [Math.min(from, known[0]), Math.max(to, known[1])]);
    }
    const { id } = this.project;
    this.busy = label;
    await this.flush();
    const made = new Map<string, { media: Media; from: number }>();
    let failure: AppError | null = null;
    for (const [media, [from, to]] of stretches) {
      try {
        made.set(media, { media: await call("sound_tool", { media, from, to, tool: { type, strength } }), from });
      } catch (error) {
        failure = error as AppError;
      }
    }
    this.busy = null;
    // Karaoke lives from the difference between left and right.
    if (failure) toast(failure.kind === "unsupported" && (type === "karaoke" || type === "singer") ? t("editor.mono") : describe(failure), { tone: "bad" });
    if (!made.size || this.project?.id !== id) return;
    const project = { ...free.project, media: [...this.project.media, ...[...made.values()].map((item) => item.media)] };
    this.commit(edit.mapClips(project, free.ids, (clip) => {
      const next = edit.isPicture(clip) ? undefined : made.get(clip.media);
      return next ? { ...clip, media: `${next.media.id}.0`, from: Math.max(0, clip.from - next.from) } : clip;
    }));
    this.#keepTuned(free.ids);
  }

  /** Cuts the pauses out of the chosen sounds, with the picture that belongs to them. */
  async cutSilences() {
    if (!this.project || this.busy || !this.tuned.length) return;
    this.busy = "editor.cuttingSilences";
    await this.flush();
    const before = this.project;
    const cuts: [number, number, Set<Id>][] = [];
    for (const clip of this.tuned) {
      const [from, to] = edit.stretchOf(clip);
      const quiet = (await attempt(call("sound_silences", { media: clip.media, from, to, below: 40, shortest: 0.45 }))) ?? [];
      const group = edit.withLinked(before, [clip.id]);
      const tracks = new Set(edit.tracksOf(before).filter((track) => track.clips.some((one) => group.has(one.id))).map((track) => track.id));
      for (const pause of quiet) {
        const [a, b] = pause.map((at) => edit.whole(clip.start + (clip.reverse ? to - at : at - from) / clip.speed)).sort((x, y) => x - y);
        // A breath stays, or the words would run into each other.
        if (b - a > 0.2) cuts.push([a + 0.08, b - 0.08, tracks]);
      }
    }
    this.busy = null;
    if (this.project !== before) return;
    if (!cuts.length) return void toast(t("editor.noSilences"));
    // From the end, so that the times of the others stay right. Two sounds can have the same pause.
    const sorted = cuts.sort((a, b) => b[0] - a[0]).filter(([, to], at, all) => at === 0 || to <= all[at - 1][0]);
    this.commit(sorted.reduce((project, [from, to, tracks]) => edit.cutStretch(project, from, to, tracks, true), before));
    toast(tn("editor.silencesCut", sorted.length), { action: { label: t("action.undo"), run: () => this.undo() } });
  }

  /** Brings the chosen sounds to about the same loudness. */
  async evenOut() {
    if (!this.project || this.busy) return;
    const TARGET = 0.3;
    this.busy = "editor.evening";
    const gains = new Map<Id, number>();
    for (const clip of this.tuned) {
      const [from, to] = edit.stretchOf(clip);
      const { level, peak } = await waves.loudness(clip.media, from, to).catch(() => ({ level: 0, peak: 0 }));
      if (peak > 1e-3) gains.set(clip.id, Math.min(5, 0.98 / peak, TARGET / level));
    }
    this.busy = null;
    if (gains.size) this.changeSounds((clip) => ({ ...clip, gain: gains.get(clip.id) ?? clip.gain }));
  }

  // Tempo ----------------------------------------------------------------------------------------------

  get tempo(): Tempo | null {
    return this.project?.tempo ?? null;
  }

  setTempo(tempo: Tempo | null) {
    if (!this.project) return;
    if (tempo && !this.tempo) this.grid = true;
    this.patch({ tempo });
  }

  async #beatsOf(clips: SoundClip[]): Promise<Map<string, Beats>> {
    const found = new Map<string, Beats>();
    this.busy = "editor.findingBeat";
    await this.flush();
    for (const media of new Set(clips.map((clip) => clip.media))) {
      const beats = await pulse.find(media);
      if (beats) found.set(media, beats);
    }
    this.busy = null;
    if (!found.size) toast(t("editor.noBeat"));
    return found;
  }

  #tempoOf(clip: SoundClip, beats: Beats): Tempo {
    const bpm = Math.round(beats.bpm * clip.speed * 100) / 100;
    return { bpm, start: firstBar(bpm, clip.start + (firstBeatIn(clip, beats) ?? 0)) };
  }

  /** Shows the beats on the chosen sounds, so that cuts can snap to them. */
  async showBeats() {
    if (this.busy) return;
    const names = this.tuned.map((clip) => clip.media);
    if (names.length && names.every((name) => this.beaten.has(name))) {
      this.beaten = new Set([...this.beaten].filter((name) => !names.includes(name)));
      return;
    }
    const found = await this.#beatsOf(this.tuned);
    this.beaten = new Set([...this.beaten, ...found.keys()]);
  }

  /** The sounds that the tempo can come from. */
  timed = $derived(this.tuned.length || !this.project ? this.tuned : edit.clipsOf(this.project).filter((clip): clip is SoundClip => !edit.isPicture(clip)));

  /** The grid goes as fast as the chosen sound, or as the first one with a beat. */
  async takeTempo() {
    const chosen = this.timed;
    if (!chosen.length || this.busy) return;
    const beats = await this.#beatsOf(chosen);
    const clip = chosen.find((clip) => beats.has(clip.media));
    if (clip) this.setTempo(this.#tempoOf(clip, beats.get(clip.media)!));
  }

  /** The chosen sounds go as fast as the grid, with their bars on its bars. */
  async matchTempo() {
    if (!this.project || this.busy) return;
    const { project } = this;
    const beats = await this.#beatsOf(this.tuned);
    // Somebody went on working meanwhile.
    if (!beats.size || this.project !== project) return;
    const fits = this.tuned.filter((clip) => beats.has(clip.media));
    const tempo = this.tempo ?? this.#tempoOf(fits[0], beats.get(fits[0].media)!);
    const ids = new Set(fits.map((clip) => clip.id));
    let next = edit.withSpeed(project, ids, (clip) => (edit.isPicture(clip) ? clip.speed : clip.speed * fitting(beats.get(clip.media)!.bpm * clip.speed, tempo.bpm)));
    next = edit.mapTracks(next, (track, side) => {
      if (side !== "sounds") return track;
      const lead = (track.clips as SoundClip[]).filter((clip) => ids.has(clip.id)).sort((a, b) => a.start - b.start)[0];
      const beat = lead && firstBeatIn(lead, beats.get(lead.media)!);
      if (!lead || beat === null) return track;
      const by = nearestLine(tempo, lead.start + beat, BAR) - lead.start - beat;
      return edit.withClips(track, (clips) => edit.shift(clips, lead.start + by < 0 ? by + beatOf(tempo) * BAR : by, lead.start));
    });
    if (!this.tempo) this.grid = true;
    this.commit({ ...edit.settle(next, ids, this.makeSoundTrack), tempo });
  }

  // Making a file --------------------------------------------------------------------------------------

  /** The marked stretch, or everything. */
  #part(ranged: boolean): { from: number | null; to: number | null } {
    return ranged && this.range ? { from: this.range.from, to: this.range.to } : { from: null, to: null };
  }

  async plan(targetMb: number, ranged: boolean): Promise<FitPlan | null> {
    if (!this.project) return null;
    await this.flush();
    return call("project_plan_fit", { ...this.#part(ranged), targetMb }).catch(() => null);
  }

  /** Lets the app get ready for an export that is about to be asked for. */
  async prepare() {
    if (!this.project) return;
    await this.flush();
    // If something is wrong, the export itself says what.
    call("project_prepare").catch(() => {});
  }

  async export(output: Output, ranged: boolean): Promise<Id | undefined> {
    if (!this.project || this.busy) return;
    this.busy = "editor.preparing";
    await this.flush();
    const id = await attempt(sendTitles(this.project, output.height).then(() => call("project_export", { ...this.#part(ranged), output })));
    this.busy = null;
    return id;
  }

  // Playing --------------------------------------------------------------------------------------------

  /** What the sound said last, whether it has begun, and whether it is heard yet. */
  #report = { at: 0, time: 0, begun: false, moves: false };
  #pausing: Promise<unknown> = Promise.resolve();
  #stopClock: (() => void) | null = null;
  /** Which start of playing the reports belong to. */
  #turn = 0;
  /** Seconds a second while somebody winds without sound, backwards below 0. */
  winding = $state(0);

  async play(at?: number) {
    if (this.empty || !this.project) return;
    const { range } = this;
    let from = at ?? this.now;
    if (range && (from < range.from || from >= range.to - 0.02)) from = range.from;
    if (!range && from >= this.length - 0.02) from = 0;
    const region = range ?? (this.looping ? { from: 0, to: this.length } : null);
    this.winding = 0;
    this.#report = { at: from, time: performance.now(), begun: false, moves: false };
    this.cursor = this.now = from;
    this.playing = true;
    this.view.attend();
    this.#run();
    const turn = ++this.#turn;
    // The other side works on several things at once, so the last pause has to be over.
    await Promise.all([this.flush(), this.#pausing]);
    if (turn !== this.#turn) return;
    const done = await attempt(call("project_play", { at: from, from: region?.from ?? null, to: region?.to ?? null, looped: this.looping && !!region }).then(() => true));
    if (!done && turn === this.#turn) this.playing = false;
  }

  pause() {
    this.#turn++;
    this.winding = 0;
    this.#stopClock?.();
    this.#stopClock = null;
    if (!this.playing) return;
    this.playing = false;
    this.cursor = this.now = this.onFrame(this.now);
    this.#pausing = call("project_pause").catch(() => {});
  }

  playPause() {
    if (this.playing || this.winding) this.pause();
    else this.play();
  }

  /** Moves on in every frame. Between two reports of the sound it goes on by the clock of the computer. */
  #run() {
    this.#stopClock?.();
    this.#stopClock = animate((passed) => {
      if (this.winding) {
        const next = this.now + (this.winding * passed) / 1000;
        this.cursor = this.now = Math.min(this.length, Math.max(0, next));
        this.view.follow(this.now, passed);
        if (next <= 0 || next >= this.length) this.winding = 0;
        return this.winding !== 0;
      }
      if (!this.playing) return false;
      const report = this.#report;
      if (!report.moves) return true;
      const real = report.at + (performance.now() - report.time) / 1000;
      const next = this.now + passed / 1000;
      this.now = Math.min(this.length, Math.abs(real - next) > 0.12 ? real : next + (real - next) * 0.08);
      this.view.follow(this.now, passed);
      return true;
    });
  }

  #follow({ playing, at }: Events["playhead"]) {
    if (!this.playing) return;
    if (playing) {
      // The first report only says that it is about to begin.
      if (this.#report.moves || Math.abs(at - this.#report.at) > 0.001) this.#report = { at, time: performance.now(), begun: true, moves: true };
      else this.#report.begun = true;
      return;
    }
    // Still about what was playing before.
    if (!this.#report.begun) return;
    this.playing = false;
    this.#stopClock?.();
    this.#stopClock = null;
    this.cursor = this.now = this.range ? this.range.from : Math.min(at, this.length);
  }

  /** J and L: faster with every press. */
  wind(way: 1 | -1) {
    if (this.empty) return;
    if (way > 0 && !this.playing && this.winding <= 0) {
      this.pause();
      return void this.play();
    }
    const speed = this.winding * way > 0 ? Math.min(8, Math.abs(this.winding) * 2) : way > 0 ? 2 : 1;
    this.pause();
    this.winding = speed * way;
    this.#run();
  }

  onFrame = (at: number) => Math.round(at * this.fps) / this.fps;

  /** Moves the cursor, and what plays with it. `exact` for places that need not be on a frame, such as cuts. */
  go(at: number, exact = false) {
    const to = Math.max(0, exact ? at : this.onFrame(at));
    if (this.winding) this.pause();
    if (this.playing) return void this.play(to);
    this.cursor = this.now = to;
  }
  step(frames: number) {
    if (this.playing || this.winding) this.pause();
    this.go(this.now + frames / this.fps);
  }
}

/** Never longer than half of the clip, so that something of it is seen. */
export const fitTransition = (transition: Transition, clip: PictureClip): Transition => ({ ...transition, length: edit.whole(Math.min(transition.length, clip.length * 0.5)) });

export const newEffect = (kind: string, params: Record<string, number> = {}): EffectConfig => ({ kind, enabled: true, params });

export const editor = new Editor();
