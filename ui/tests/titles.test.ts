import { expect, test } from "bun:test";
import { newPicture, newPictureTrack, newSoundTrack } from "../src/editor/edit";
import { FOOT, HEAD, laneAt, layLanes } from "../src/editor/lanes";
import { MOTIONS, framesOf, newText, restsAfter } from "../src/editor/text";

const named = (loops: boolean) => Object.keys(MOTIONS).find((name) => !!MOTIONS[name].loops === loops)!;
const title = (animation: string | null, length = 10) => newPicture(newText({ text: "Hello", animation }), "t", 0, length);

test("a still text is handed to the export once", () => {
  expect(framesOf(title(null), 60)).toEqual([0]);
  expect(framesOf(newPicture({ type: "solid", color: "#ffffff" }, "s", 0, 3), 60)).toEqual([]);
});

test("a moving text needs every frame until it rests, and one more for the rest", () => {
  const clip = title(named(false));
  const frames = framesOf(clip, 60);
  const rests = restsAfter(newText({ text: "Hello", animation: named(false) }));
  expect(rests).toBeGreaterThan(0);
  expect(frames).toEqual(Array.from({ length: Math.ceil(rests * 60) + 1 }, (_, at) => at));
});

test("a text that never rests gets 30 pictures a second, up to the end of the clip", () => {
  const frames = framesOf(title(named(true), 2), 60);
  expect(frames.length).toBe(60);
  expect(frames.slice(0, 3)).toEqual([0, 2, 4]);
  expect(frames.at(-1)).toBeLessThan(120);
});

const project = { pictures: [newPictureTrack([]), newPictureTrack([])], sounds: [newSoundTrack(0, []), newSoundTrack(1, [])] };

test("the lanes go from the top picture down to the main one, then to the sounds", () => {
  const { lanes, height } = layLanes(project, 400, false);
  expect(lanes.map((lane) => [lane.side, lane.index])).toEqual([["pictures", 1], ["pictures", 0], ["sounds", 0], ["sounds", 1]]);
  lanes.slice(1).forEach((lane, at) => expect(lane.y).toBeGreaterThanOrEqual(lanes[at].y + lanes[at].height));
  expect(lanes[0].y).toBe(HEAD);
  expect(height).toBe(lanes[3].y + lanes[3].height + FOOT);
});

test("a height belongs to the closest lane, and outside of all to a new track", () => {
  const { lanes } = layLanes(project, 400, false);
  expect(laneAt(lanes, 0)).toBe("above");
  expect(laneAt(lanes, 5000)).toBe("below");
  for (const lane of lanes) expect(laneAt(lanes, lane.y + lane.height / 2)).toBe(lane);
  expect(laneAt([], 10)).toBeNull();
});
