// Draws and encodes what the `snap` protocol would serve, away from the page's own thread.

import { loudness } from "./loudness";
import { draw, drawIcon, type SceneName } from "./scenes";
import { webm, type Frame } from "./webm";

export type Order =
  | { type: "thumb"; scene: SceneName; seed: number; at: number; width: number; height: number }
  | { type: "strip"; scene: SceneName; seed: number; duration: number; count: number; height: number }
  | { type: "icon"; scene: SceneName }
  | { type: "video"; scene: SceneName; seed: number; duration: number }
  | { type: "sound"; seed: number; duration: number; role: string };

const canvas = (w: number, h: number) => {
  const made = new OffscreenCanvas(w, h);
  return { made, pen: made.getContext("2d", { alpha: false })! };
};

async function video(scene: SceneName, seed: number, duration: number): Promise<Blob> {
  const [w, h] = [640, 360];
  const { made, pen } = canvas(w, h);
  // Long recordings get few pictures, or making them would take as long as they are.
  const fps = Math.min(30, 600 / duration);
  const frames: Frame[] = [];
  const encoder = new VideoEncoder({
    output: (chunk) => {
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      frames.push({ at: Math.round(chunk.timestamp / 1000), key: chunk.type === "key", data });
    },
    error: (error) => console.error(error),
  });
  encoder.configure({ codec: "vp8", width: w, height: h, bitrate: 2_500_000, framerate: Math.max(1, fps), latencyMode: "realtime" });
  const count = Math.max(1, Math.round(duration * fps));
  for (let i = 0; i < count; i++) {
    const at = i / fps;
    draw(pen, scene, seed, at, w, h);
    const frame = new VideoFrame(made, { timestamp: Math.round(at * 1e6), duration: Math.round(1e6 / fps) });
    encoder.encode(frame, { keyFrame: i % Math.max(1, Math.round(Math.min(30, fps * 2))) === 0 });
    frame.close();
    while (encoder.encodeQueueSize > 12) await new Promise((done) => setTimeout(done, 1));
  }
  await encoder.flush();
  encoder.close();
  return webm(frames, w, h, duration);
}

function sound(seed: number, duration: number, role: string): Blob {
  const rate = 8000;
  const count = Math.floor(Math.min(duration, 90) * rate);
  const view = new DataView(new ArrayBuffer(44 + count * 2));
  const word = (at: number, text: string) => [...text].forEach((char, i) => view.setUint8(at + i, char.charCodeAt(0)));
  word(0, "RIFF");
  view.setUint32(4, 36 + count * 2, true);
  word(8, "WAVEfmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  word(36, "data");
  view.setUint32(40, count * 2, true);
  const pitch = { mic: 180, system: 220, app: 160 }[role] ?? 90;
  for (let i = 0; i < count; i++) {
    const at = i / rate;
    const value = loudness(role, seed, at) * (0.6 * Math.sin(at * 6.283 * pitch) + (role === "game" ? 0.4 * (Math.random() * 2 - 1) : 0));
    view.setInt16(44 + i * 2, value * 5000, true);
  }
  return new Blob([view.buffer], { type: "audio/wav" });
}

async function make(order: Order): Promise<Blob> {
  if (order.type === "video") return video(order.scene, order.seed, order.duration);
  if (order.type === "sound") return sound(order.seed, order.duration, order.role);
  if (order.type === "icon") {
    const { made, pen } = canvas(96, 96);
    drawIcon(pen, order.scene, 96);
    return made.convertToBlob({ type: "image/png" });
  }
  if (order.type === "thumb") {
    const { made, pen } = canvas(order.width, order.height);
    draw(pen, order.scene, order.seed, order.at, order.width, order.height);
    return made.convertToBlob({ type: "image/jpeg", quality: 0.88 });
  }
  const { count, height } = order;
  const width = Math.round((height * 16) / 9);
  const { made, pen } = canvas(width * count, height);
  for (let i = 0; i < count; i++) {
    pen.save();
    pen.translate(i * width, 0);
    draw(pen, order.scene, order.seed, ((i + 0.5) / count) * order.duration, width, height);
    pen.restore();
  }
  return made.convertToBlob({ type: "image/jpeg", quality: 0.8 });
}

onmessage = async ({ data: { id, order } }: MessageEvent<{ id: number; order: Order }>) => postMessage({ id, blob: await make(order) });
