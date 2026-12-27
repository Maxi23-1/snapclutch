// Small moving pictures of what an effect or a transition does, made from what is on the screen right now by
// the renderer that draws the preview. One hidden canvas draws them all.

import type { Catalog, PictureEffect, Project, Transition } from "../lib/api";
import { address } from "../lib/bridge";
import { app } from "../lib/state.svelte";
import { newPicture, newPictureTrack } from "./edit";
import { editor } from "./editor.svelte";
import { animate } from "./frames";
import { player } from "./player.svelte";
import { Renderer, type Pictures, type Source } from "./renderer";

const [WIDTH, HEIGHT] = [224, 126];
/** Milliseconds that drawing may take in a frame. */
const PATIENCE = 6;

export type Sample = { effects: PictureEffect[] } | { transition: Transition };
interface Tile {
  what: Sample;
  pen: CanvasRenderingContext2D;
  seen: boolean;
  dirty: boolean;
  /** When the pointer came, for the ones that play. */
  since: number | null;
}

/** Hills under an evening sky, for when there is no picture yet. */
function scene(hue: number): ImageBitmap {
  const paper = new OffscreenCanvas(WIDTH, HEIGHT);
  const pen = paper.getContext("2d")!;
  const sky = pen.createLinearGradient(0, 0, 0, HEIGHT);
  sky.addColorStop(0, `hsl(${hue} 38% 32%)`);
  sky.addColorStop(0.7, `hsl(${hue + 150} 62% 68%)`);
  pen.fillStyle = sky;
  pen.fillRect(0, 0, WIDTH, HEIGHT);
  pen.fillStyle = `hsl(${hue + 165} 90% 88%)`;
  pen.beginPath();
  pen.arc(WIDTH * 0.68, HEIGHT * 0.42, 15, 0, 7);
  pen.fill();
  for (const [at, light, tall] of [[0.62, 34, 16], [0.76, 22, 11], [0.9, 12, 7]]) {
    pen.fillStyle = `hsl(${hue + 10} 34% ${light}%)`;
    pen.beginPath();
    pen.moveTo(0, HEIGHT);
    for (let x = 0; x <= WIDTH; x += 4) pen.lineTo(x, HEIGHT * at - Math.sin(x / 23 + at * 9) * tall - Math.sin(x / 9 + at * 40) * tall * 0.25);
    pen.lineTo(WIDTH, HEIGHT);
    pen.fill();
  }
  return paper.transferToImageBitmap();
}

class Samples {
  #renderer: Renderer | null = null;
  #canvas: OffscreenCanvas | null = null;
  #sources: [Source, Source] | null = null;
  #tiles = new Map<HTMLCanvasElement, Tile>();
  #halt: (() => void) | null = null;
  #watcher: IntersectionObserver | null = null;
  #users = 0;

