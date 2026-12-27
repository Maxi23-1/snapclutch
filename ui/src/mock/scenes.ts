// Invented games, drawn in code, so that the interface can be judged with pictures in it. `at` is in
// seconds, and everything moves with it.

type Pen = OffscreenCanvasRenderingContext2D;
type Scene = (pen: Pen, w: number, h: number, at: number, random: (n: number) => number) => void;

const seeded = (seed: number) => (n: number) => {
  const x = Math.sin(seed * 127.1 + n * 311.7) * 43758.5453;
  return x - Math.floor(x);
};

function fill(pen: Pen, colour: string | CanvasGradient, points: [number, number][]) {
  pen.fillStyle = colour;
  pen.beginPath();
  points.forEach(([x, y], at) => (at ? pen.lineTo(x, y) : pen.moveTo(x, y)));
  pen.closePath();
  pen.fill();
}

function sky(pen: Pen, w: number, h: number, ...colours: string[]) {
  const gradient = pen.createLinearGradient(0, 0, 0, h);
  colours.forEach((colour, at) => gradient.addColorStop(at / (colours.length - 1), colour));
  pen.fillStyle = gradient;
  pen.fillRect(0, 0, w, h);
}

const tone = (hue: number, s: number, l: number, a = 1) => `hsl(${hue} ${s}% ${l}% / ${a})`;

/** Hills made of cubes, seen while walking. */
const blocks: Scene = (pen, w, h, at, r) => {
  const dusk = r(1) > 0.6;
  sky(pen, w, h * 0.62, ...(dusk ? ["#2b2a58", "#b5607a", "#ffb56b"] : ["#4d8fe0", "#9cc9f2", "#dff0fb"]));
  pen.fillStyle = dusk ? "#ffe2a0" : "#fff6cf";
  pen.fillRect(w * (0.2 + r(2) * 0.6), h * 0.12, h * 0.1, h * 0.1);
  pen.fillStyle = "rgb(255 255 255 / 0.75)";
  for (let i = 0; i < 6; i++) pen.fillRect(((r(i + 9) * 1.6 + at * 0.008) % 1.4) * w - w * 0.2, h * (0.08 + r(i + 20) * 0.2), w * (0.08 + r(i) * 0.1), h * 0.03);
  const height = (x: number, z: number) => Math.round(2.2 * Math.sin(x * 0.33 + r(3) * 9) + 1.8 * Math.cos(z * 0.41 + r(4) * 9) + 1.3 * Math.sin((x + z) * 0.19));
  const move = at * 1.4;
  const horizon = h * 0.44;
  for (let z = 22; z > 1.2; z--) {
    const near = z - (move % 1);
    const size = (h * 0.95) / near;
    const world = z + Math.floor(move);
    for (let x = -15; x <= 15; x++) {
      const left = w / 2 + (x - 0.5) * size;
      if (left > w || left + size < 0) continue;
      // Nothing tall right in front of the eyes.
      const level = Math.min(height(x, world), near < 5 ? 0 : 4);
      const water = level < -2;
      const top = horizon + (3.1 - Math.max(level, -2) * 0.72) * size * 0.62;
      const far = Math.min(1, near / 24);
      const kind = r(x * 31 + world * 17);
      const [hue, s, l] = water ? [212, 62, 46] : level > 2 ? [210, 8, 82] : level < -1 ? [46, 48, 68] : [96, 42, 40];
      const light = l + (kind - 0.5) * 6 + far * 22;
      const back = (h * 0.95) / (near + 1);
      const shift = w / 2 + (x - 0.5) * back;
      fill(pen, tone(hue, s * (1 - far * 0.6), light + 8), [
        [left, top], [left + size + 1, top], [shift + back + 1, horizon + (3.1 - Math.max(level, -2) * 0.72) * back * 0.62], [shift, horizon + (3.1 - Math.max(level, -2) * 0.72) * back * 0.62],
      ]);
      pen.fillStyle = tone(water ? 212 : level > 2 ? 210 : 28, water ? 60 : level > 2 ? 6 : 34 * (1 - far * 0.5), (water ? 38 : level > 2 ? 60 : 30) + far * 26 + (kind - 0.5) * 5);
      pen.fillRect(left, top, size + 1, size * 1.6);
      if (!water && level < 3 && kind > 0.94) {
        pen.fillStyle = tone(26, 36, 24 + far * 20);
        pen.fillRect(left + size * 0.36, top - size * 1.7, size * 0.28, size * 1.7);
        pen.fillStyle = tone(r(x + world) > 0.8 ? 335 : 112, 36, 30 + far * 26);
        pen.fillRect(left - size * 0.5, top - size * 3, size * 2, size * 1.4);
        pen.fillStyle = tone(112, 36, 36 + far * 26);
        pen.fillRect(left, top - size * 3.6, size, size * 0.7);
      }
    }
  }
  // What the player holds.
  const bob = Math.sin(at * 7) * h * 0.012;
  pen.save();
  pen.translate(w * 0.86, h * 1.02 + bob);
  pen.rotate(-0.55);
  const unit = h * 0.045;
  for (let i = 0; i < 9; i++) {
    pen.fillStyle = i < 2 ? "#5b3d22" : i === 2 ? "#8d9aa6" : i % 2 ? "#cfd8df" : "#aab6c0";
    pen.fillRect(i === 2 ? -unit * 1.5 : -unit / 2, -unit * (i + 1) * 1.2, i === 2 ? unit * 3 : unit, unit * 1.25);
  }
  pen.restore();
  const slot = h * 0.075;
  const bar = w / 2 - slot * 4.5;
  for (let i = 0; i < 9; i++) {
    pen.fillStyle = "rgb(10 10 12 / 0.6)";
    pen.fillRect(bar + i * slot + 1, h * 0.905, slot - 2, slot - 2);
    pen.fillStyle = tone(r(i) * 360, 45, 58);
    if (r(i + 3) > 0.25) pen.fillRect(bar + i * slot + slot * 0.28, h * 0.905 + slot * 0.26, slot * 0.44, slot * 0.44);
  }
  pen.strokeStyle = "#fff";
  pen.lineWidth = 2;
  pen.strokeRect(bar + 2 * slot, h * 0.903, slot, slot);
  for (let i = 0; i < 10; i++) {
    pen.fillStyle = i < 7 ? "#e5483d" : "#4a1d1b";
    pen.fillRect(bar + i * slot * 0.42, h * 0.868, slot * 0.3, slot * 0.28);
  }
};

