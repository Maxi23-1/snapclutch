// Texts as textures for the preview, and as pictures for the export.

import type { Id, PictureClip, Project, TextContent } from "../lib/api";
import { call } from "../lib/bridge";
import { allReady, ready } from "./fonts";
import type { Renderer, Source, Texture } from "./renderer";
import { drawText, framesOf, layout, restsAfter, type Layout } from "./text";

/** Largest picture of a text. Both sides can work with it. */
const LARGEST = 4096;
/** Pixels for each pixel of the canvas that are still worth it when a text is enlarged. */
const FINEST = 4;

interface Title {
  key: string;
  made: Layout;
  texture: Texture | null;
  /** The moment it was drawn for, or infinite once it rests. */
  at: number;
  used: number;
}

/** The largest that a clip gets to be. */
const largest = (clip: PictureClip) => Math.max(clip.scale.value * +!clip.scale.keys.length, ...clip.scale.keys.map((key) => key.value), 0.05);

/** As sharp as it can be without getting larger than a texture may be. */
function fitted(content: TextContent, canvas: Project["canvas"], density: number): [Layout, number] {
  let made = layout(content, canvas, density);
  const over = Math.max(made.width, made.height) / LARGEST;
  if (over <= 1) return [made, density];
  const less = (density / over) * 0.98;
  made = layout(content, canvas, less);
  return [made, less];
}

export class Titles {
  #titles = new Map<Id, Title & { density: number }>();
  #paper = new OffscreenCanvas(1, 1);
  #renderer: Renderer | null = null;
  #changed: () => void;
  #frame = 0;

  constructor(changed: () => void) {
    this.#changed = changed;
  }

  use(renderer: Renderer) {
    this.#renderer = renderer;
    this.#titles.clear();
  }

  /** `calm` shows it as it will stand once it has flown in. */
  picture(clip: PictureClip, at: number, canvas: Project["canvas"], calm = false): Source | null {
    const { content } = clip;
    if (content.type !== "text" || !this.#renderer || !content.text.trim()) return null;
    const isReady = ready(content.font, () => (this.#titles.clear(), this.#changed()));
    const wanted = (this.#renderer.height / canvas.height) * largest(clip);
    // In steps, so that enlarging does not draw it anew all the time.
    const step = Math.min(FINEST, 2 ** (Math.ceil(Math.log2(wanted) * 2) / 2));
    const key = `${JSON.stringify(content)}${step}/${canvas.width}x${canvas.height}/${isReady}`;
    let title = this.#titles.get(clip.id);
    if (title?.key !== key) {
      const [made, density] = fitted(content, canvas, step);
      title = { key, made, density, texture: title?.texture ?? null, at: NaN, used: 0 };
      this.#titles.set(clip.id, title);
    }
    title.used = ++this.#frame;
    const rests = restsAfter(content);
    const moment = at >= rests || (calm && rests < Infinity) ? Infinity : at;
    if (title.at !== moment || !title.texture) {
      this.#draw(title.made, Math.min(moment, 1e4));
      title.texture = this.#renderer.upload(this.#paper, this.#paper.width, this.#paper.height, title.texture);
      title.at = moment;
    }
    if (this.#titles.size > 40) this.#tidy();
    const { made, density } = title;
    return { texture: title.texture, natural: { share: [made.width / density / canvas.width, made.height / density / canvas.height] } };
  }

  /** How large the letters are before they are scaled, as shares of the canvas, for what is drawn around them. */
  size(clip: PictureClip, canvas: Project["canvas"]): [number, number] | null {
    if (clip.content.type !== "text") return null;
    const { block, size } = layout(clip.content, canvas, 1);
    return [(block.width + size * 0.5) / canvas.width, (block.height + size * 0.25) / canvas.height];
  }

  #tidy() {
    const oldest = [...this.#titles].sort((a, b) => a[1].used - b[1].used).slice(0, 20);
    for (const [id, title] of oldest) {
      if (title.texture) this.#renderer?.drop(title.texture);
      this.#titles.delete(id);
    }
  }

  #draw(made: Layout, seconds: number) {
    const pen = this.#paper.getContext("2d")!;
    if (this.#paper.width !== made.width || this.#paper.height !== made.height) [this.#paper.width, this.#paper.height] = [made.width, made.height];
    else pen.clearRect(0, 0, made.width, made.height);
    drawText(pen, made, seconds);
  }

  close() {
    this.#titles.clear();
    this.#renderer = null;
    this.#paper = new OffscreenCanvas(1, 1);
  }
}

// For the export ---------------------------------------------------------------------------------------

/** What the Rust side has already, by the clip. */
const sent = new Map<Id, string>();
export const forgetSent = () => sent.clear();

async function encoded(canvas: OffscreenCanvas): Promise<string> {
  const bytes = new Uint8Array(await (await canvas.convertToBlob({ type: "image/png" })).arrayBuffer());
  let text = "";
  for (let at = 0; at < bytes.length; at += 0x8000) text += String.fromCharCode(...bytes.subarray(at, at + 0x8000));
  return btoa(text);
}

/** Hands over every text at the size of the export. Those that did not change since are left out. */
export async function sendTitles(project: Project, height: number) {
  const clips = project.pictures.flatMap((track) => (track.hidden ? [] : track.clips.filter((clip) => clip.content.type === "text" && clip.content.text.trim())));
  await allReady([...new Set(clips.map((clip) => (clip.content as TextContent).font))]);
  const paper = new OffscreenCanvas(1, 1);
  const pen = paper.getContext("2d")!;
  for (const clip of clips) {
    const content = clip.content as TextContent;
    const wanted = Math.min(FINEST, ((height || project.canvas.height) / project.canvas.height) * largest(clip));
    const frames = framesOf(clip, project.canvas.fps);
    const key = JSON.stringify([content, project.canvas, wanted, frames.length]);
    if (sent.get(clip.id) === key) continue;
    const [made, density] = fitted(content, project.canvas, wanted);
    [paper.width, paper.height] = [made.width, made.height];
    for (const frame of frames) {
      pen.clearRect(0, 0, made.width, made.height);
      drawText(pen, made, frame / project.canvas.fps);
      await call("project_raster", { clip: clip.id, frame, density, png: await encoded(paper) });
    }
    sent.set(clip.id, key);
  }
}
