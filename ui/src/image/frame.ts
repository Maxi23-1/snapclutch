// What lies around the picture to make it look good: a coloured ground, round corners, a shadow and a title bar.

import type { Frame } from "./sheet";

type Pen = OffscreenCanvasRenderingContext2D | CanvasRenderingContext2D;

export interface Outer {
  /** The whole picture, and where the inner one lies in it. */
  width: number;
  height: number;
  x: number;
  y: number;
  bar: number;
}

export function outerOf(frame: Frame | null, width: number, height: number): Outer {
  if (!frame) return { width, height, x: 0, y: 0, bar: 0 };
  const longer = Math.max(width, height);
  const room = Math.round(frame.padding * longer);
  const bar = frame.bar === "none" ? 0 : Math.max(18, Math.round(longer * 0.026));
  let [w, h] = [width + room * 2, height + bar + room * 2];
  if (frame.ratio) {
    if (w / h < frame.ratio) w = Math.round(h * frame.ratio);
    else h = Math.round(w / frame.ratio);
  }
  return { width: w, height: h, x: Math.round((w - width) / 2), y: Math.round((h - height - bar) / 2) + bar, bar };
}

/** The pen starts at the corner of the inner picture. `scale` is only for the shadow, which does not follow the pen. */
export function drawFramed(pen: Pen, frame: Frame | null, width: number, height: number, scale: number, inner: () => void) {
  if (!frame) return inner();
  const outer = outerOf(frame, width, height);
  const { x, y, bar } = outer;
  pen.save();
  if (frame.colors.length === 1) pen.fillStyle = frame.colors[0];
  else {
    const turn = ((frame.angle - 90) * Math.PI) / 180;
    const [cx, cy] = [outer.width / 2 - x, outer.height / 2 - y];
    const reach = (Math.abs(Math.cos(turn)) * outer.width + Math.abs(Math.sin(turn)) * outer.height) / 2;
    const run = pen.createLinearGradient(cx - Math.cos(turn) * reach, cy - Math.sin(turn) * reach, cx + Math.cos(turn) * reach, cy + Math.sin(turn) * reach);
    frame.colors.forEach((color, at) => run.addColorStop(at / (frame.colors.length - 1), color));
    pen.fillStyle = run;
  }
  pen.fillRect(-x, -y, outer.width, outer.height);

  const longer = Math.max(width, height);
  const round = frame.corners * longer;
  const card = new Path2D();
  card.roundRect(0, -bar, width, height + bar, round);
  if (frame.shadow) {
    pen.save();
    pen.shadowColor = `rgb(0 0 0 / ${0.25 + frame.shadow * 0.4})`;
    pen.shadowBlur = longer * 0.055 * frame.shadow * scale;
    pen.shadowOffsetY = longer * 0.014 * frame.shadow * scale;
    pen.fillStyle = "#17181a";
    pen.fill(card);
    pen.restore();
  }
  pen.clip(card);
  if (bar) {
    pen.fillStyle = frame.bar === "light" ? "#eceef0" : "#24262a";
    pen.fillRect(0, -bar, width, bar + 0.5);
    ["#ff5f57", "#febc2e", "#28c840"].forEach((color, at) => {
      pen.fillStyle = color;
      pen.beginPath();
      pen.arc(bar * (0.62 + at * 0.62), -bar / 2, bar * 0.18, 0, 7);
      pen.fill();
    });
  }
  inner();
  pen.restore();
}
