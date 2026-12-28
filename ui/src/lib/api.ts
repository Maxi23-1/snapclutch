// What the window and the Rust side say to each other. Mirrors `crates/core`, `crates/montage` and the
// commands in `app/src/commands` by hand. Change both sides together.

export type Id = string;
/** Milliseconds since 1970. */
export type Moment = number;

// crates/core -----------------------------------------------------------------------------------------

export type Codec = "h264" | "hevc" | "av1";
export type EncoderKind = "nvenc" | "amf" | "quickSync" | "videoToolbox" | "vaapi" | "vulkan" | "software";
export type AudioRole = "game" | "mic" | "system" | "app";
export type Target = { type: "primaryMonitor" } | { type: "monitor"; id: string } | { type: "window"; window: number; process: number } | { type: "region"; monitor: string; x: number; y: number; width: number; height: number };

export interface AudioTrackConfig {
  role: AudioRole;
  enabled: boolean;
  volume: number;
  device: string | null;
  program: string | null;
  mono: boolean;
}

export interface CaptureStats {
  encoder: EncoderKind | null;
  codec: Codec;
  width: number;
  height: number;
  fps: number;
  frames: number;
  dropped: number;
  bitrate: number;
  buffered: number;
  memoryBytes: number;
  diskBytes: number;
  recording: number | null;
  /** The recording waits. `recording` does not count this time. */
  paused: boolean;
}

export type ClipKind = "replay" | "recording" | "export" | "imported" | "screenshot";
export interface TrackInfo { index: number; role: AudioRole | null; name: string }
/** `color` picks one of the colours for bookmarks. The first one is used without it. */
export interface Marker { at: number; label: string; color?: number }

export interface LibraryClip {
  id: Id;
  path: string;
  title: string;
  kind: ClipKind;
  game: Id | null;
  created: Moment;
  duration: number;
  width: number;
  height: number;
  fps: number;
  codec: Codec;
  bytes: number;
  tracks: TrackInfo[];
  favorite: boolean;
  albums: Id[];
  trashed: Moment | null;
  markers: Marker[];
  project: Id | null;
}

export interface Hardware {
  cpu: string;
  cores: number;
  threads: number;
  memory: number;
  gpus: { name: string; vendor: string; memory: number; integrated: boolean; driver: string }[];
  monitors: { id: string; name: string; width: number; height: number; refresh: number; primary: boolean; hdr: boolean }[];
  encoders: { kind: EncoderKind; codec: Codec; gpu: string; tested: boolean; speed: number | null }[];
  freeDisk: number;
  onBattery: boolean;
}

export type Quality = "light" | "balanced" | "high" | "ultra" | "custom";
export interface RecordSettings {
  automatic: boolean;
  quality: Quality;
  codec: Codec;
  encoder: EncoderKind | null;
  height: number;
  fps: number;
  bitrate: number;
  cursor: boolean;
  replaySeconds: number;
  audio: AudioTrackConfig[];
}

export interface GameProfile {
  id: Id;
  name: string;
  programs: string[];
  custom: boolean;
  ignored: boolean;
  record: RecordSettings | null;
  events: string[];
}

export type Action = "clip" | "toggleRecording" | "pauseRecording" | "bookmark" | "screenshot" | "snip" | "snipVideo" | "toggleReplay" | "toggleMic" | "openWindow";
export type Gesture = "tap" | "doubleTap" | "hold";
/** `keys` are joined with `+` and can be several normal keys at once, such as `Ctrl+KeyA+KeyS` or `KeyQ+KeyE`. At most 4 besides the modifiers. */
export interface Hotkey { action: Action; keys: string; gesture: Gesture; seconds: number | null }

export type Effort = "fast" | "balanced" | "best";
export interface ExportSettings {
  targetMb: number;
  margin: number;
  codec: Codec;
  floor: number;
  effort: Effort;
  presets: { name: string; mb: number }[];
  copyWhenDone: boolean;
}

