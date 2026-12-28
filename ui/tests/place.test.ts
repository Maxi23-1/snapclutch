import { expect, test } from "bun:test";
import type { Media, Project } from "../src/lib/api";
import { newPicture, newPictureTrack } from "../src/editor/edit";
import { boundsOf, cutEdge, fillPart, isInside, snapMove, toCanvas, toLocal } from "../src/editor/place";
import { placeOf, still, type Natural } from "../src/editor/scene";
import { shaped, shapeOf, upright } from "../src/editor/upright";

const wide = { width: 1920, height: 1080, fps: 60, background: "#000000", blur: 0.5 };
const tall = { ...wide, width: 1080, height: 1920 };
const natural: Natural = { pixels: [1920, 1080] };
const clip = () => newPicture({ type: "media", media: "m" }, "clip", 0, 10);

test("a point goes to the picture and back", () => {
  const place = { x: 0.3, y: 0.6, width: 0.5, height: 0.4, turn: 0.7 };
  const [across, down] = toLocal(place, 0.42, 0.51, 16 / 9);
  const [x, y] = toCanvas(place, across, down, 16 / 9);
  expect(x).toBeCloseTo(0.42, 9);
  expect(y).toBeCloseTo(0.51, 9);
  expect(isInside(place, 0.3, 0.6, 16 / 9)).toBe(true);
  expect(isInside(place, 0.95, 0.1, 16 / 9)).toBe(false);
});

test("a picture snaps to the middle and to the edges", () => {
  const place = { x: 0.5, y: 0.5, width: 0.4, height: 0.4, turn: 0 };
  const near = { x: 0.01, y: 0.01 };
  expect(snapMove(place, 0.505, 0.33, 16 / 9, near)).toEqual({ x: 0.5, y: 0.33, lines: { x: [0.5], y: [] } });
  const edge = snapMove(place, 0.206, 0.794, 16 / 9, near);
  expect(edge.x).toBeCloseTo(0.2, 9);
  expect(edge.y).toBeCloseTo(0.8, 9);
  expect(edge.lines).toEqual({ x: [0], y: [1] });
});

test("a turned picture needs more room", () => {
  const box = boundsOf({ x: 0.5, y: 0.5, width: 0.5, height: 0.5, turn: Math.PI / 2 }, 2);
  expect(box.right - box.left).toBeCloseTo(0.25, 9);
  expect(box.bottom - box.top).toBeCloseTo(1, 9);
});

test("cutting an edge leaves the rest where it is", () => {
  const before = { ...clip(), scale: still(0.8), x: still(0.45) };
  for (const canvas of [wide, tall]) {
    const from = placeOf(before, 0, natural, canvas);
    const after = cutEdge(before, 0, natural, canvas, "left", -0.1);
    const to = placeOf(after, 0, natural, canvas);
    const aspect = canvas.width / canvas.height;
    expect(after.crop[0]).toBeGreaterThan(0);
    // The right side and the height do not move, the left one follows the hand.
    expect(to.x + to.width / 2).toBeCloseTo(from.x + from.width / 2, 6);
    expect(to.height).toBeCloseTo(from.height, 6);
    expect((to.x - to.width / 2 - (from.x - from.width / 2)) * aspect).toBeCloseTo(0.1, 6);
  }
});

test("a mirrored picture is cut on the side that is held", () => {
  const after = cutEdge({ ...clip(), flipX: true }, 0, natural, wide, "left", -0.2);
  expect(after.crop[0]).toBe(0);
  expect(after.crop[2]).toBeGreaterThan(0);
});

test("a part of the canvas is filled without distorting", () => {
  const part = { x: 0, y: 0.4, width: 1, height: 0.6 };
  const place = placeOf(fillPart(clip(), [1920, 1080], tall, part), 0, natural, tall);
  expect(place.width).toBeCloseTo(1, 6);
  expect(place.height).toBeCloseTo(0.6, 6);
  expect(place.y).toBeCloseTo(0.7, 6);
});

const media = new Map([["m", { id: "m", kind: "video", width: 1920, height: 1080 } as Media]]);
const project = (): Project => ({ version: 1, id: "p", name: "", clip: null, canvas: wide, pictures: [newPictureTrack([clip()])], sounds: [], media: [...media.values()], volume: 1, effects: [], markers: [], tempo: null });

test("a shape keeps the shorter side", () => {
  expect(shaped(wide, "9:16")).toMatchObject({ width: 1080, height: 1920 });
  expect(shaped(wide, "4:5")).toMatchObject({ width: 1080, height: 1350 });
  expect(shapeOf(shaped(tall, "1:1"))).toBe("1:1");
  expect(shapeOf({ ...wide, width: 1000 })).toBe("own");
});

test("vertical with the camera on top, also twice", () => {
  const once = upright(project(), "camera", media, [0.7, 0.6, 0, 0], "Camera");
  expect(once.canvas).toMatchObject({ width: 1080, height: 1920 });
  expect(once.pictures).toHaveLength(2);
  const [game] = once.pictures[0].clips;
  const [camera] = once.pictures[1].clips;
  expect(camera.link).toBe(game.link);
  const [below, above] = [game, camera].map((one) => placeOf(one, 0, natural, once.canvas));
  expect(above.width).toBeCloseTo(1, 6);
  expect(below.width).toBeCloseTo(1, 6);
  expect(above.y + above.height / 2).toBeCloseTo(below.y - below.height / 2, 6);
  expect(camera.crop[0]).toBeGreaterThanOrEqual(0.7);
  const twice = upright(once, "camera", media, [0, 0, 0.7, 0.6], "Camera");
  expect(twice.pictures).toHaveLength(2);
  expect(upright(once, "blur", media).pictures).toHaveLength(1);
});