/** A wet street at night. */
const race: Scene = (pen, w, h, at, r) => {
  const hue = 200 + r(1) * 130;
  sky(pen, w, h * 0.55, "#070817", tone(hue, 55, 16), tone(hue + 40, 70, 40));
  const horizon = h * 0.47;
  const bend = Math.sin(at * 0.5 + r(2) * 6) * w * 0.3;
  for (let i = 0; i < 34; i++) {
    const x = ((i / 34 + bend * 0.0004 + 1) % 1) * w * 1.1 - w * 0.05;
    const tall = h * (0.08 + r(i) * 0.28);
    pen.fillStyle = tone(hue, 35, 7 + r(i + 40) * 6);
    pen.fillRect(x, horizon - tall, w * 0.036, tall);
    for (let n = 0; n < 12; n++) {
      if (r(i * 13 + n) > 0.45) continue;
      pen.fillStyle = tone(r(i + n) > 0.5 ? 40 : hue + 30, 90, 66, 0.8);
      pen.fillRect(x + w * 0.004 + (n % 3) * w * 0.01, horizon - tall + 5 + Math.floor(n / 3) * h * 0.035, w * 0.004, h * 0.012);
    }
  }
  const road = (depth: number) => {
    const share = 1 / depth;
    return { x: w / 2 + bend * (1 - share) ** 2 * 1.2, y: horizon + (h - horizon) * share, half: w * 0.62 * share };
  };
  pen.fillStyle = "#0a0b12";
  pen.fillRect(0, horizon, w, h);
  for (let i = 60; i > 1; i--) {
    const [near, far] = [road(1 + (i - 1) * 0.22), road(1 + i * 0.22)];
    const stripe = Math.floor(i + at * 26) % 6;
    fill(pen, tone(hue, 22, stripe < 3 ? 15 : 13), [[near.x - near.half, near.y], [near.x + near.half, near.y], [far.x + far.half, far.y], [far.x - far.half, far.y]]);
    for (const side of [-1, 1]) {
      fill(pen, stripe < 3 ? tone(hue + 30, 100, 62) : "#f2f3f5", [
        [near.x + side * near.half, near.y], [near.x + side * near.half * 1.05, near.y], [far.x + side * far.half * 1.05, far.y], [far.x + side * far.half, far.y],
      ]);
    }
    if (stripe < 3) fill(pen, "rgb(255 255 255 / 0.75)", [[near.x - near.half * 0.012, near.y], [near.x + near.half * 0.012, near.y], [far.x + far.half * 0.012, far.y], [far.x - far.half * 0.012, far.y]]);
  }
  const car = (x: number, y: number, size: number, paint: string) => {
    pen.fillStyle = "rgb(0 0 0 / 0.55)";
    pen.fillRect(x - size * 0.56, y - size * 0.06, size * 1.12, size * 0.1);
    fill(pen, paint, [[x - size * 0.5, y], [x - size * 0.52, y - size * 0.26], [x - size * 0.34, y - size * 0.32], [x - size * 0.26, y - size * 0.52], [x + size * 0.26, y - size * 0.52], [x + size * 0.34, y - size * 0.32], [x + size * 0.52, y - size * 0.26], [x + size * 0.5, y]]);
    fill(pen, "#10131c", [[x - size * 0.29, y - size * 0.33], [x - size * 0.23, y - size * 0.48], [x + size * 0.23, y - size * 0.48], [x + size * 0.29, y - size * 0.33]]);
    pen.fillStyle = "#ff2b3d";
    pen.fillRect(x - size * 0.47, y - size * 0.22, size * 0.2, size * 0.055);
    pen.fillRect(x + size * 0.27, y - size * 0.22, size * 0.2, size * 0.055);
    pen.fillStyle = "#0c0c10";
    pen.fillRect(x - size * 0.46, y - size * 0.05, size * 0.16, size * 0.08);
    pen.fillRect(x + size * 0.3, y - size * 0.05, size * 0.16, size * 0.08);
  };
  const other = road(2.6 + Math.sin(at * 0.7) * 0.8);
  car(other.x - other.half * 0.4, other.y, other.half * 0.42, tone(hue + 170, 70, 52));
  car(w / 2 + Math.sin(at * 1.1) * w * 0.09, h * 0.93, w * 0.21, tone(r(5) * 360, 78, 54));
  pen.fillStyle = "#fff";
  pen.textAlign = "right";
  pen.font = `italic 800 ${h * 0.12}px "Segoe UI", sans-serif`;
  pen.fillText(String(Math.round(212 + Math.sin(at) * 34)), w * 0.94, h * 0.93);
  pen.font = `600 ${h * 0.034}px "Segoe UI", sans-serif`;
  pen.fillText("km/h", w * 0.94, h * 0.97);
  pen.textAlign = "left";
  pen.fillText(`LAP ${1 + Math.floor(r(6) * 3)}/3`, w * 0.04, h * 0.09);
  pen.font = `800 ${h * 0.085}px "Segoe UI", sans-serif`;
  pen.fillText(`${1 + Math.floor(r(7) * 4)}/12`, w * 0.04, h * 0.175);
};