export interface ScreenshotSettings {
  /** Put every screenshot and snip on the clipboard as a picture. */
  copy: boolean;
  /** Keep them in the library too. */
  save: boolean;
  /** What happens after one: nothing more, a small preview in the corner that opens the image editor, or the editor itself. */
  after: "nothing" | "preview" | "editor";
  format: "png" | "jpg" | "webp";
  /** Whether the snipping tool shows a magnifier with the colour under the pointer. */
  magnifier: boolean;
  /** Seconds between choosing a part of the screen and recording it. 0 starts at once. */
  countdown: number;
}

export interface Settings {
  version: number;
  language: string | null;
  theme: "dark" | "light" | "system";
  accent: string;
  scale: number;
  animations: boolean;
  roundness: number;
  compact: boolean;
  startWithSystem: boolean;
  startHidden: boolean;
  closeToTray: boolean;
  /** Hide a closed window instead of ending it, so that it opens at once. */
  keepWindowReady: boolean;
  checkUpdates: boolean;
  mode: "games" | "always" | "manual";
  record: RecordSettings;
  preferScreen: boolean;
  memoryLimit: number;
  spillToDisk: boolean;
  clipsFolder: string | null;
  fileName: string;
  folderPerGame: boolean;
  storageLimit: number;
  hotkeys: Hotkey[];
  sound: boolean;
  soundVolume: number;
  notice: boolean;
  screenshots: ScreenshotSettings;
  voice: { enabled: boolean; phrases: { text: string; seconds: number | null }[]; confidence: number };
  export: ExportSettings;
  seen: string[];
  welcomed: boolean;
}

// crates/montage and crates/studio --------------------------------------------------------------------

export type Ease = "hold" | "linear" | "in" | "out" | "inOut" | "back" | "bounce" | "elastic";
export interface Key { at: number; value: number; ease: Ease }
export interface Animated { value: number; keys: Key[] }
export type Blend = "normal" | "add" | "multiply" | "screen" | "overlay" | "softLight" | "lighten" | "darken" | "difference";
export interface Transition { kind: string; length: number; ease: Ease; params: Record<string, number> }
export interface PictureEffect { kind: string; enabled: boolean; params: Record<string, Animated> }

export interface TextContent {
  type: "text";
  text: string;
  font: string;
  weight: number;
  italic: boolean;
  size: number;
  color: string;
  align: "start" | "center" | "end";
  outline: number;
  outlineColor: string;
  shadow: number;
  boxColor: string | null;
  letterSpacing: number;
  lineHeight: number;
  animation: string | null;
}
export type Content = { type: "media"; media: Id } | TextContent | { type: "solid"; color: string } | { type: "adjust" };

export interface PictureClip {
  id: Id;
  link: Id | null;
  name: string;
  content: Content;
  start: number;
  length: number;
  from: number;
  speed: number;
  reverse: boolean;
  freeze: boolean;
  /** left, top, right, bottom */
  crop: [number, number, number, number];
  fit: "contain" | "cover" | "stretch";
  x: Animated;
  y: Animated;
  scale: Animated;
  rotation: Animated;
  opacity: Animated;
  flipX: boolean;
  flipY: boolean;
  corners: number;
  blend: Blend;
  effects: PictureEffect[];
  enter: Transition | null;
  leave: Transition | null;
}
export interface PictureTrack { id: Id; name: string; hidden: boolean; locked: boolean; clips: PictureClip[] }

