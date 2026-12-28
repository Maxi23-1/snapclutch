import { expect, test } from "bun:test";
import type { Project } from "../src/lib/api";
import * as edit from "../src/editor/edit";
import { valueAt } from "../src/editor/scene";

const seconds = (value: number) => expect.closeTo(value, 4) as unknown as number;
const DURATION = () => 60;

/** Two recordings one after the other, each a picture with a sound, a text over the second, and music. */
function project(): Project {
  const picture = (id: string, start: number, length: number, from = 10) => ({ ...edit.newPicture({ type: "media", media: "m" }, id, start, length, `l${id}`), id, from });
  const sound = (id: string, start: number, length: number, link: string | null, from = 10) => ({ ...edit.newSound("m.0", id, start, length, link), id, from });
  const text = { ...edit.newPicture({ type: "solid", color: "#ffffff" }, "t", 5, 2), id: "t" };
  return {
    version: 1, id: "p", name: "", clip: null, canvas: { width: 1920, height: 1080, fps: 60, background: "#000000", blur: 0.5 },
    pictures: [{ ...edit.newPictureTrack([picture("a", 0, 4), picture("b", 4, 4)]), id: "v1" }, { ...edit.newPictureTrack([text]), id: "v2" }],
    sounds: [{ ...edit.newSoundTrack(0, [sound("as", 0, 4, "la"), sound("bs", 4, 4, "lb")]), id: "s1" }, { ...edit.newSoundTrack(1, [sound("music", 0, 20, null, 0)]), id: "s2" }],
    media: [], volume: 1, effects: [], markers: [], tempo: null,
  };
}
const starts = (project: Project) => Object.fromEntries(edit.clipsOf(project).map((clip) => [clip.id, [seconds(clip.start), seconds(clip.length)]]));
const real = (project: Project) => Object.fromEntries(edit.clipsOf(project).map((clip) => [clip.id, [clip.start, clip.length]]));

test("a cut leaves two halves that show what was there before", () => {
  const before = project();
  const [first, second] = edit.splitAt(before.pictures[0].clips, 1.5);
  expect([first.start, first.length, first.from]).toEqual([0, 1.5, 10]);
  expect([second.start, second.length, second.from]).toEqual([1.5, 2.5, 11.5]);
  expect(second.id).not.toBe(first.id);
  expect(second.link).not.toBe(first.link);
  expect(before.pictures[0].clips.length).toBe(2);
});

test("halves of linked clips stay together", () => {
  const before = project();
  const links = new Map();
  const cut = edit.mapTracks(before, (track) => edit.withClips(track, (clips) => edit.splitAt(clips, 2, links)));
  const second = cut.pictures[0].clips[1];
  expect(edit.withLinked(cut, [second.id]).size).toBe(2);
  expect(edit.withLinked(cut, ["a"]).has(second.id)).toBe(false);
});

test("backwards, the first half shows the end of the recording", () => {
  const clip = { ...project().pictures[0].clips[0], reverse: true, speed: 2 };
  const [first, second] = edit.splitAt([clip], 1);
  expect(first.from).toBeCloseTo(16);
  expect(second.from).toBeCloseTo(10);
  expect(edit.sourceAt(first, 1)).toBeCloseTo(edit.sourceAt(second, 0));
});

test("a movement goes on over a cut", () => {
  const clip = { ...project().pictures[0].clips[0], x: { value: 0, keys: [{ at: 0, value: 0, ease: "linear" as const }, { at: 4, value: 1, ease: "linear" as const }] } };
  const [first, second] = edit.splitAt([clip], 1);
  expect(valueAt(first.x, 1)).toBeCloseTo(0.25);
  expect(valueAt(second.x, 0)).toBeCloseTo(0.25);
  expect(valueAt(second.x, 3)).toBeCloseTo(1);
});

test("trimming stops where the recording does", () => {
  const clip = project().pictures[0].clips[1];
  const longer = edit.trim(clip, -100, 100, 15);
  // It has 10 seconds before and 1 after, but the project begins 4 seconds earlier.
  expect([longer.start, longer.length, longer.from]).toEqual([0, seconds(9), 6]);
  const text = edit.trim(project().pictures[1].clips[0], 5, 500, 0);
  expect(text.length).toBeCloseTo(495);
});

test("taking a clip out closes the gap for what belongs to it", () => {
  const next = edit.remove(project(), new Set(["a", "as"]), true);
  // The text moves along and the music stays.
  expect(real(next)).toEqual({ b: [seconds(0), seconds(4)], bs: [seconds(0), seconds(4)], t: [seconds(1), seconds(2)], music: [0, 20] } as never);
  expect(real(edit.remove(project(), new Set(["a", "as"]), false)).b[0]).toBe(4);
});

test("what is pulled closer never lands on something else", () => {
  const [a, b] = project().pictures[0].clips;
  expect(edit.pull([a, { ...b, start: 6 }], 6, 5)[1].start).toBeCloseTo(4);
});

test("ripple trims move the rest", () => {
  const both = new Set(["a", "as"]);
  const end = edit.rippleTrim(project(), both, "end", -1, DURATION);
  expect(real(end.project)).toMatchObject({ a: [seconds(0), seconds(3)], b: [seconds(3), seconds(4)], bs: [seconds(3), seconds(4)], t: [seconds(4), seconds(2)] } as never);
  const start = edit.rippleTrim(project(), both, "start", 1, DURATION);
  expect(real(start.project)).toMatchObject({ a: [seconds(0), seconds(3)], b: [seconds(3), seconds(4)], music: [0, 20] } as never);
  expect(start.project.pictures[0].clips[0].from).toBeCloseTo(11);
  const longer = edit.rippleTrim(project(), both, "start", -2, DURATION);
  expect(real(longer.project)).toMatchObject({ a: [seconds(0), seconds(6)], b: [seconds(6), seconds(4)] } as never);
  expect(longer.project.pictures[0].clips[0].from).toBeCloseTo(8);
});