/** An old town in the sun, over a pair of gloves. */
const shooter: Scene = (pen, w, h, at, r) => {
  sky(pen, w, h * 0.55, "#7fb4dd", "#dbe8ea");
  const turn = Math.sin(at * 0.6 + r(1) * 5) * w * 0.07;
  const vx = w * (0.4 + r(2) * 0.2) + turn;
  const vy = h * 0.47;
  const base = 30 + r(3) * 14;
  fill(pen, tone(base, 34, 62), [[0, h], [w, h], [vx + w * 0.07, vy + h * 0.06], [vx - w * 0.07, vy + h * 0.06]]);
  for (let i = 1; i < 9; i++) {
    const y = vy + h * 0.06 + (h * 0.5 * i * i) / 64;
    pen.fillStyle = tone(base, 28, 52, 0.45);
    pen.fillRect(0, y, w, 1.5);
  }
  for (const side of [-1, 1]) {
    for (let i = 0; i < 5; i++) {
      const [near, far] = [1 - i * 0.2, 0.8 - i * 0.2];
      const reach = side < 0 ? vx - w * 0.07 : w - vx - w * 0.07;
      const x = (share: number) => vx + side * (w * 0.07 + reach * share * share * 1.25);
      const up = (share: number) => vy - h * (0.12 + share * share * (0.55 + r(i + side * 7) * 0.4));
      const down = (share: number) => vy + h * 0.06 + h * 0.52 * share * share;
      fill(pen, tone(base + r(i + 5) * 10, 34 + r(i) * 14, (side < 0 ? 58 : 73) - i * 1.5), [[x(near), down(near)], [x(near), up(near)], [x(far), up(near) * 0.35 + up(far) * 0.65], [x(far), down(far)]]);
      const [a, b] = [near * 0.6 + far * 0.4, near * 0.35 + far * 0.65];
      fill(pen, r(i * 3 + side) > 0.5 ? "#2f4b52" : tone(base, 30, 26), [
        [x(a), (down(a) + up(a)) / 2], [x(a), up(a) * 0.72 + down(a) * 0.28], [x(b), up(b) * 0.72 + down(b) * 0.28], [x(b), (down(b) + up(b)) / 2],
      ]);
    }
  }
  fill(pen, tone(base, 30, 66), [[vx - w * 0.07, vy + h * 0.06], [vx - w * 0.07, vy - h * 0.14], [vx + w * 0.07, vy - h * 0.14], [vx + w * 0.07, vy + h * 0.06]]);
  pen.fillStyle = tone(base, 34, 22);
  pen.beginPath();
  pen.arc(vx, vy - h * 0.03, w * 0.026, Math.PI, 0);
  pen.rect(vx - w * 0.026, vy - h * 0.03, w * 0.052, h * 0.09);
  pen.fill();
  for (let i = 0; i < 3; i++) {
    const [x, size] = [w * (0.18 + r(i + 11) * 0.6) + turn, h * (0.09 + r(i + 14) * 0.1)];
    pen.fillStyle = "#7a5a35";
    pen.fillRect(x, h * 0.66 - size * 0.4, size, size);
    pen.fillStyle = "#93703f";
    pen.fillRect(x + size * 0.08, h * 0.66 - size * 0.32, size * 0.84, size * 0.84);
  }
  // Someone in the way.
  const enemy = vx + Math.sin(at * 1.7) * w * 0.09;
  pen.fillStyle = "#30353a";
  pen.fillRect(enemy - h * 0.018, vy - h * 0.02, h * 0.036, h * 0.075);
  pen.beginPath();
  pen.arc(enemy, vy - h * 0.034, h * 0.015, 0, 7);
  pen.fill();
  const kick = at % 0.9 < 0.35 ? Math.abs(Math.sin(at * 40)) : 0;
  pen.save();
  pen.translate(w * 0.62, h * (0.99 + kick * 0.012));
  if (kick > 0.5) {
    const flash = pen.createRadialGradient(-w * 0.075, -h * 0.29, 0, -w * 0.075, -h * 0.29, h * 0.13);
    flash.addColorStop(0, "rgb(255 236 170 / 0.95)");
    flash.addColorStop(1, "rgb(255 170 60 / 0)");
    pen.fillStyle = flash;
    pen.fillRect(-w * 0.2, -h * 0.5, w * 0.3, h * 0.4);
  }
  fill(pen, "#23272b", [[-w * 0.084, -h * 0.29], [-w * 0.066, -h * 0.3], [w * 0.06, -h * 0.17], [w * 0.2, h * 0.05], [w * 0.02, h * 0.05]]);
  fill(pen, "#3a4047", [[-w * 0.066, -h * 0.3], [w * 0.06, -h * 0.17], [w * 0.2, h * 0.05], [w * 0.13, h * 0.05], [w * 0.02, -h * 0.16]]);
  fill(pen, "#53402c", [[w * 0.0, -h * 0.13], [w * 0.05, -h * 0.17], [w * 0.13, h * 0.05], [w * 0.0, h * 0.05]]);
  pen.restore();
  pen.strokeStyle = "#8dffb0";
  pen.lineWidth = Math.max(1, h / 300);
  const gap = h * (0.012 + kick * 0.012);
  pen.beginPath();
  for (const [dx, dy] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
    pen.moveTo(w / 2 + dx * gap, h / 2 + dy * gap);
    pen.lineTo(w / 2 + dx * (gap + h * 0.02), h / 2 + dy * (gap + h * 0.02));
  }
  pen.stroke();
  pen.font = `700 ${h * 0.05}px "Segoe UI", sans-serif`;
  pen.fillStyle = "rgb(0 0 0 / 0.4)";
  pen.fillRect(w * 0.03, h * 0.89, w * 0.13, h * 0.075);
  pen.fillRect(w * 0.84, h * 0.89, w * 0.13, h * 0.075);
  pen.fillStyle = "#f4f1e6";
  pen.textAlign = "left";
  pen.fillText(`+ ${Math.round(40 + r(8) * 60)}`, w * 0.045, h * 0.947);
  pen.fillText(`${30 - Math.floor((at * 6) % 28)} / 90`, w * 0.855, h * 0.947);
};