export interface EffectConfig { kind: string; enabled: boolean; params: Record<string, number> }
export interface SoundClip {
  id: Id;
  link: Id | null;
  name: string;
  /** `<media id>.<audio stream>` */
  media: string;
  start: number;
  length: number;
  from: number;
  speed: number;
  pitch: number;
  reverse: boolean;
  gain: number;
  fadeIn: number;
  fadeOut: number;
  points: [number, number][];
  effects: EffectConfig[];
}
export interface SoundTrack {
  id: Id;
  name: string;
  color: number;
  volume: number;
  pan: number;
  muted: boolean;
  solo: boolean;
  effects: EffectConfig[];
  clips: SoundClip[];
}
export interface Media {
  id: Id;
  name: string;
  path: string;
  /** The library clip that it is the file of. */
  clip?: Id | null;
  kind: "video" | "image" | "audio";
  duration: number;
  width: number;
  height: number;
  fps: number;
  sounds: string[];
}
export interface Project {
  version: number;
  id: Id;
  name: string;
  clip: Id | null;
  /** `background` is `#rrggbb` or `blur`, and `blur` how strong that one is, 0 to 1. */
  canvas: { width: number; height: number; fps: number; background: string; blur: number };
  pictures: PictureTrack[];
  sounds: SoundTrack[];
  media: Media[];
  volume: number;
  effects: EffectConfig[];
  markers: Marker[];
  /** What beats and bars are drawn by. The first bar begins at `start`, in seconds. */
  tempo: { bpm: number; start: number } | null;
}
export interface ProjectInfo { id: Id; name: string; clip: Id | null; duration: number; changed: Moment; thumbnail: string | null }

export interface ParamSpec {
  id: string;
  name: string;
  min: number;
  max: number;
  default: number;
  step: number;
  /** `color` is a colour as one number, 0xRRGGBB. `%` and `°` are for reading, the project holds the number itself. */
  unit: string;
  scale: "linear" | "log";
  choices: string[];
}
export interface EffectSpec { kind: string; name: string; about: string; group: string; params: ParamSpec[] }
/**
 * A picture effect or transition. `prelude + shader` is a whole WebGL 2 fragment shader. The export runs the same
 * body. `crates/montage/PREVIEW.md` says how to feed it.
 */
export interface ShaderSpec extends EffectSpec {
  shader: string;
  /** How often it is drawn, each time over what came out before. */
  passes: number;
  /** It needs the blurred copies of its picture, made with `stages.reduce`. */
  blur: boolean;
}
/** Several effects that make a look. */
export interface PicturePreset { id: string; name: string; group: string; about: string; effects: PictureEffect[] }
export interface Catalog {
  sounds: EffectSpec[];
  soundPresets: { id: string; name: string; group: string; effects: EffectConfig[] }[];
  pictures: ShaderSpec[];
  transitions: ShaderSpec[];
  picturePresets: PicturePreset[];
  /** Goes before every fragment shader here. */
  prelude: string;
  /** The vertex shader for all of them. It needs no buffers: draw three vertices as triangles. */
  vertex: string;
  /** What is drawn besides effects: a picture onto its layer, a layer onto the canvas, blurred copies, the background. */
  stages: { place: string; blend: string; reduce: string; backdrop: string; screen: string };
}

// crates/sources --------------------------------------------------------------------------------------

export type SourceId = "youtube" | "youtubemusic" | "tiktok" | "instagram" | "spotify" | "tidal" | "deezer" | "soundcloud" | "myinstants" | "voicemod" | "link";
export interface SourceInfo { id: SourceId; name: string; hasTrending: boolean; hasVideo: boolean; hasSearch: boolean }
export interface Hit {
  source: SourceId;
  id: string;
  title: string;
  author: string | null;
  duration: number | null;
  pageUrl: string;
  audioUrl: string | null;
  thumbnail: string | null;
  license: string | null;
}
export interface SearchPage { hits: Hit[]; next: number | null }

/** A picture found online, for the image editor. */
export interface ImageHit {
  source: string;
  id: string;
  title: string;
  author: string | null;
  license: string | null;
  pageUrl: string;
  thumbnail: string;
  /** The full picture. Load it through `image_fetch`. */
  url: string;
  width: number;
  height: number;
}

// Work that takes a while -----------------------------------------------------------------------------

