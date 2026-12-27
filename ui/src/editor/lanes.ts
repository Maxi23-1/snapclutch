// Which track lies where on the timeline: pictures from the top one down to the main one, then sounds.

import type { Id, Project } from "../lib/api";
import type { AnyTrack, Side } from "./edit";

export interface Lane {
  track: AnyTrack;
  side: Side;
  /** Among the tracks of its kind, as the project counts them. */
  index: number;
  y: number;
  height: number;
}

const GAP = 3;
/** Between what is seen and what is heard. */
const BREAK = 9;
/** Free room over the first track, where a clip can be let go to get a new one. */
export const HEAD = 12;
/** The same under the last one, with room for the buttons. */
export const FOOT = 44;

const HEIGHTS = { ground: 60, picture: 44, sound: 46, lines: 66 };

/** `room` is what the lanes may take up before somebody has to scroll. They grow a little to use it. */
export function layLanes(project: Pick<Project, "pictures" | "sounds"> | null, room: number, lines: boolean): { lanes: Lane[]; height: number } {
  if (!project) return { lanes: [], height: 0 };
  const rows = [
    ...project.pictures.map((track, index) => ({ track, side: "pictures" as const, index, height: index ? HEIGHTS.picture : HEIGHTS.ground })).reverse(),
    ...project.sounds.map((track, index) => ({ track, side: "sounds" as const, index, height: lines ? HEIGHTS.lines : HEIGHTS.sound })),
  ];
  const gaps = GAP * Math.max(0, rows.length - 1) + (project.pictures.length && project.sounds.length ? BREAK - GAP : 0) + HEAD + FOOT;
  const plain = rows.reduce((sum, row) => sum + row.height, 0);
  const grow = plain ? Math.min(1.45, Math.max(0.84, (room - gaps) / plain)) : 1;
  let y = HEAD;
  const lanes = rows.map((row, at): Lane => {
    if (at) y += rows[at - 1].side === row.side ? GAP : BREAK;
    const lane = { ...row, y, height: Math.round(row.height * grow) };
    y += lane.height;
    return lane;
  });
  return { lanes, height: y + FOOT };
}

/** The lane at a height, or the closest one. Above the first and below the last one there is a new track. */
export function laneAt(lanes: Lane[], y: number): Lane | "above" | "below" | null {
  if (!lanes.length) return null;
  if (y < lanes[0].y - 2) return "above";
  const last = lanes.at(-1)!;
  if (y > last.y + last.height + 4) return "below";
  return lanes.reduce((best, lane) => (away(lane, y) < away(best, y) ? lane : best));
}
const away = (lane: Lane, y: number) => Math.max(0, lane.y - y, y - lane.y - lane.height);

export const laneOf = (lanes: Lane[], id: Id | null) => lanes.find((lane) => lane.track.id === id);