/** A small figure on floating islands. */
const jump: Scene = (pen, w, h, at, r) => {
  const hue = 190 + r(1) * 120;
  sky(pen, w, h, tone(hue, 62, 66), tone(hue + 40, 78, 80), tone(hue + 80, 86, 84));
  const move = at * w * 0.12;
  for (let layer = 0; layer < 3; layer++) {
    pen.fillStyle = tone(hue + layer * 12, 36, 68 - layer * 13);
    pen.beginPath();
    pen.moveTo(0, h);
    for (let x = 0; x <= w; x += w / 60) {
      const place = (x + move * (0.15 + layer * 0.2)) / w;
      pen.lineTo(x, h * (0.56 + layer * 0.1) - Math.sin(place * (5 + layer * 2) + r(layer) * 9) * h * 0.09 - Math.sin(place * 13 + layer) * h * 0.028);
    }
    pen.lineTo(w, h);
    pen.fill();
  }
  const ground = (n: number) => h * (0.66 + Math.sin(n * 2.3 + r(4) * 8) * 0.13);
  const wide = w * 0.24;
  for (let n = Math.floor(move / (wide * 1.35)) - 1; n < move / (wide * 1.35) + 5; n++) {
    const x = n * wide * 1.35 - move;
    const y = ground(n);
    fill(pen, tone(24, 38, 34), [[x + wide * 0.04, y], [x + wide * 0.96, y], [x + wide * 0.74, y + h * 0.17], [x + wide * 0.5, y + h * 0.24], [x + wide * 0.22, y + h * 0.15]]);
    pen.fillStyle = tone(hue > 260 ? 160 : 128, 52, 46);
    pen.beginPath();
    pen.roundRect(x, y - h * 0.026, wide, h * 0.05, h * 0.025);
    pen.fill();
    for (let i = 0; i < 3; i++) {
      pen.fillStyle = "#ffd23f";
      pen.beginPath();
      pen.ellipse(x + wide * (0.25 + i * 0.25), y - h * 0.12 - Math.sin(at * 3 + i) * h * 0.012, h * 0.022 * Math.abs(Math.cos(at * 3 + i)) + 1, h * 0.022, 0, 0, 7);
      pen.fill();
    }
  }
  const hero = move + w * 0.36;
  const n = Math.floor(hero / (wide * 1.35));
  const part = hero / (wide * 1.35) - n;
  const lift = Math.sin(Math.min(1, Math.max(0, (part - 0.45) / 0.55)) * Math.PI) * h * 0.2;
  const y = ground(n) + (ground(n + 1) - ground(n)) * Math.max(0, (part - 0.55) / 0.45) - h * 0.026 - lift;
  const [x, size] = [w * 0.36, h * 0.12];
  pen.fillStyle = "#e6503c";
  fill(pen, "#e6503c", [[x - size * 0.2, y - size * 0.75], [x - size * (0.9 + Math.sin(at * 9) * 0.1), y - size * 0.5], [x - size * 0.7, y - size * 0.25], [x - size * 0.1, y - size * 0.5]]);
  pen.fillStyle = "#27304f";
  pen.beginPath();
  pen.roundRect(x - size * 0.28, y - size * 0.72, size * 0.56, size * 0.6, size * 0.2);
  pen.fill();
  pen.fillStyle = "#ffe0bd";
  pen.beginPath();
  pen.arc(x + size * 0.04, y - size * 0.92, size * 0.3, 0, 7);
  pen.fill();
  pen.fillStyle = "#27304f";
  pen.beginPath();
  pen.arc(x + size * 0.16, y - size * 0.93, size * 0.045, 0, 7);
  pen.fill();
  const step = lift ? 0.6 : Math.sin(at * 16);
  pen.fillRect(x - size * 0.2 + step * size * 0.12, y - size * 0.16, size * 0.14, size * 0.17);
  pen.fillRect(x + size * 0.08 - step * size * 0.12, y - size * 0.16, size * 0.14, size * 0.17);
  pen.fillStyle = "rgb(255 255 255 / 0.95)";
  pen.font = `800 ${h * 0.065}px "Segoe UI", sans-serif`;
  pen.textAlign = "left";
  pen.fillText(`${Math.floor(20 + at * 1.7)}`, w * 0.09, h * 0.115);
  pen.fillStyle = "#ffd23f";
  pen.beginPath();
  pen.arc(w * 0.06, h * 0.092, h * 0.028, 0, 7);
  pen.fill();
};