/** What a finished video should be. */
export interface Output {
  /** Megabytes to fit into, or `null` for a quality. */
  targetMb: number | null;
  /** 0 to 100, used without `targetMb`. 100 copies a clip that was only trimmed, 75 looks like the source. */
  quality: number;
  codec: Codec;
  /**
   * The shorter side, as in 1080p. 0 keeps what the source or canvas has, and nothing is ever enlarged. With
   * `targetMb` this and `fps` are the most that the result may have.
   */
  height: number;
  fps: number;
  effort: Effort;
  /** Split into parts that each fit, after the user agreed. */
  split: boolean;
  /** `null` puts it into the library, or into a temporary place if it is only meant to be copied. */
  path: string | null;
  copy: boolean;
}

/** What fitting a size would mean, before anything is made. */
export interface FitPlan {
  fits: boolean;
  targetBytes: number;
  /** Smallest size that is still watchable. */
  minimumBytes: number;
  /** How many parts would be needed to stay watchable. */
  parts: number;
  /** The shorter side, as in 720p. */
  height: number;
  fps: number;
  /** Kilobits per second. */
  bitrate: number;
  /** 0 to 100, as predicted. */
  quality: number;
}

export type JobState = "waiting" | "running" | "done" | "failed" | "cancelled";
export interface Job {
  id: Id;
  kind: "export" | "fit" | "download" | "import" | "tools" | "save";
  title: string;
  state: JobState;
  /** 0 to 1. */
  progress: number;
  /** Seconds, once it is known. */
  left: number | null;
  /** Finished files. */
  files: string[];
  clips: Id[];
  /** 0 to 100, as measured on the result. */
  quality: number | null;
  error: AppError | null;
}

export interface Recording {
  /** The replay runs. */
  active: boolean;
  /** It runs, or will by itself. */
  on: boolean;
  /** Why it is not, although it should be. */
  problem: AppError | null;
  game: { id: Id; name: string } | null;
  target: "game" | "screen" | "region" | null;
  micMuted: boolean;
  stats: CaptureStats | null;
  /** Sounds that should be recorded and are not: the own voice, or anything else. */
  silent: ("mic" | "sound")[];
  /** The clips folder did not work, so the last file is in another one. */
  elsewhere: boolean;
  /** The game runs as administrator, and Windows keeps its keys from us. */
  keysBlocked: boolean;
}

export interface GameInfo extends GameProfile {
  clips: number;
  running: boolean;
  lastPlayed: Moment | null;
  icon: string | null;
  /** Events that this game can report. `events` holds the ones that are switched on. */
  offers: string[];
}
export interface Album { id: Id; name: string }
export interface Storage { clipsBytes: number; trashBytes: number; cacheBytes: number; freeBytes: number; totalBytes: number; folder: string; /** `false` if nothing can be saved in the folder. Left out if that is not known. */ writable?: boolean }

export interface AppError {
  kind:
    | "notFound" | "offline" | "timeout" | "blocked" | "unsupported" | "needsTools" | "notAllowed" | "noEncoder"
    | "missing" | "diskFull" | "cancelled" | "nothingRecorded" | "cannotFit" | "tooNew" | "busy" | "other";
  detail?: string;
}

export interface Start {
  settings: Settings;
  recording: Recording;
  clips: LibraryClip[];
  albums: Album[];
  games: GameInfo[];
  jobs: Job[];
  version: string;
  platform: "windows" | "macos" | "linux";
  /** What this system cannot do, so that the window does not offer it: `gameAudio`, `appAudio`, `voice`, `windowCapture`. */
  missing: string[];
  toolsReady: boolean;
  /** A newer version that was found while the window was closed. */
  update: { version: string; notes: string } | null;
  /** The window opened to ask whether to quit. */
  leaving?: Loss | null;
}
/** What quitting would lose: videos and downloads that are being made, and a project that cannot be saved. */
export interface Loss { making: number; unsaved: boolean }

