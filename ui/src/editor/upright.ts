// The shape of the finished video, and making a wide recording fit a tall one.

import type { Media, PictureClip, Project } from "../lib/api";
import * as edit from "./edit";
import { fillPart } from "./place";
import { mediaOf, still } from "./scene";

export type Shape = "16:9" | "9:16" | "1:1" | "4:5" | "own";
export const SHAPES: { id: Shape; ratio: number }[] = [
  { id: "16:9", ratio: 16 / 9 },
  { id: "9:16", ratio: 9 / 16 },
  { id: "1:1", ratio: 1 },
  { id: "4:5", ratio: 4 / 5 },
  { id: "own", ratio: 0 },
];

type Canvas = Project["canvas"];
/** Encoders want even sizes. */
export const even = (size: number) => Math.max(16, Math.round(size / 2) * 2);

export const shapeOf = ({ width, height }: Canvas): Shape => SHAPES.find((shape) => shape.ratio && Math.abs(width / height / shape.ratio - 1) < 0.01)?.id ?? "own";

/** The same shorter side in another shape. */
export function shaped(canvas: Canvas, shape: Shape): Canvas {
  const ratio = SHAPES.find((one) => one.id === shape)?.ratio;
  if (!ratio) return canvas;
  const side = Math.min(canvas.width, canvas.height);
  return { ...canvas, width: even(ratio >= 1 ? side * ratio : side), height: even(ratio >= 1 ? side : side / ratio) };
}
export type Upright = "fill" | "blur" | "camera";
export type Region = PictureClip["crop"];

/** How much of the height the camera takes when the picture is split. */
const CAMERA = 0.36;

/** The same moment of the same recording as a clip of the main track: a camera that was cut out before. */
const isCopy = (clip: PictureClip, ground: PictureClip[]) =>
  clip.content.type === "media" && ground.some((one) => one !== clip && edit.sourceOf(one) === edit.sourceOf(clip) && Math.abs(one.start - clip.start) < 1e-3 && Math.abs(one.from - clip.from) < 1e-3);

/**
 * Turns a wide video into a tall one. `fill` cuts the sides off, `blur` shows all of it over a blurred copy,
 * and `camera` puts a part of the picture over the rest of it, which is what people with a camera do.
 */
export function upright(project: Project, how: Upright, media: Map<string, Media>, camera: Region = [0.72, 0.62, 0, 0], name = ""): Project {
  const canvas = shaped({ ...project.canvas, ...(how === "blur" ? { background: "blur" } : {}) }, "9:16");
  const isWide = (clip: PictureClip) => {
    const source = mediaOf(clip, media);
    return !!source?.width && source.width / source.height > canvas.width / canvas.height;
  };
  const [ground, ...above] = project.pictures;
  if (!ground) return { ...project, canvas };
  // Doing it again replaces what was cut out the last time.
  const rest = above
    .map((track) => ({ track, clips: track.clips.filter((clip) => !isCopy(clip, ground.clips)) }))
    .filter(({ track, clips }) => clips.length || !track.clips.length)
    .map(({ track, clips }) => ({ ...track, clips }));
  const top: PictureClip[] = [];
  const place = (clip: PictureClip): PictureClip => {
    const source = mediaOf(clip, media);
    if (!source || !isWide(clip)) return clip;
    const natural: [number, number] = [source.width, source.height];
    if (how === "blur") return { ...clip, crop: [0, 0, 0, 0], fit: "contain", x: still(0.5), y: still(0.5), scale: still(1) };
    if (how === "fill") return fillPart(clip, natural, canvas, { x: 0, y: 0, width: 1, height: 1 });
    const link = clip.link ?? edit.newId();
    top.push({ ...fillPart(clip, natural, canvas, { x: 0, y: 0, width: 1, height: CAMERA }, camera), id: edit.newId(), link, name, effects: [], enter: null, leave: null });
    return fillPart({ ...clip, link }, natural, canvas, { x: 0, y: CAMERA, width: 1, height: 1 - CAMERA });
  };
  const next = [{ ...ground, clips: ground.clips.map(place) }, ...(top.length ? [edit.newPictureTrack(top)] : []), ...rest];
  return { ...project, canvas, pictures: next };
}