/** A ship, a planet and too many rocks. */
const space: Scene = (pen, w, h, at, r) => {
  const hue = r(1) * 360;
  sky(pen, w, h, "#04050d", tone(hue, 45, 11), "#050611");
  for (let i = 0; i < 160; i++) {
    const depth = 0.3 + r(i) * 0.7;
    pen.fillStyle = `rgb(255 255 255 / ${0.25 + r(i + 200) * 0.7})`;
    pen.fillRect((r(i + 300) * w * 1.3 - at * 9 * depth + w * 4) % w, r(i + 600) * h, depth * h * 0.006, depth * h * 0.006);
  }
  const [px, py, size] = [w * (0.62 + r(2) * 0.2), h * (0.3 + r(3) * 0.15), h * (0.26 + r(4) * 0.16)];
  const planet = pen.createRadialGradient(px - size * 0.4, py - size * 0.45, size * 0.1, px, py, size);
  planet.addColorStop(0, tone(hue + 40, 72, 74));
  planet.addColorStop(0.55, tone(hue + 15, 58, 44));
  planet.addColorStop(1, tone(hue - 10, 60, 9));
  pen.fillStyle = planet;
  pen.beginPath();
  pen.arc(px, py, size, 0, 7);
  pen.fill();
  pen.strokeStyle = tone(hue + 60, 60, 76, 0.6);
  pen.lineWidth = size * 0.07;
  pen.beginPath();
  pen.ellipse(px, py, size * 1.6, size * 0.34, -0.3, 0.2, Math.PI - 0.2);
  pen.stroke();
  for (let i = 0; i < 9; i++) {
    const near = (r(i + 30) + at * 0.09) % 1;
    const [x, y, big] = [w / 2 + (r(i + 40) - 0.5) * w * 1.6 * near, h * 0.45 + (r(i + 50) - 0.5) * h * 1.5 * near, h * 0.1 * near * (0.5 + r(i))];
    const edge = Array.from({ length: 8 }, (_, n): [number, number] => {
      const angle = (n / 8) * 6.283 + at * 0.4;
      const reach = big * (0.75 + r(i * 8 + n) * 0.45);
      return [x + Math.cos(angle) * reach, y + Math.sin(angle) * reach];
    });
    fill(pen, tone(26, 12, 24 + near * 18), edge);
  }
  const [x, y, s] = [w * 0.45 + Math.sin(at * 0.9) * w * 0.08, h * 0.72 + Math.cos(at * 1.2) * h * 0.04, h * 0.2];
  if (at % 1.1 < 0.5) {
    for (const side of [-1, 1]) {
      pen.strokeStyle = tone(hue + 180, 100, 72);
      pen.lineWidth = h * 0.008;
      const reach = (at % 1.1) * 1.7;
      pen.beginPath();
      pen.moveTo(x + side * s * 0.8 * (1 - reach), y - s * 0.1 + (h * 0.42 - y) * reach);
      pen.lineTo(x + side * s * 0.8 * (1 - reach) * 0.8, y - s * 0.1 + (h * 0.42 - y) * (reach + 0.12));
      pen.stroke();
    }
  }
  fill(pen, "#8b95a5", [[x, y - s * 0.5], [x + s * 0.2, y + s * 0.1], [x + s, y + s * 0.3], [x + s * 0.95, y + s * 0.4], [x, y + s * 0.3], [x - s * 0.95, y + s * 0.4], [x - s, y + s * 0.3], [x - s * 0.2, y + s * 0.1]]);
  fill(pen, "#c9d1dc", [[x, y - s * 0.5], [x + s * 0.2, y + s * 0.1], [x, y + s * 0.2]]);
  for (const side of [-1, 1]) {
    pen.fillStyle = tone(hue + 180, 100, 76);
    pen.beginPath();
    pen.ellipse(x + side * s * 0.16, y + s * 0.34, s * 0.08, s * (0.1 + Math.abs(Math.sin(at * 23)) * 0.1), 0, 0, 7);
    pen.fill();
  }
  pen.strokeStyle = tone(hue + 180, 80, 74, 0.8);
  pen.lineWidth = Math.max(1, h / 320);
  pen.strokeRect(w * 0.47, h * 0.37, h * 0.1, h * 0.1);
  pen.fillStyle = pen.strokeStyle;
  for (let i = 0; i < 12; i++) if (i < 9) pen.fillRect(w * 0.04 + i * h * 0.024, h * 0.92, h * 0.016, h * 0.03);
};