/** Name: [arguments, answer] */
export interface Commands {
  start: [{}, Start];
  /** The first picture is on the screen, so what stood in for the window can go. */
  page_drawn: [{}, void];
  set_settings: [{ settings: Settings }, void];
  hardware: [{ test: boolean }, Hardware];
  /** What `automatic` comes down to on this computer, and why, as keys of the texts. */
  recommend: [{ quality: Quality }, { record: RecordSettings; reasons: string[] }];
  audio_devices: [{}, { inputs: { id: string; name: string }[]; programs: { program: string; name: string }[] }];
  /** Watches the levels for the settings page while it is open. */
  watch_levels: [{ on: boolean }, void];
  suspend_hotkeys: [{ on: boolean }, void];

  set_replay: [{ on: boolean }, void];
  save_clip: [{ seconds: number | null }, LibraryClip];
  toggle_recording: [{}, void];
  take_screenshot: [{}, LibraryClip];
  pause_recording: [{ paused: boolean }, void];
  add_marker: [{ label: string }, void];
  /** Opens the snipping tool over the whole screen, like its shortcut does. */
  snip: [{ mode?: "photo" | "video" }, void];
  mute_mic: [{ muted: boolean }, void];

  update_clip: [{ id: Id; change: Partial<Pick<LibraryClip, "title" | "favorite" | "albums" | "game" | "markers">> }, LibraryClip];
  trash_clips: [{ ids: Id[] }, void];
  restore_clips: [{ ids: Id[] }, void];
  delete_clips: [{ ids: Id[] }, void];
  /** Names of the projects that need one of these clips. */
  projects_with: [{ ids: Id[] }, string[]];
  import_clips: [{ paths: string[] }, LibraryClip[]];
  /**
   * Clips have a sound for each source, and chats only play the first one. So these hand over files with one
   * mixed sound, unless `raw` asks for the files as they are.
   */
  copy_clips: [{ ids: Id[]; raw: boolean }, void];
  drag_clips: [{ ids: Id[]; raw: boolean }, boolean];
  reveal_clip: [{ id: Id }, void];
  set_albums: [{ albums: Album[] }, void];
  storage: [{}, Storage];
  clear_cache: [{}, void];

  set_game: [{ game: GameProfile }, void];
  forget_game: [{ id: Id }, void];
  running_programs: [{}, { program: string; name: string; icon: string | null }[]];

  /** A trimmed, unedited clip. */
  quick_export: [
    {
      id: Id;
      from: number;
      to: number;
      output: Output;
      /** How loud each sound is, by its place in the file. 1 is unchanged, `null` leaves all as they are. */
      volumes: number[] | null;
    },
    Id,
  ];
  /** Without `from` and `to` the whole clip. */
  plan_fit: [{ id: Id; from: number | null; to: number | null; targetMb: number }, FitPlan];
  cancel_job: [{ id: Id }, void];
  dismiss_job: [{ id: Id }, void];
  copy_files: [{ paths: string[] }, void];

  catalog: [{}, Catalog];
  projects: [{}, ProjectInfo[]];
  project_new: [{ clip: Id | null }, Project];
  project_open: [{ id: Id }, Project];
  project_current: [{}, Project | null];
  /** Sent whole after every change. */
  project_set: [{ project: Project }, void];
  project_delete: [{ id: Id }, void];
  project_add: [{ from: { type: "file"; path: string } | { type: "clip"; id: Id } | { type: "hit"; hit: Hit; video: boolean } }, Media];
  project_play: [{ at: number; from: number | null; to: number | null; looped: boolean }, void];
  project_pause: [{}, void];
  /**
   * Pictures that the window drew, by the clip they belong to. PNG as base64. `frame` counts canvas frames since the
   * start of the clip, and a picture is shown until the next one, so a still text needs only frame 0. `density` is how
   * many pixels it has for each pixel of the canvas.
   */
  project_raster: [{ clip: Id; frame: number; density: number; png: string }, void];
  /** Gets everything ready that an export needs. Call it when somebody is about to make one. */
  project_prepare: [{}, void];
  project_export: [{ from: number | null; to: number | null; output: Output }, Id];
  project_plan_fit: [{ from: number | null; to: number | null; targetMb: number }, FitPlan];
  /** Works on a stretch of a sound and leaves the result in a new recording. */
  sound_tool: [{ media: string; from: number; to: number; tool: { type: "voice" | "noise" | "karaoke" | "singer"; strength: number } }, Media];
  sound_silences: [{ media: string; from: number; to: number; below: number; shortest: number }, [number, number][]];
  sound_beats: [{ media: string }, { bpm: number; beats: number[] }];

