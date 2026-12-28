// The picture in the preview: brings together the clock, the video elements, the texts and the renderer.
// It paints when something has changed, and in every frame while it plays.

import type { Catalog, Id } from "../lib/api";
import { t } from "../lib/i18n.svelte";
import { toast } from "../lib/state.svelte";
import { editor } from "./editor.svelte";
import { ready } from "./fonts";
import { forgetPaint, paintSoon } from "./frames";
import { Renderer, type Pictures } from "./renderer";
import { mediaOf } from "./scene";
import { Titles } from "./titles";
import { Videos } from "./videos";

/** How much of the full size is drawn while playing, from the best to the fastest. */
const STEPS = [1, 0.75, 0.5, 0.35];
/** Milliseconds until a lost picture is tried again with a new canvas, and how often. */
const PATIENCE = 2500;
const MOST_TRIES = 6;
/** Milliseconds between two pictures from which on it does not look smooth any more. */
const SLOW = 23;

class Player {
  /** The picture could not be drawn, because the graphics card was taken away. It comes back by itself. */
  lost = $state(false);
  /** There is no WebGL 2 at all. */
  broken = $state(false);
  /** Goes up when a new canvas is needed, because the old one stays lost. */
  attempt = $state(0);
  /** How often in a row it was tried without a picture coming back. */
  #tries = 0;
  /** Goes up when a font has arrived, since texts then have another size. */
  #fonts = $state(0);
  /** Something on screen cannot be shown yet. */
  missing = $state.raw<{ name: string; gone: boolean } | null>(null);
  #canvas: HTMLCanvasElement | null = null;
  #catalog: Catalog | null = null;
  #renderer: Renderer | null = null;
  #videos = new Videos(() => this.paint());
  #titles = new Titles(() => this.paint());
  /** Pixels that the preview takes up on the screen. */
  #room = { width: 0, height: 0 };
  #step = 0;
  /** When pictures were painted, to find out how well it goes. */
  #last = 0;
  #average = 16;
  #painted = 0;
  #again: ReturnType<typeof setTimeout> | undefined;
  /** Everything that belongs into the last picture was in it. */
  #complete = false;
  /** The same, but small pictures count too. */
  #shown = false;