/** Cars play ball under floodlights. */
const ball: Scene = (pen, w, h, at, r) => {
  sky(pen, w, h * 0.45, "#0c1330", "#26407e");
  const horizon = h * 0.36;
  pen.fillStyle = "#1a2550";
  pen.fillRect(0, horizon - h * 0.12, w, h * 0.12);
  for (let i = 0; i < 420; i++) {
    pen.fillStyle = tone(r(i) > 0.5 ? 28 : 212, 75, 40 + r(i + 7) * 30, 0.75);
    pen.fillRect(r(i + 500) * w, horizon - h * 0.115 + r(i + 900) * h * 0.095, w * 0.004, h * 0.007);
  }
  for (let i = 0; i < 5; i++) {
    const glow = pen.createRadialGradient(w * (0.1 + i * 0.2), h * 0.09, 0, w * (0.1 + i * 0.2), h * 0.09, h * 0.14);
    glow.addColorStop(0, "rgb(235 244 255 / 0.95)");
    glow.addColorStop(0.15, "rgb(200 220 255 / 0.4)");
    glow.addColorStop(1, "rgb(200 220 255 / 0)");
    pen.fillStyle = glow;
    pen.fillRect(0, 0, w, h * 0.3);
  }
  for (let i = 0; i < 12; i++) {
    const [y1, y2] = [horizon + (h - horizon) * (i / 12) ** 1.8, horizon + (h - horizon) * ((i + 1) / 12) ** 1.8];
    pen.fillStyle = i % 2 ? "#2c7a3f" : "#33894a";
    pen.fillRect(0, y1, w, y2 - y1 + 1);
  }
  const side = r(2) > 0.5 ? 1 : -1;
  pen.strokeStyle = "rgb(255 255 255 / 0.8)";
  pen.lineWidth = h * 0.007;
  pen.beginPath();
  pen.moveTo(w * 0.5, horizon);
  pen.lineTo(w * (0.5 - side * 0.18), h);
  pen.stroke();
  pen.beginPath();
  pen.ellipse(w * (0.5 - side * 0.05), h * 0.56, w * 0.2, h * 0.075, 0, 0, 7);
  pen.stroke();
  pen.strokeStyle = side > 0 ? "#ff9a3d" : "#5aa7ff";
  pen.lineWidth = h * 0.012;
  pen.strokeRect(w * 0.5 + side * w * 0.12 - w * 0.09, horizon - h * 0.075, w * 0.18, h * 0.1);
  const phase = (at * 0.55 + r(3)) % 1;
  const [bx, by] = [w * (0.3 + phase * 0.4), h * (0.62 - Math.abs(Math.sin(phase * 6.283)) * 0.34)];
  const size = h * (0.1 - phase * 0.03);
  pen.fillStyle = "rgb(0 0 0 / 0.35)";
  pen.beginPath();
  pen.ellipse(bx, h * 0.68, size, size * 0.25, 0, 0, 7);
  pen.fill();
  const shine = pen.createRadialGradient(bx - size * 0.4, by - size * 0.4, size * 0.1, bx, by, size);
  shine.addColorStop(0, "#ffffff");
  shine.addColorStop(1, "#7d8796");
  pen.fillStyle = shine;
  pen.beginPath();
  pen.arc(bx, by, size, 0, 7);
  pen.fill();
  pen.strokeStyle = "rgb(60 68 80 / 0.7)";
  pen.lineWidth = size * 0.05;
  for (let i = 0; i < 3; i++) {
    pen.beginPath();
    pen.ellipse(bx, by, size, size * Math.abs(Math.cos(at * 2 + i * 1.05)), (i * Math.PI) / 3, 0, 7);
    pen.stroke();
  }
  const car = (x: number, y: number, s: number, paint: string, facing: number) => {
    pen.save();
    pen.translate(x, y);
    pen.scale(facing, 1);
    pen.fillStyle = "rgb(0 0 0 / 0.35)";
    pen.fillRect(-s * 0.6, -s * 0.02, s * 1.2, s * 0.08);
    fill(pen, "rgb(255 170 60 / 0.85)", [[-s * 0.55, -s * 0.2], [-s * (0.9 + Math.abs(Math.sin(at * 30)) * 0.3), -s * 0.14], [-s * 0.55, -s * 0.08]]);
    fill(pen, paint, [[-s * 0.58, -s * 0.08], [-s * 0.55, -s * 0.3], [-s * 0.25, -s * 0.34], [-s * 0.1, -s * 0.5], [s * 0.2, -s * 0.5], [s * 0.34, -s * 0.3], [s * 0.6, -s * 0.22], [s * 0.6, -s * 0.08]]);
    fill(pen, "#18202e", [[-s * 0.17, -s * 0.34], [-s * 0.07, -s * 0.46], [s * 0.17, -s * 0.46], [s * 0.27, -s * 0.31]]);
    pen.fillStyle = "#101318";
    for (const wheel of [-0.34, 0.36]) {
      pen.beginPath();
      pen.arc(s * wheel, -s * 0.07, s * 0.12, 0, 7);
      pen.fill();
    }
    pen.restore();
  };
  car(w * (0.72 - phase * 0.12), h * 0.71, h * 0.2, "#3c86f0", -1);
  car(w * (0.14 + phase * 0.42), h * 0.9, h * 0.32, "#f0852c", 1);
  pen.textAlign = "center";
  pen.font = `800 ${h * 0.065}px "Segoe UI", sans-serif`;
  for (const [x, colour, score] of [[0.41, "#2f6fd6", 1 + Math.floor(r(5) * 4)], [0.59, "#d96f1b", 1 + Math.floor(r(6) * 4)]] as const) {
    pen.fillStyle = colour;
    pen.fillRect(w * x - w * 0.035, h * 0.03, w * 0.07, h * 0.09);
    pen.fillStyle = "#fff";
    pen.fillText(String(score), w * x, h * 0.098);
  }
  pen.fillStyle = "rgb(8 12 26 / 0.85)";
  pen.fillRect(w * 0.445, h * 0.03, w * 0.11, h * 0.09);
  pen.fillStyle = "#fff";
  const left = Math.max(0, 74 - Math.floor(at));
  pen.fillText(`${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`, w * 0.5, h * 0.098);
};

