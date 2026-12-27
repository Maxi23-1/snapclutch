// Which times to write on a ruler, for the player and the editor.

const STEPS = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1200, 1800, 3600];

/** Seconds between two labels, so that they are at least `room` pixels apart. */
export function rulerStep(pixelsPerSecond: number, room = 72): number {
  return STEPS.find((step) => step * pixelsPerSecond >= room) ?? STEPS.at(-1)!;
}

/** The labelled times between `from` and `to`, neither of which is below 0. */
export function rulerTimes(from: number, to: number, step: number): number[] {
  const times: number[] = [];
  for (let n = Math.ceil(from / step - 1e-6); n * step <= to + 1e-6; n++) times.push(Math.round(Math.abs(n) * step * 1000) / 1000);
  return times;
}
