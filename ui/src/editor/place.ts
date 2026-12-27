// Moving, sizing, turning and cutting a picture by its handles. Everything is in shares of the canvas, and
// distances on it are measured in its height, so that they are the same in both directions.

import type { Media, PictureClip, Project } from "../lib/api";
import { setValue } from "./edit";
import { placeOf, sizeOf, valueAt, type Natural, type Place } from "./scene";

export type Canvas = Project["canvas"];
export type Edge = "left" | "top" | "right" | "bottom";
const EDGES: Edge[] = ["left", "top", "right", "bottom"];

export const naturalOf = (clip: PictureClip, media: Media | null, text: [number, number] | null, canvas: Canvas): Natural =>
  text ? { share: text } : { pixels: clip.content.type === "media" && media?.width ? [media.width, media.height] : [canvas.width, canvas.height] };

/** A point on the canvas as seen from the middle of a picture, along its own sides, in heights of the canvas. */
export function toLocal(place: Place, x: number, y: number, aspect: number): [number, number] {
  const [dx, dy] = [(x - place.x) * aspect, y - place.y];
  const [cos, sin] = [Math.cos(-place.turn), Math.sin(-place.turn)];
  return [dx * cos - dy * sin, dx * sin + dy * cos];
}
export function toCanvas(place: Place, across: number, down: number, aspect: number): [number, number] {
  const [cos, sin] = [Math.cos(place.turn), Math.sin(place.turn)];
  return [place.x + (across * cos - down * sin) / aspect, place.y + across * sin + down * cos];
}

export function isInside(place: Place, x: number, y: number, aspect: number): boolean {
  const [across, down] = toLocal(place, x, y, aspect);
  return Math.abs(across) <= (place.width * aspect) / 2 && Math.abs(down) <= place.height / 2;
}

/** The box around a picture that may be turned. */
export function boundsOf(place: Place, aspect: number): { left: number; right: number; top: number; bottom: number } {
  const [w, h] = [(place.width * aspect) / 2, place.height / 2];
  const [cos, sin] = [Math.abs(Math.cos(place.turn)), Math.abs(Math.sin(place.turn))];
  const [across, down] = [(w * cos + h * sin) / aspect, w * sin + h * cos];
  return { left: place.x - across, right: place.x + across, top: place.y - down, bottom: place.y + down };
}

/** Pulls a picture to the middle and to the edges. Answers with the lines that it snapped to. */
export function snapMove(place: Place, x: number, y: number, aspect: number, near: { x: number; y: number }): { x: number; y: number; lines: { x: number[]; y: number[] } } {
  const box = boundsOf({ ...place, x, y }, aspect);
  const best = (offers: [found: number, wanted: number][], near: number) =>
    offers.map(([found, wanted]) => ({ by: wanted - found, line: wanted })).filter(({ by }) => Math.abs(by) < near).sort((a, b) => Math.abs(a.by) - Math.abs(b.by))[0];
  const across = best([[x, 0.5], [box.left, 0], [box.right, 1]], near.x);
  const down = best([[y, 0.5], [box.top, 0], [box.bottom, 1]], near.y);
  return { x: x + (across?.by ?? 0), y: y + (down?.by ?? 0), lines: { x: across ? [across.line] : [], y: down ? [down.line] : [] } };
}

/**
 * Cuts a side of the picture off, or brings it back. `by` is how far the edge moves outwards, in heights of
 * the canvas. The rest of the picture stays where it is.
 */
export function cutEdge(clip: PictureClip, at: number, natural: Natural, canvas: Canvas, edge: Edge, by: number): PictureClip {
  const aspect = canvas.width / canvas.height;
  const place = placeOf(clip, at, natural, canvas);
  const index = EDGES.indexOf(edge);
  const flat = index % 2 === 0;
  // Mirrored, the left side shows what is on the right of the source.
  const side = (flat && clip.flipX) || (!flat && clip.flipY) ? (index + 2) % 4 : index;
  const seen = 1 - clip.crop[side] - clip.crop[(side + 2) % 4];
  const size = flat ? place.width * aspect : place.height;
  if (size <= 0) return clip;
  const crop = [...clip.crop] as PictureClip["crop"];
  crop[side] = Math.min(1 - crop[(side + 2) % 4] - 0.02, Math.max(0, crop[side] - (by / size) * seen));
  const next = { ...clip, crop };
  const moved = ((clip.crop[side] - crop[side]) / seen) * size;
  // Another shape fits into the canvas in another size, which would look like a jump.
  const [before, after] = [sizeOf(clip, natural, canvas), sizeOf(next, natural, canvas)];
  const each = (size: [number, number], crop: PictureClip["crop"]) => (flat ? size[1] / (1 - crop[1] - crop[3]) : size[0] / (1 - crop[0] - crop[2]));
  const scale = clip.fit === "stretch" ? 1 : each(before, clip.crop) / each(after, crop);
  const way = index < 2 ? -1 : 1;
  const [x, y] = toCanvas(place, flat ? (moved / 2) * way : 0, flat ? 0 : (moved / 2) * way, aspect);
  return {
    ...next,
    scale: scale === 1 ? clip.scale : setValue(clip.scale, at, valueAt(clip.scale, at) * scale),
    x: setValue(clip.x, at, x),
    y: setValue(clip.y, at, y),
  };
}

/** Degrees, pulled to the usual ones. */
export function snapTurn(degrees: number, near = 3): number {
  const right = Math.round(degrees / 45) * 45;
  return Math.abs(degrees - right) < near ? right : Math.round(degrees * 10) / 10;
}

/** Cuts a clip so that it fills a part of the canvas. `focus` is the part of the source to keep, or all of it. */
export function fillPart(clip: PictureClip, natural: [number, number], canvas: Canvas, part: { x: number; y: number; width: number; height: number }, focus: PictureClip["crop"] = [0, 0, 0, 0]): PictureClip {
  const still = (value: number) => ({ value, keys: [] });
  const wanted = (part.width * canvas.width) / (part.height * canvas.height);
  const [w, h] = [(1 - focus[0] - focus[2]) * natural[0], (1 - focus[1] - focus[3]) * natural[1]];
  const crop = [...focus] as PictureClip["crop"];
  if (w / h > wanted) {
    const extra = (w - h * wanted) / natural[0] / 2;
    [crop[0], crop[2]] = [crop[0] + extra, crop[2] + extra];
  } else {
    const extra = (h - w / wanted) / natural[1] / 2;
    [crop[1], crop[3]] = [crop[1] + extra, crop[3] + extra];
  }
  const next: PictureClip = { ...clip, crop, fit: "contain", rotation: still(0), corners: 0 };
  const [width] = sizeOf(next, { pixels: natural }, canvas);
  return { ...next, scale: still(part.width / width), x: still(part.x + part.width / 2), y: still(part.y + part.height / 2) };
}