/** Snow, pines and a long way to go. */
const winter: Scene = (pen, w, h, at, r) => {
  const night = r(1) > 0.55;
  sky(pen, w, h * 0.7, ...(night ? ["#0a1630", "#1f4a6b", "#7fb7b2"] : ["#7d9dbc", "#c8d5df", "#f4dfcf"]));
  if (night) {
    for (let i = 0; i < 4; i++) {
      pen.fillStyle = `rgb(110 240 180 / ${0.1 + i * 0.03})`;
      pen.beginPath();
      pen.moveTo(0, h * 0.3);
      for (let x = 0; x <= w; x += w / 40) pen.lineTo(x, h * (0.12 + i * 0.03) + Math.sin(x / w * 7 + at * 0.4 + i) * h * 0.05);
      for (let x = w; x >= 0; x -= w / 40) pen.lineTo(x, h * (0.27 + i * 0.03) + Math.sin(x / w * 5 + at * 0.3 + i) * h * 0.05);
      pen.fill();
    }
  }
  for (let layer = 0; layer < 3; layer++) {
    const y = h * (0.5 + layer * 0.09);
    for (let i = 0; i < 6; i++) {
      const x = ((r(i + layer * 10) + i * 0.2 - at * 0.004 * (layer + 1) + 2) % 1.3) * w - w * 0.15;
      const [wide, tall] = [w * (0.16 + r(i + 5) * 0.13), h * (0.36 - layer * 0.1) * (0.6 + r(i + 8) * 0.5)];
      const l = (night ? 20 : 60) - layer * 7;
      fill(pen, tone(212, 24, l), [[x - wide, y], [x, y - tall], [x + wide, y]]);
      fill(pen, tone(206, 28, l + (night ? 34 : 32)), [[x, y - tall], [x + wide * 0.36, y - tall * 0.64], [x + wide * 0.1, y - tall * 0.7], [x - wide * 0.08, y - tall * 0.56], [x - wide * 0.3, y - tall * 0.7]]);
    }
  }
  const snow = pen.createLinearGradient(0, h * 0.64, 0, h);
  snow.addColorStop(0, night ? "#5f8196" : "#dfe8ee");
  snow.addColorStop(1, night ? "#a9c4d0" : "#ffffff");
  pen.fillStyle = snow;
  pen.beginPath();
  pen.moveTo(0, h * 0.7);
  pen.quadraticCurveTo(w * 0.4, h * 0.6, w, h * 0.7);
  pen.lineTo(w, h);
  pen.lineTo(0, h);
  pen.fill();
  for (let i = 0; i < 26; i++) {
    const depth = i / 26;
    const x = ((r(i + 60) - at * 0.02 * (0.4 + depth) + 3) % 1.2) * w - w * 0.1;
    if (Math.abs(x - w / 2) < w * 0.12 * (0.4 + depth)) continue;
    const [y, s] = [h * (0.67 + depth * 0.24), h * (0.07 + depth * 0.3)];
    for (let n = 0; n < 3; n++) {
      fill(pen, tone(night ? 190 : 165, 26, (night ? 12 : 24) + n * 4), [[x - s * (0.36 - n * 0.09), y - s * n * 0.3], [x, y - s * (0.55 + n * 0.32)], [x + s * (0.36 - n * 0.09), y - s * n * 0.3]]);
      fill(pen, night ? "#8fb3c2" : "#f4f9fc", [[x - s * 0.1, y - s * (0.4 + n * 0.32)], [x, y - s * (0.55 + n * 0.32)], [x + s * 0.12, y - s * (0.38 + n * 0.32)]]);
    }
  }
  const [x, y, s] = [w / 2 + Math.sin(at * 0.6) * w * 0.02, h * 0.9, h * 0.25];
  const stride = Math.sin(at * 6) * s * 0.1;
  fill(pen, "#3b2a24", [[x - s * 0.12, y - s * 0.3], [x - s * 0.13 + stride, y], [x - s * 0.02 + stride, y], [x, y - s * 0.3], [x + s * 0.02 - stride, y], [x + s * 0.13 - stride, y], [x + s * 0.12, y - s * 0.3]]);
  fill(pen, "#a8382e", [[x - s * 0.15, y - s * 0.82], [x + s * 0.15, y - s * 0.82], [x + s * (0.24 + Math.sin(at * 3) * 0.03), y - s * 0.22], [x - s * 0.22, y - s * 0.22]]);
  pen.fillStyle = "#4a3a30";
  pen.beginPath();
  pen.arc(x, y - s * 0.9, s * 0.11, 0, 7);
  pen.fill();
  pen.fillStyle = "rgb(255 255 255 / 0.85)";
  for (let i = 0; i < 90; i++) {
    const size = h * (0.002 + r(i + 70) * 0.006);
    pen.fillRect(((r(i + 80) + at * 0.05 + Math.sin(at + i) * 0.01) % 1) * w, ((r(i + 90) + at * (0.09 + r(i) * 0.12)) % 1) * h, size, size);
  }
  pen.fillStyle = "rgb(0 0 0 / 0.35)";
  pen.fillRect(w * 0.34, h * 0.045, w * 0.32, h * 0.012);
  pen.fillStyle = "#f1e9da";
  pen.fillRect(w * 0.34, h * 0.045, w * 0.32 * (0.5 + r(9) * 0.5), h * 0.012);
};