  /** The layers that the image editor left for a screenshot or picture. Text that only the window understands. */
  image_document: [{ id: Id }, string | null];
  /** `png` is base64. The first save keeps the original file, so that every change can be taken back. */
  image_save: [{ id: Id | null; png: string; document: string; asNew: boolean; title: string | null }, LibraryClip];
  image_copy: [{ png: string }, void];
  image_export: [{ png: string; path: string; quality: number }, void];
  /** A picture from the clipboard, a file or the internet, as an address that may be drawn on a canvas. */
  image_fetch: [{ from: { type: "clipboard" } | { type: "file"; path: string } | { type: "url"; url: string } }, string | null];
  search_images: [{ query: string; page: number }, { hits: ImageHit[]; next: number | null }];

  sources: [{}, SourceInfo[]];
  search: [{ source: SourceId; query: string; page: number }, SearchPage];
  resolve: [{ url: string }, { title: string; hits: Hit[] }];
  /** Fetches a hit without `audioUrl`, or its video, to a temporary place. Answers with an {@link Address}. */
  preview: [{ hit: Hit; video: boolean }, Address];
  /** Into the library. */
  download: [{ hit: Hit; video: boolean }, Id];
  install_tools: [{}, Id];

  open_link: [{ url: string }, void];
  /** Without another question. */
  quit: [{}, void];
  /** The user was asked whether to quit, and does not want to. */
  stay: [{}, void];
  check_update: [{}, { version: string; notes: string } | null];
  install_update: [{}, void];
}

export interface Events {
  /** The user wants to edit this picture: from the preview after a snip, or because the settings say so. */
  editImage: { id: Id };
  /** The user wants to see this video, or to edit it: from the preview after recording a part of the screen. */
  openClip: { id: Id; edit: boolean };
  recording: Recording;
  /** Sent only while the window is open. */
  stats: CaptureStats;
  levels: Partial<Record<AudioRole, number>>;
  clips: { added: LibraryClip[]; changed: LibraryClip[]; removed: Id[] };
  games: GameInfo[];
  job: Job;
  settings: Settings;
  /** The user wants to quit, but this would be lost. */
  leaving: Loss;
  /** The open project cannot be saved. Sent once, until it works again. */
  unsaved: AppError;
  /** A newer version was found. */
  update: { version: string; notes: string };
  /** The editor's sound is the clock that the pictures follow. */
  playhead: { playing: boolean; at: number };
  /** `name` is `<media id>.<audio stream>`, or a media id for its preview file. */
  media: { name: string; state: "growing" | "ready" | "failed"; duration: number };
}

/**
 * Bytes that the page loads by address instead of by command, from the `snap` protocol. Use `address()` in
 * `bridge.ts`, because the form differs between systems.
 *
 * - `clip/<id>`                    the video of a library clip, with byte ranges
 * - `clip-thumb/<id>`              a JPEG, 480 wide
 * - `media/<id>`                   what the editor previews: the file itself or a lighter copy, with ranges
 * - `strip/<id>?count=N&height=H`  N pictures from start to end next to each other in one JPEG. `clip:<id>` or `media:<id>`
 * - `clip-sound/<id>.<stream>`     one sound of a library clip by itself, with ranges. A web view only plays the first
 * - `wave/<media>.<stream>?from=&to=&count=`  peaks as i16 pairs, little endian. Also `wave/clip:<id>.<stream>`
 * - `icon/<game>`                  PNG
 * - `picture/<id>`                 a picture from `image_fetch`, until the app ends
 * - `original/<id>`                the file of a picture before its first change, for the layers to lie on
 */
export type Address = string;
