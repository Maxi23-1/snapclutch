/** Loudness from 0 to 1. The waveforms are made of the same numbers. */
export function loudness(role: string, seed: number, at: number): number {
  const wave = (speed: number, shift: number) => 0.5 + 0.5 * Math.sin(at * speed + seed * shift);
  if (role === "mic") return wave(0.9, 3) > 0.62 ? 0.25 + 0.55 * wave(11, 1) * wave(4.3, 2) : 0.015;
  if (role === "system") return 0.32 + 0.1 * wave(6.28, 0.4);
  if (role === "music") {
    const beat = ((at - 0.32) * 118) / 60;
    const hit = Math.max(0, 1 - (beat - Math.floor(beat)) * 3.2);
    return Math.min(1, (0.3 + 0.55 * hit) * (0.75 + 0.25 * wave(0.21, 1)));
  }
  const shot = Math.max(0, 1 - ((at * 1.3 + seed) % 2.1) * 1.6);
  return Math.min(1, 0.16 + 0.16 * wave(1.7, 2) + shot * 0.75 * wave(0.4, 5));
}
