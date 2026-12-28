// Takes the place of `ui/src/mock/scenes.ts` while the pictures are made: the same invented games, but drawn as small
// 3D worlds on the graphics card, each with a few numbers of its own on top. Nothing here comes from a real game.

import * as plain from "../../ui/src/mock/scenes";
import ball from "./scenes/ball.glsl?raw";
import blocks from "./scenes/blocks.glsl?raw";
import common from "./scenes/common.glsl?raw";
import desert from "./scenes/desert.glsl?raw";
import islands from "./scenes/islands.glsl?raw";
import marching from "./scenes/march.glsl?raw";
import race from "./scenes/race.glsl?raw";
import space from "./scenes/space.glsl?raw";
import winter from "./scenes/winter.glsl?raw";

export type SceneName = plain.SceneName;
type Pen = OffscreenCanvasRenderingContext2D;

export const { SCENES, drawIcon } = plain;

const WORLDS: Partial<Record<SceneName, string>> = {
  blocks: common + blocks,
  race: common + race + marching,
  shooter: common + desert + marching,
  jump: common + islands + marching,
  space: common + space + marching,
  ball: common + ball + marching,
  winter: common + winter + marching,
};

/** Drawn this much larger and then made smaller, for smooth edges. */
const finer = (w: number) => (w < 700 ? 2 : 1);

let canvas: OffscreenCanvas | undefined;
let gl: WebGL2RenderingContext;
const programs = new Map<SceneName, WebGLProgram>();