  open(canvas: HTMLCanvasElement, catalog: Catalog) {
    this.#canvas = canvas;
    this.#catalog = catalog;
    canvas.addEventListener("webglcontextlost", this.#onlost);
    canvas.addEventListener("webglcontextrestored", this.#onback);
    editor.renewed = (media) => this.#videos.renew(media);
    this.#start();
  }

  #start() {
    try {
      this.#renderer = new Renderer(this.#canvas!, this.#catalog!);
    } catch {
      this.#renderer = null;
      if (this.#tries >= MOST_TRIES) this.broken = true;
      else this.#wait();
      return;
    }
    this.lost = this.broken = false;
    this.#tries = 0;
    this.#videos.use(this.#renderer);
    this.#titles.use(this.#renderer);
    if (editor.project) this.#renderer.prepare(editor.project);
    this.paint();
  }

  #onlost = (event: Event) => {
    // Without this it never comes back.
    event.preventDefault();
    this.#renderer = null;
    this.#wait();
  };
  /** Mostly the browser brings it back. After a crash of the graphics driver it may refuse to. */
  #wait() {
    this.lost = true;
    clearTimeout(this.#again);
    this.#again = setTimeout(() => {
      if (!this.lost || this.#tries >= MOST_TRIES) return;
      this.#tries++;
      this.attempt++;
    }, PATIENCE * (1 + this.#tries));
  }
  #onback = () => {
    clearTimeout(this.#again);
    this.#start();
  };

  close() {
    forgetPaint(this);
    this.#canvas?.removeEventListener("webglcontextlost", this.#onlost);
    this.#canvas?.removeEventListener("webglcontextrestored", this.#onback);
    editor.renewed = () => {};
    this.#videos.close();
    this.#titles.close();
    this.#renderer?.close();
    this.#renderer = this.#canvas = this.#catalog = null;
    clearTimeout(this.#again);
    this.missing = null;
  }

  resize(width: number, height: number) {
    this.#room = { width, height };
    this.paint();
  }

  /** The project has changed, so other shaders may be needed soon. */
  prepare() {
    if (editor.project) this.#renderer?.prepare(editor.project);
  }

  paint() {
    if (this.#canvas) paintSoon(this, this.#paint);
  }

  #paint = () => {
    const { project, playing, winding } = editor;
    const renderer = this.#renderer;
    if (!project || !renderer || !this.#canvas || !this.#room.width) return;
    const runs = playing && editor.peek === null;
    this.#judge(runs);
    const { width, height } = project.canvas;
    // No more than can be seen, and no more than the project has.
    const share = Math.min(1, this.#room.width / width) * (runs || winding ? STEPS[this.#step] : 1);
    const [w, h] = [Math.max(16, Math.round(width * share)), Math.max(16, Math.round(height * share))];
    if (this.#canvas.width !== w || this.#canvas.height !== h) [this.#canvas.width, this.#canvas.height] = [w, h];
    renderer.resize(w, h);

    // The very end belongs to no clip any more, but black would only confuse.
    const last = editor.length - 0.5 / editor.fps;
    const wanted = editor.peek ?? editor.now;
    const at = wanted >= last && last > 0 ? last : wanted;
    const { media } = editor;
    let missing = null as typeof this.missing;
    this.#complete = this.#shown = true;
    const pictures: Pictures = (seen) => {
      if (seen.clip.content.type === "text") {
        // A new text stands at the cursor, where one that flies in cannot be seen yet. An empty frame would look broken.
        const calm = !playing && editor.clips.has(seen.clip.id) && seen.at < 1 / editor.fps;
        return this.#titles.picture(seen.clip, seen.at, project.canvas, calm);
      }
      const source = mediaOf(seen.clip, media);
      if (!source) return null;
      const picture = this.#videos.picture(seen, source, runs);
      this.#complete &&= !!picture;
      if (!picture && this.#videos.isMissing(source.id)) missing = { name: source.name, gone: this.#videos.isGone(source.id) };
      if (picture) return picture;
      const rough = this.#videos.rough(seen, source);
      this.#shown &&= !!rough;
      return rough;
    };
    this.#videos.begin();
    renderer.draw(project, at, pictures, editor.typing);
    this.#videos.end(project, media, at, runs);
    if (missing?.name !== this.missing?.name || missing?.gone !== this.missing?.gone) this.missing = missing;
    if (renderer.behind) this.paint();
  };

  /** The picture under the cursor in full size, into the clipboard. */
  async copyPicture() {
    const canvas = this.#canvas;
    if (!canvas || !editor.project || !this.#renderer) return;
    editor.pause();
    const room = this.#room;
    // Drawn and read in one go, before the browser clears it.
    this.#room = editor.project.canvas;
    this.#paint();
    const picture = new Promise<Blob>((done, failed) => canvas.toBlob((blob) => (blob ? done(blob) : failed()), "image/png"));
    this.#room = room;
    this.paint();
    await navigator.clipboard.write([new ClipboardItem({ "image/png": picture })]).then(
      () => toast(t("editor.pictureCopied"), { tone: "good" }),
      () => toast(t("editor.cannotCopy"), { tone: "bad" }),
    );
  }

  /** What is seen now, small, for whoever wants to show what an effect would do to it, and whether it is final. */
  still(width: number): { picture: ImageBitmap; done: boolean } | null {
    const canvas = this.#canvas;
    if (!canvas || !this.#renderer || this.lost || editor.empty) return null;
    this.#paint();
    if (!this.#shown) return null;
    const small = new OffscreenCanvas(width, Math.round((width * canvas.height) / canvas.width));
    small.getContext("2d")!.drawImage(canvas, 0, 0, small.width, small.height);
    return { picture: small.transferToImageBitmap(), done: this.#complete && !this.#renderer.behind };
  }

  /** Fewer pixels if the computer cannot keep up, and all of them again once it could. */
  #judge(runs: boolean) {
    const now = performance.now();
    const passed = now - this.#last;
    this.#last = now;
    if (!runs || passed > 250) {
      this.#painted = 0;
      this.#average = 16;
      return;
    }
    this.#average += (passed - this.#average) * 0.06;
    this.#painted++;
    // The first ones after a start or a change say nothing.
    if (this.#painted < 45) return;
    if (this.#average > SLOW && this.#step < STEPS.length - 1) {
      this.#step++;
      this.#painted = 0;
      this.#average = 16;
    } else if (this.#painted > 900 && this.#average < 17.5 && this.#step > 0) {
      this.#step--;
      this.#painted = 0;
    }
  }

  /** What part of the full size is drawn while playing. */
  get quality() {
    return STEPS[this.#step];
  }
  get videos() {
    return this.#videos.count;
  }
  /** Size of the drawn text of a clip as shares of the canvas, for the handles around it. */
  sizeOfText(id: Id): [number, number] | null {
    const clip = editor.project?.pictures.flatMap((track) => track.clips).find((one) => one.id === id);
    if (clip?.content.type === "text") void (ready(clip.content.font, () => this.#fonts++) || this.#fonts);
    return clip && editor.project ? this.#titles.size(clip, editor.project.canvas) : null;
  }
}

export const player = new Player();