  /** Keeps the renderer as long as a panel is open. */
  open(catalog: Catalog) {
    this.#users++;
    if (!this.#renderer) {
      this.#canvas = new OffscreenCanvas(WIDTH, HEIGHT);
      try {
        this.#renderer = new Renderer(this.#canvas, catalog);
      } catch {
        return;
      }
      this.#renderer.resize(WIDTH, HEIGHT);
      this.look();
    }
  }
  close() {
    if (--this.#users > 0) return;
    clearTimeout(this.#again);
    this.#halt?.();
    this.#halt = null;
    this.#hasOther = false;
    this.#watcher?.disconnect();
    this.#watcher = null;
    this.#renderer?.close();
    this.#renderer = this.#canvas = this.#sources = null;
    this.#tiles.clear();
  }

  /** Takes the picture that is on the screen now, or waits until there is one. */
  look(tries = 12) {
    clearTimeout(this.#again);
    const renderer = this.#renderer;
    if (!renderer) return;
    const bring = (picture: ImageBitmap, old?: Source): Source => {
      const source: Source = { texture: renderer.upload(picture, picture.width, picture.height, old?.texture), natural: { pixels: [picture.width, picture.height] } };
      picture.close();
      return source;
    };
    const still = player.still(WIDTH * 1.5);
    if (!still?.done && tries && !editor.empty) this.#again = setTimeout(() => this.look(tries - 1), 250);
    if (still || !this.#sources) this.#sources = [bring(still?.picture ?? scene(255), this.#sources?.[0]), this.#sources?.[1] ?? bring(scene(20))];
    this.#all();
    if (this.#hasOther) return;
    // The other side of a transition is another clip, if there is one.
    const used = new Set(editor.project?.media.map((media) => media.name));
    const other = app.clips.find((clip) => clip.trashed === null && !used.has(clip.title));
    if (!other) return;
    this.#hasOther = true;
    fetch(address(`clip-thumb/${other.id}`))
      .then((answer) => (answer.ok ? answer.blob() : Promise.reject()))
      .then(createImageBitmap)
      .then((picture) => {
        if (this.#renderer !== renderer || !this.#sources) return picture.close();
        this.#sources = [this.#sources[0], bring(picture, this.#sources[1])];
        this.#all();
      })
      .catch(() => {});
  }
  #hasOther = false;
  #again: ReturnType<typeof setTimeout> | undefined;

  #all() {
    for (const tile of this.#tiles.values()) tile.dirty = true;
    this.#wake();
  }

  /** For a canvas that shows what something does, and plays it while the pointer is on its card. */
  tile = (what: Sample) => (node: HTMLCanvasElement) => {
    [node.width, node.height] = [WIDTH, HEIGHT];
    const tile: Tile = { what, pen: node.getContext("2d")!, seen: false, dirty: true, since: null };
    this.#tiles.set(node, tile);
    this.#watcher ??= new IntersectionObserver((entries) => {
      for (const { target, isIntersecting } of entries) {
        const tile = this.#tiles.get(target as HTMLCanvasElement);
        if (tile) tile.seen = isIntersecting;
      }
      this.#wake();
    }, { rootMargin: "120px" });
    this.#watcher.observe(node);
    const card = node.closest<HTMLElement>("[data-card]") ?? node;
    const enter = () => {
      tile.since = performance.now();
      this.#wake();
    };
    const leave = () => {
      tile.since = null;
      tile.dirty = true;
      this.#wake();
    };
    card.addEventListener("pointerenter", enter);
    card.addEventListener("pointerleave", leave);
    return () => {
      card.removeEventListener("pointerenter", enter);
      card.removeEventListener("pointerleave", leave);
      this.#watcher?.unobserve(node);
      this.#tiles.delete(node);
    };
  };

  #wake() {
    this.#halt ??= animate(() => {
      const more = this.#work();
      if (!more) this.#halt = null;
      return more;
    });
  }

  #work(): boolean {
    if (!this.#renderer || !this.#sources) return false;
    const end = performance.now() + PATIENCE;
    let more = false;
    for (const tile of this.#tiles.values()) {
      const plays = tile.since !== null;
      if (!tile.seen || (!tile.dirty && !plays)) continue;
      if (performance.now() > end) return true;
      const done = this.#draw(tile);
      if (done) tile.dirty = false;
      more ||= plays || !done;
    }
    return more;
  }

  /** Answers whether it could be drawn. Shaders take a moment the first time. */
  #draw({ what, pen, since }: Tile): boolean {
    const seconds = since === null ? null : (performance.now() - since) / 1000;
    const [a, b] = this.#sources!;
    const clip = (media: string, start: number, length: number) => ({ ...newPicture({ type: "media", media }, "", start, length), id: media, fit: "cover" as const });
    const clips = "effects" in what
      ? [{ ...clip("a", 0, 60), effects: what.effects.map((effect) => ({ ...effect, enabled: true })) }]
      : [clip("a", 0, 2), { ...clip("b", 2, 2), enter: { ...what.transition, length: 1 } }];
    // Half way says most about a transition. Moving, it pauses a little at both ends.
    const at = "effects" in what ? 0.35 + (seconds ?? 0) : seconds === null ? 2.45 : 1.8 + (seconds % 1.5);
    const project = { canvas: { width: WIDTH, height: HEIGHT, fps: 60, background: "#000000" }, pictures: [newPictureTrack(clips)] } as unknown as Project;
    const pictures: Pictures = (seen) => (seen.clip.id === "a" ? a : b);
    this.#renderer!.draw(project, at, pictures);
    if (this.#renderer!.behind) return false;
    pen.drawImage(this.#canvas!, 0, 0);
    return true;
  }
}
export const samples = new Samples();