/** The screen without a game: a few windows. */
const desk: Scene = (pen, w, h, at, r) => {
  sky(pen, w, h, "#24405c", "#5e7f93", "#d8b79a");
  const windows: [number, number, number, number, string][] = [[0.06, 0.09, 0.55, 0.66, "#1d2024"], [0.42, 0.24, 0.5, 0.6, "#f3f4f5"]];
  for (const [x, y, wide, tall, ground] of windows) {
    pen.fillStyle = "rgb(0 0 0 / 0.3)";
    pen.fillRect(w * x + 6, h * y + 8, w * wide, h * tall);
    pen.fillStyle = ground;
    pen.fillRect(w * x, h * y, w * wide, h * tall);
    pen.fillStyle = ground === "#1d2024" ? "#2c3036" : "#dfe2e5";
    pen.fillRect(w * x, h * y, w * wide, h * 0.055);
    for (let i = 0; i < 13; i++) {
      pen.fillStyle = tone(ground === "#1d2024" ? r(i) * 360 : 210, ground === "#1d2024" ? 45 : 8, ground === "#1d2024" ? 62 : 55);
      const long = i > 11 ? (at * 0.4) % 1 : 1;
      pen.fillRect(w * (x + 0.03 + r(i + 3) * 0.04), h * (y + 0.1 + i * 0.038), w * wide * (0.25 + r(i + 20) * 0.55) * long, h * 0.013);
    }
  }
  pen.fillStyle = "rgb(16 20 26 / 0.85)";
  pen.fillRect(0, h * 0.94, w, h * 0.06);
  for (let i = 0; i < 7; i++) {
    pen.fillStyle = tone(r(i + 2) * 360, 55, 60);
    pen.fillRect(w * 0.42 + i * h * 0.055, h * 0.953, h * 0.034, h * 0.034);
  }
};

export const SCENES = { blocks, race, shooter, jump, space, ball, winter, desk };
export type SceneName = keyof typeof SCENES;

export function draw(pen: Pen, scene: SceneName, seed: number, at: number, w: number, h: number) {
  pen.save();
  pen.beginPath();
  pen.rect(0, 0, w, h);
  pen.clip();
  SCENES[scene](pen, w, h, at + (seed % 97) * 1.7, seeded(seed));
  pen.restore();
}

/** A sign for the game, not a scene of it. */
export function drawIcon(pen: Pen, scene: SceneName, size: number) {
  const [ground, sign] = (
    {
      blocks: ["#4f8a3a", "#7a5230"],
      race: ["#2a1450", "#ff4fa3"],
      shooter: ["#c9a066", "#26323a"],
      jump: ["#7cc7f0", "#e6503c"],
      space: ["#0d1230", "#9fd2ff"],
      ball: ["#1c3f8f", "#f3f6fb"],
      winter: ["#3f6e86", "#f4f9fc"],
      desk: ["#3b4148", "#aab4be"],
    } as const
  )[scene];
  pen.fillStyle = ground;
  pen.fillRect(0, 0, size, size);
  pen.fillStyle = sign;
  pen.strokeStyle = sign;
  pen.lineWidth = size * 0.09;
  const s = size / 100;
  const shape = new Path2D(
    {
      blocks: "M0 46h26V34h28v12h22v14h24v40H0z",
      race: "M42 14h16l26 72H62l-6-20H44l-6 20H16z",
      shooter: "M44 12h12v22H44zM44 66h12v22H44zM12 44h22v12H12zM66 44h22v12H66z",
      jump: "M18 74h64v10H18zM50 18l22 40H28z",
      space: "M50 12l12 42 26 18-26-4-12 20-12-20-26 4 26-18z",
      ball: "M50 18a32 32 0 1 0 .1 0z",
      winter: "M50 12l24 34H62l20 28H56v14H44V74H18l20-28H26z",
      desk: "M16 22h68v46H16zM38 74h24v8H38z",
    }[scene],
  );
  pen.scale(s, s);
  pen.fill(shape);
}