test("rolling moves only the cut", () => {
  const next = edit.roll(project(), new Set(["a", "as"]), new Set(["b", "bs"]), 1.25, DURATION);
  expect(real(next.project)).toMatchObject({ a: [0, seconds(5.25)], b: [seconds(5.25), seconds(2.75)], bs: [seconds(5.25), seconds(2.75)] } as never);
  expect(edit.roll(project(), new Set(["a"]), new Set(["b"]), 100, DURATION).by).toBeCloseTo(4 - edit.LEAST);
});

test("slipping keeps the place and changes the part", () => {
  const clip = project().pictures[0].clips[0];
  expect(edit.slip(clip, 3, 60)).toMatchObject({ start: 0, length: 4, from: 13 });
  expect(edit.slip(clip, -30, 60).from).toBe(0);
  expect(edit.slip(clip, 300, 60).from).toBe(56);
});

test("twice the speed takes half the time, and the rest moves up", () => {
  const next = edit.withSpeed(project(), new Set(["a", "as"]), () => 2);
  expect(real(next)).toMatchObject({ a: [0, seconds(2)], as: [0, seconds(2)], b: [seconds(2), seconds(4)], bs: [seconds(2), seconds(4)] } as never);
});

test("a picture never covers another one on its track", () => {
  const before = project();
  const moved = edit.mapClips(before, new Set(["b"]), (clip) => ({ ...clip, start: 2 }));
  const next = edit.settle(moved, new Set(["b"]), () => edit.newSoundTrack(3));
  expect(next.pictures.map((track) => track.clips.map((clip) => clip.id))).toEqual([["a"], ["t"], ["b"]]);
});

test("sounds that meet are blended, and unblended when they part", () => {
  const before = project();
  const moved = edit.mapClips(before, new Set(["bs"]), (clip) => ({ ...clip, start: 3 }));
  const next = edit.settle(moved, new Set(["bs"]), () => edit.newSoundTrack(3));
  expect(next.sounds[0].clips.map((clip) => [clip.fadeIn, clip.fadeOut])).toEqual([[0, 1], [1, 0]]);
  expect(edit.unblend(next.sounds[0].clips, new Set(["bs"])).map((clip) => [clip.fadeIn, clip.fadeOut])).toEqual([[0, 0], [0, 0]]);
});

test("changing the order of clips", () => {
  const next = edit.ordered(edit.reorder(project(), new Set(["b", "bs"]), "v1", 0.3));
  expect(real(next)).toMatchObject({ b: [seconds(0), seconds(4)], bs: [seconds(0), seconds(4)], a: [seconds(4), seconds(4)], as: [seconds(4), seconds(4)] } as never);
  expect(next.pictures[0].clips.map((clip) => clip.id)).toEqual(["b", "a"]);
  const back = edit.reorder(next, new Set(["b", "bs"]), "v1", 7.9);
  expect(real(back)).toMatchObject({ a: [seconds(0), seconds(4)], b: [seconds(4), seconds(4)] } as never);
});

test("pieces that were only cut apart become one again", () => {
  const { pictures, sounds } = project();
  for (const clips of [pictures[0].clips.slice(0, 1), sounds[0].clips.slice(0, 1)]) {
    const pieces = edit.splitAt<edit.AnyClip>(edit.splitAt<edit.AnyClip>(clips, 1), 2.5);
    expect(pieces.length).toBe(3);
    const joined = edit.join(pieces, new Set(pieces.map((clip) => clip.id)));
    expect(joined.length).toBe(1);
    expect(joined[0]).toMatchObject({ start: 0, length: seconds(4), from: 10 });
  }
  const apart = pictures[0].clips;
  expect(edit.join(apart, new Set(["a", "b"]))).toBe(apart);
});

test("untouched tracks stay the same objects", () => {
  const before = project();
  const next = edit.mapClips(before, new Set(["a"]), (clip) => ({ ...clip, name: "x" }));
  expect(next.pictures[1]).toBe(before.pictures[1]);
  expect(next.sounds[0]).toBe(before.sounds[0]);
  expect(edit.mapClips(before, new Set(["nobody"]), (clip) => clip)).toBe(before);
});

test("keys", () => {
  let line = edit.setValue({ value: 0.5, keys: [] }, 1, 0.7);
  expect(line).toEqual({ value: 0.7, keys: [] });
  line = edit.addKey(line, 1);
  line = edit.setValue(line, 2, 1);
  expect(line.keys.map((key) => [key.at, key.value])).toEqual([[1, 0.7], [2, 1]]);
  line = edit.setValue(line, 2.001, 0.9);
  expect(line.keys.length).toBe(2);
  line = edit.dropKey(edit.dropKey(line, 0), 0);
  expect(line).toEqual({ value: 0.9, keys: [] });
});

test("the nearest free place", () => {
  const { clips } = project().pictures[0];
  expect(edit.nearestFree(clips, 5, 2)).toBeCloseTo(8);
  expect(edit.nearestFree(clips, 9, 2)).toBe(9);
  expect(starts(project()).a).toBeDefined();
});