function programOf(scene: SceneName): WebGLProgram {
  const known = programs.get(scene);
  if (known) return known;
  const program = gl.createProgram()!;
  const parts = [
    [gl.VERTEX_SHADER, "#version 300 es\nvoid main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0, 1); }"],
    [gl.FRAGMENT_SHADER, WORLDS[scene]!],
  ] as const;
  for (const [kind, text] of parts) {
    const shader = gl.createShader(kind)!;
    gl.shaderSource(shader, text);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(`${scene}: ${gl.getShaderInfoLog(shader)}`);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(`${scene}: ${gl.getProgramInfoLog(program)}`);
  programs.set(scene, program);
  return program;
}

const luck = (seed: number, n: number) => {
  const x = Math.sin(seed * 127.1 + n * 311.7) * 43758.5453;
  return x - Math.floor(x);
};

export function draw(pen: Pen, scene: SceneName, seed: number, at: number, w: number, h: number) {
  if (!WORLDS[scene]) return plain.draw(pen, scene, seed, at, w, h);
  if (!canvas) {
    canvas = new OffscreenCanvas(16, 16);
    gl = canvas.getContext("webgl2", { antialias: false, alpha: false, preserveDrawingBuffer: true })!;
  }
  const by = finer(w);
  const [width, height] = [Math.round(w * by), Math.round(h * by)];
  if (canvas.width !== width || canvas.height !== height) [canvas.width, canvas.height] = [width, height];
  const program = programOf(scene);
  gl.useProgram(program);
  gl.viewport(0, 0, width, height);
  gl.uniform2f(gl.getUniformLocation(program, "size"), width, height);
  gl.uniform1f(gl.getUniformLocation(program, "time"), at + luck(seed, 1) * 20);
  gl.uniform1f(gl.getUniformLocation(program, "seed"), luck(seed, 2));
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  pen.save();
  pen.imageSmoothingQuality = "high";
  pen.drawImage(canvas, 0, 0, w, h);
  // Too small to read anything.
  if (h > 100) numbers(pen, scene, at, w, h, (n) => luck(seed, n));
  pen.restore();
}

/** What a game writes over its picture. */
function numbers(pen: Pen, scene: SceneName, at: number, w: number, h: number, r: (n: number) => number) {
  const u = h / 100;
  const text = (what: string, x: number, y: number, size: number, align: CanvasTextAlign = "left", weight = 700) => {
    pen.font = `${weight} ${size * u}px Bahnschrift, "Segoe UI", sans-serif`;
    pen.textAlign = align;
    pen.shadowColor = "rgb(0 0 0 / 0.55)";
    pen.shadowBlur = u;
    pen.fillStyle = "#fff";
    pen.fillText(what, x * u, y * u);
    pen.shadowBlur = 0;
  };
  const bar = (x: number, y: number, long: number, share: number, colour: string) => {
    pen.fillStyle = "rgb(0 0 0 / 0.45)";
    pen.fillRect(x * u, y * u, long * u, 1.6 * u);
    pen.fillStyle = colour;
    pen.fillRect(x * u, y * u, long * share * u, 1.6 * u);
  };
  const wide = w / u;
  if (scene === "race") {
    text(`${1 + Math.floor(r(7) * 3)}`, 6, 15, 11);
    text("/ 12", 13, 15, 5, "left", 500);
    text(`LAP ${1 + Math.floor(r(6) * 3)} OF 3`, 6, 21, 3.2, "left", 500);
    text(String(Math.round(236 + Math.sin(at) * 24)), 6, 92, 11);
    text("km/h", 26, 92, 4, "left", 500);
    bar(6, 95, 31, 0.7 + 0.2 * Math.sin(at * 2.3), "#ff3f86");
  } else if (scene === "shooter") {
    bar(6, 92, 26, 0.35 + r(8) * 0.6, "#f3eee2");
    text(`${Math.round(35 + r(8) * 60)}`, 6, 90, 5);
    text(`${24 - (Math.floor(at * 2.2) % 20)} / 96`, 32, 90, 5, "right", 500);
    text(`WAVE ${2 + Math.floor(r(9) * 7)}`, wide / 2, 9, 3.6, "center", 600);
    pen.strokeStyle = "rgb(140 255 225 / 0.95)";
    pen.lineWidth = Math.max(1, 0.35 * u);
    pen.beginPath();
    pen.arc(w / 2, h / 2, 2.2 * u, 0, 7);
    pen.stroke();
    pen.fillStyle = pen.strokeStyle;
    pen.fillRect(w / 2 - 0.2 * u, h / 2 - 0.2 * u, 0.4 * u, 0.4 * u);
  } else if (scene === "jump") {
    pen.fillStyle = "#ffc52e";
    pen.beginPath();
    pen.arc(8.5 * u, 10 * u, 2.6 * u, 0, 7);
    pen.fill();
    text(String(Math.floor(30 + r(4) * 60 + at * 1.5)), 13, 12.3, 6.4);
    text(`${Math.floor(at / 60)}:${String(Math.floor(at % 60)).padStart(2, "0")}`, wide - 6, 12.3, 6.4, "right");
  } else if (scene === "space") {
    pen.strokeStyle = "rgb(255 190 90 / 0.9)";
    pen.lineWidth = Math.max(1, 0.3 * u);
    const [x, y, s] = [w * 0.52 + Math.sin(at) * 2 * u, h * 0.36, 5 * u];
    for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
      pen.beginPath();
      pen.moveTo(x + a * s, y + b * s * 0.5);
      pen.lineTo(x + a * s, y + b * s);
      pen.lineTo(x + a * s * 0.5, y + b * s);
      pen.stroke();
    }
    text(`${(4.8 - (at % 30) * 0.1).toFixed(1)} km`, w / u * 0.52 + 7, 37, 2.8, "left", 500);
    text("SHIELD", 6, 89.5, 3, "left", 500);
    bar(6, 92, 26, 0.5 + r(5) * 0.45, "#66d1ff");
  } else if (scene === "ball") {
    const mid = wide / 2;
    pen.fillStyle = "rgb(8 12 26 / 0.8)";
    pen.fillRect((mid - 22) * u, 4 * u, 44 * u, 9 * u);
    pen.fillStyle = "#1c4fc4";
    pen.fillRect((mid - 22) * u, 4 * u, 12 * u, 9 * u);
    pen.fillStyle = "#e56a12";
    pen.fillRect((mid + 10) * u, 4 * u, 12 * u, 9 * u);
    text(String(Math.floor(r(5) * 4)), mid - 16, 11, 7, "center");
    text(String(1 + Math.floor(r(6) * 3)), mid + 16, 11, 7, "center");
    text(`${88 - Math.floor(r(3) * 50)}:${String(Math.floor(at + 11) % 60).padStart(2, "0")}`, mid, 10.7, 5.6, "center", 600);
  } else if (scene === "winter") {
    text("Day " + (3 + Math.floor(r(2) * 30)), 6, 11, 5, "left", 600);
    bar(6, 14, 22, 0.4 + r(9) * 0.55, "#ffb454");
  } else if (scene === "blocks") {
    text("Tideholm Castle", wide / 2, 10, 4.4, "center", 600);
    text(`Day ${12 + Math.floor(r(3) * 80)}`, wide / 2, 14.5, 3, "center", 500);
  }
}
