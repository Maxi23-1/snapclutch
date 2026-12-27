// The values that the Rust side worked out, in `crates/montage/tests/data/preview.json`.
import { expect, test } from "bun:test";
import shared from "../../crates/montage/tests/data/preview.json";
import type { Animated, Ease, PictureClip, Project } from "../src/lib/api";
import { colorAt, eased, lengthOf, placeOf, shownAt, sourceFrame, sourceTime, valueAt } from "../src/editor/scene";

const near = (found: number, wanted: number, what: string) => expect(Math.abs(found - wanted), `${what}: ${found} instead of ${wanted}`).toBeLessThan(2e-5 * Math.max(1, Math.abs(wanted)));

test("eases", () => {
  for (const { ease, values } of shared.eases) for (const [t, value] of values) near(eased(ease as Ease, t), value, `${ease} at ${t}`);
});

test("values that move", () => {
  for (const { kind, animated, values } of shared.animated) {
    for (const [t, value] of values) near((kind === "color" ? colorAt : valueAt)(animated as Animated, t), value, `${kind} at ${t}`);
  }
});

test("places", () => {
  for (const { clip, source, canvas, at, place } of shared.places) {
    const found = placeOf(clip as unknown as PictureClip, at, { pixels: source as [number, number] }, { width: canvas[0], height: canvas[1] });
    for (const name of ["x", "y", "width", "height", "turn"] as const) near(found[name], place[name], name);
  }
});

test("moments in the source", () => {
  for (const { clip, duration, fps, values } of shared.sources) {
    for (const { at, time, frame } of values) {
      near(sourceTime(clip as unknown as PictureClip, at, duration), time, `time at ${at}`);
      expect(sourceFrame(clip as unknown as PictureClip, at, duration, fps)).toBe(frame);
    }
  }
});

test("what is shown, with transitions", () => {
  const project = shared.scene.project as unknown as Project;
  near(lengthOf(project), shared.scene.length, "length");
  for (const { at, shown } of shared.scene.moments) {
    const found = shownAt(project, at);
    expect(found.map((one) => one.clip.id), `at ${at}`).toEqual(shown.map((one) => one.clip));
    shown.forEach((wanted, index) => {
      const { at: local, transition } = found[index];
      near(local, wanted.at, `${wanted.clip} at ${at}`);
      expect(!!transition, `transition of ${wanted.clip} at ${at}`).toBe(!!wanted.transition);
      if (!transition || !wanted.transition) return;
      expect([transition.by.kind, transition.leaves, transition.before?.clip.id ?? null]).toEqual([wanted.transition.kind, wanted.transition.leaves, wanted.transition.before?.clip ?? null]);
      near(transition.progress, wanted.transition.progress, "progress");
      near(transition.since, wanted.transition.since, "since");
      if (transition.before) near(transition.before.at, wanted.transition.before!.at, "before");
    });
  }
});
