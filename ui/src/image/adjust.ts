// Changes the light, the colours and the sharpness of a picture on the graphics card. Filters of the 2D canvas
// would be shorter, but the web views of macOS and Linux do not have them.

import type { Adjust } from "./sheet";

const VERTEX = `#version 300 es
out vec2 at;
void main() {
  at = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0;
  gl_Position = vec4(at * 2.0 - 1.0, 0, 1);
}`;

/** One direction of a soft blur. */
const BLUR = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 step;
uniform float level;
in vec2 at;
out vec4 color;
void main() {
  vec4 sum = vec4(0);
  float all = 0.0;
  for (int i = -10; i <= 10; i++) {
    float weight = exp(-float(i * i) / 36.0);
    sum += textureLod(picture, at + step * float(i), level) * weight;
    all += weight;
  }
  color = sum / all;
}`;

const LIGHT = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 pixel;
uniform float brightness, contrast, saturation, warmth, sharpen, grey;
in vec2 at;
out vec4 color;
void main() {
  vec4 here = texture(picture, at);
  vec3 c = here.rgb;
  if (sharpen > 0.0) {
    vec3 near = texture(picture, at + vec2(pixel.x, 0)).rgb + texture(picture, at - vec2(pixel.x, 0)).rgb + texture(picture, at + vec2(0, pixel.y)).rgb + texture(picture, at - vec2(0, pixel.y)).rgb;
    c += (c - near / 4.0) * sharpen * 1.6;
  }
  // Colours lie multiplied with how solid they are.
  c /= max(here.a, 0.001);
  // Lighter through the middle, so that black and white stay what they are.
  c = brightness > 0.0 ? pow(max(c, 0.0), vec3(1.0 / (1.0 + brightness * 1.3))) * (1.0 + brightness * 0.12) : c * (1.0 + brightness * 0.8);
  c = (c - 0.5) * (contrast > 0.0 ? 1.0 + contrast * 1.2 : 1.0 + contrast * 0.8) + 0.5;
  c *= vec3(1.0 + warmth * 0.16, 1.0 + warmth * 0.03, 1.0 - warmth * 0.18);
  float grade = dot(c, vec3(0.2126, 0.7152, 0.0722));
  c = mix(vec3(grade), c, (1.0 - grey) * (saturation > 0.0 ? 1.0 + saturation * 1.2 : 1.0 + saturation));
  color = vec4(clamp(c, 0.0, 1.0) * here.a, here.a);
}`;

interface Program {
  program: WebGLProgram;
  place: (name: string) => WebGLUniformLocation | null;
}

class Lab {
  #canvas = new OffscreenCanvas(1, 1);
  #gl = this.#canvas.getContext("webgl2", { alpha: true, premultipliedAlpha: true, antialias: false, depth: false, preserveDrawingBuffer: true });
  #blur: Program | null = null;
  #light: Program | null = null;
  /** The last picture stays on the card, because a slider asks for it again and again. */
  #source: { of: object; texture: WebGLTexture; width: number; height: number } | null = null;
  #layers: { texture: WebGLTexture; frame: WebGLFramebuffer; width: number; height: number }[] = [];
  readonly largest = this.#gl ? (this.#gl.getParameter(this.#gl.MAX_TEXTURE_SIZE) as number) : 0;

  get isLost() {
    return !this.#gl || this.#gl.isContextLost();
  }

  #program(fragment: string): Program {
    const gl = this.#gl!;
    const program = gl.createProgram();
    for (const [type, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, fragment]] as const) {
      const shader = gl.createShader(type)!;
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? "shader");
    const places = new Map<string, WebGLUniformLocation | null>();
    return { program, place: (name) => places.get(name) ?? places.set(name, gl.getUniformLocation(program, name)).get(name)! };
  }

  #texture(filter: number): WebGLTexture {
    const gl = this.#gl!;
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return texture;
  }

  #layer(index: number, width: number, height: number) {
    const gl = this.#gl!;
    const layer = (this.#layers[index] ??= { texture: this.#texture(gl.LINEAR), frame: gl.createFramebuffer(), width: 0, height: 0 });
    if (layer.width !== width || layer.height !== height) {
      gl.bindTexture(gl.TEXTURE_2D, layer.texture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
      gl.bindFramebuffer(gl.FRAMEBUFFER, layer.frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, layer.texture, 0);
      Object.assign(layer, { width, height });
    }
    return layer;
  }

  /** The result lies on a canvas that the next call uses again, so it has to be copied away. */
  run(source: ImageBitmap | OffscreenCanvas, adjust: Adjust): OffscreenCanvas {
    const gl = this.#gl!;
    const { width, height } = source;
    this.#light ??= this.#program(LIGHT);
    if (this.#canvas.width !== width || this.#canvas.height !== height) [this.#canvas.width, this.#canvas.height] = [width, height];
    if (this.#source?.of !== source) {
      if (this.#source) gl.deleteTexture(this.#source.texture);
      const texture = this.#texture(gl.LINEAR_MIPMAP_LINEAR);
      gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, source);
      gl.generateMipmap(gl.TEXTURE_2D);
      this.#source = { of: source, texture, width, height };
    }
    gl.disable(gl.BLEND);
    let from = this.#source.texture;
    if (adjust.blur > 0) {
      const { program, place } = (this.#blur ??= this.#program(BLUR));
      const step = Math.max(0.35, (adjust.blur ** 1.6 * Math.max(width, height) * 0.03) / 10);
      gl.useProgram(program);
      for (const [index, way] of ([[step / width, 0], [0, step / height]] as const).entries()) {
        const layer = this.#layer(index, width, height);
        gl.bindFramebuffer(gl.FRAMEBUFFER, layer.frame);
        gl.viewport(0, 0, width, height);
        gl.bindTexture(gl.TEXTURE_2D, from);
        gl.uniform2f(place("step"), way[0], way[1]);
        gl.uniform1f(place("level"), index ? 0 : Math.max(0, Math.log2(step)));
        gl.drawArrays(gl.TRIANGLES, 0, 3);
        from = layer.texture;
      }
    }
    const { program, place } = this.#light;
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, width, height);
    gl.useProgram(program);
    gl.bindTexture(gl.TEXTURE_2D, from);
    gl.uniform2f(place("pixel"), 1 / width, 1 / height);
    for (const name of ["brightness", "contrast", "saturation", "warmth", "sharpen"] as const) gl.uniform1f(place(name), adjust[name]);
    gl.uniform1f(place("grey"), Number(adjust.grey));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    return this.#canvas;
  }

  close() {
    this.#gl?.getExtension("WEBGL_lose_context")?.loseContext();
  }
}

let lab: Lab | null = null;

/** Draws the changed picture onto a canvas of the same size. Without a graphics card it stays as it is. */
export function drawAdjusted(pen: OffscreenCanvasRenderingContext2D, source: ImageBitmap | OffscreenCanvas, adjust: Adjust) {
  if (lab?.isLost) lab = null;
  lab ??= new Lab();
  if (lab.isLost) return pen.drawImage(source, 0, 0);
  const over = Math.max(source.width, source.height) / lab.largest;
  if (over <= 1) return pen.drawImage(lab.run(source, adjust), 0, 0);
  const less = new OffscreenCanvas(Math.floor(source.width / over), Math.floor(source.height / over));
  less.getContext("2d")!.drawImage(source, 0, 0, less.width, less.height);
  pen.drawImage(lab.run(less, adjust), 0, 0, source.width, source.height);
}
export function closeLab() {
  lab?.close();
  lab = null;
}
