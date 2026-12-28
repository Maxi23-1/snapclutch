// Draws a moment of the project through WebGL 2, with the shaders that the export uses too. The rules are
// in `crates/montage/PREVIEW.md`.

import type { Blend, Catalog, Id, PictureClip, Project, ShaderSpec } from "../lib/api";
import { CLOSE, WHOLE, effectValues, isWhole, placeOf, shownAt, sizeOf, transitionValues, valueAt, type Natural, type Place, type Seen, type Shown } from "./scene";

const BLENDS: Blend[] = ["normal", "add", "multiply", "screen", "overlay", "softLight", "lighten", "darken", "difference"];

interface Program {
  it: WebGLProgram;
  data: WebGLUniformLocation | null;
  ready: boolean;
}
export interface Texture {
  it: WebGLTexture;
  w: number;
  h: number;
  levels: number;
}
/** What a clip looks like before it is placed. */
export interface Source {
  texture: Texture;
  natural: Natural;
}
/** Where the pictures come from. `null` while one is not there yet. */
export type Pictures = (seen: Seen) => Source | null;

export class Renderer {
  readonly gl: WebGL2RenderingContext;
  /** Pixels of the layers. They can be fewer than the canvas of the project has. */
  width = 0;
  height = 0;
  /** A shader is not ready yet, so the picture is not what it should be. */
  behind = false;
  #catalog: Catalog;
  #effects: Map<string, ShaderSpec>;
  #transitions: Map<string, ShaderSpec>;
  #programs = new Map<string, Program>();
  #buffer: WebGLFramebuffer;
  #deep: boolean;
  #patient: KHR_parallel_shader_compile | null;
  #levels = 1;
  /** Layers and stacks of smaller copies that nothing needs at the moment. */
  #free: Texture[] = [];
  #freeCopies: Texture[] = [];
  #nothing: Texture;
  #colors = new Map<string, Texture>();
  #data = new Float32Array(32);

  constructor(canvas: HTMLCanvasElement | OffscreenCanvas, catalog: Catalog) {
    const gl = canvas.getContext("webgl2", { alpha: false, antialias: false, depth: false, stencil: false, premultipliedAlpha: true, powerPreference: "high-performance", preserveDrawingBuffer: canvas instanceof OffscreenCanvas }) as WebGL2RenderingContext | null;
    if (!gl) throw new Error("no WebGL 2");
    this.gl = gl;
    this.#catalog = catalog;
    this.#effects = new Map(catalog.pictures.map((spec) => [spec.kind, spec]));
    this.#transitions = new Map(catalog.transitions.map((spec) => [spec.kind, spec]));
    this.#deep = !!gl.getExtension("EXT_color_buffer_float");
    this.#patient = gl.getExtension("KHR_parallel_shader_compile");
    this.#buffer = gl.createFramebuffer()!;
    gl.bindVertexArray(gl.createVertexArray());
    gl.disable(gl.BLEND);
    gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, false);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    this.#nothing = this.#texture(1, 1, 1, gl.RGBA8);
  }

  get lost() {
    return this.gl.isContextLost();
  }

  resize(width: number, height: number) {
    if (width === this.width && height === this.height) return;
    [this.width, this.height] = [width, height];
    // As many as the widest blur needs. The same as `blur_levels` in crates/montage.
    this.#levels = Math.min(10, Math.max(1, Math.ceil(Math.log2((height * 0.09) / 0.764))));
    for (const old of [...this.#free, ...this.#freeCopies]) this.gl.deleteTexture(old.it);
    this.#free = [];
    this.#freeCopies = [];
  }

  // Shaders

  #program(text: string, wait: boolean): Program | null {
    let known = this.#programs.get(text);
    const { gl } = this;
    if (!known) {
      const it = gl.createProgram()!;
      for (const [type, code] of [[gl.VERTEX_SHADER, this.#catalog.vertex], [gl.FRAGMENT_SHADER, this.#catalog.prelude + text]] as const) {
        const shader = gl.createShader(type)!;
        gl.shaderSource(shader, code);
        gl.compileShader(shader);
        gl.attachShader(it, shader);
        gl.deleteShader(shader);
      }
      gl.linkProgram(it);
      this.#programs.set(text, (known = { it, data: null, ready: false }));
    }
    if (known.ready) return known;
    if (!wait && this.#patient && !gl.getProgramParameter(known.it, this.#patient.COMPLETION_STATUS_KHR)) return null;
    known.ready = true;
    if (!gl.getProgramParameter(known.it, gl.LINK_STATUS) && !gl.isContextLost()) console.warn(gl.getProgramInfoLog(known.it));
    gl.useProgram(known.it);
    for (let unit = 0; unit < 4; unit++) gl.uniform1i(gl.getUniformLocation(known.it, `t${unit}`), unit);
    known.data = gl.getUniformLocation(known.it, "u");
    return known;
  }

  /** Has the shaders made that a project will need, so that playing does not wait for them. */
  prepare(project: Project) {
    const { stages } = this.#catalog;
    for (const stage of [stages.place, stages.blend, stages.screen]) this.#program(stage, false);
    if (project.canvas.background === "blur") for (const stage of [stages.reduce, stages.backdrop]) this.#program(stage, false);
    for (const track of project.pictures) {
      for (const clip of track.clips) {
        for (const effect of clip.effects) this.#warm(this.#effects.get(effect.kind));
        for (const by of [clip.enter, clip.leave]) if (by) this.#warm(this.#transition(by.kind));
      }
    }
  }
  #warm(spec: ShaderSpec | undefined) {
    if (!spec) return;
    this.#program(spec.shader, false);
    if (spec.blur) this.#program(this.#catalog.stages.reduce, false);
  }
  #transition(kind: string) {
    return this.#transitions.get(kind) ?? this.#transitions.get("fade");
  }

  // Textures

  #texture(w: number, h: number, levels: number, format: number): Texture {
    const { gl } = this;
    const it = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, it);
    gl.texStorage2D(gl.TEXTURE_2D, levels, format, w, h);
    this.#filter(levels);
    return { it, w, h, levels };
  }
  #filter(levels: number) {
    const { gl } = this;
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, levels > 1 ? gl.LINEAR_MIPMAP_NEAREST : gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  /** Brings a picture to the graphics card, into the texture it had before if there is one. */
  upload(picture: TexImageSource, w: number, h: number, old: Texture | null = null): Texture {
    const { gl } = this;
    const texture = old ?? { it: gl.createTexture()!, w, h, levels: 1 };
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, texture.it);
    if (!old) this.#filter(1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    [texture.w, texture.h] = [w, h];
    return texture;
  }
  drop(texture: Texture) {
    this.gl.deleteTexture(texture.it);
  }

  color(color: string): Texture {
    let known = this.#colors.get(color);
    if (!known) {
      const value = parseInt(color.slice(1), 16) || 0;
      const { gl } = this;
      known = this.#texture(1, 1, 1, gl.RGBA8);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([value >> 16, (value >> 8) & 255, value & 255, 255]));
      // Dragging through a colour field makes hundreds.
      if (this.#colors.size > 64) {
        for (const old of this.#colors.values()) this.drop(old);
        this.#colors.clear();
      }
      this.#colors.set(color, known);
    }
    return known;
  }

  #layer(): Texture {
    return this.#free.pop() ?? this.#texture(this.width, this.height, 1, this.#deep ? this.gl.RGBA16F : this.gl.RGBA8);
  }
  #release(...layers: Texture[]) {
    for (const layer of layers) if (layer !== this.#nothing) this.#free.push(layer);
  }

  // Drawing

  /** The 32 numbers of a shader, filled with what is usual. */
  #numbers(w = this.width, h = this.height): Float32Array {
    const data = this.#data;
    data.fill(0);
    data[0] = w;
    data[1] = h;
    data[3] = this.#levels;
    data[8] = data[9] = 0.5;
    data[10] = data[11] = 1;
    return data;
  }
  #put(data: Float32Array, place: Place) {
    data[7] = place.turn;
    data[8] = place.x;
    data[9] = place.y;
    data[10] = place.width;
    data[11] = place.height;
  }

  #draw(program: Program, target: Texture | null, level: number, data: Float32Array, a: Texture | null, b: Texture | null = null, c: Texture | null = null, d: Texture | null = null) {
    const { gl } = this;
    gl.useProgram(program.it);
    gl.uniform4fv(program.data, data);
    for (const [unit, picture] of [a, b, c, d].entries()) {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, (picture ?? this.#nothing).it);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, target && this.#buffer);
    if (target) gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target.it, level);
    gl.viewport(0, 0, data[0], data[1]);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  #stage(name: keyof Catalog["stages"]): Program {
    return this.#program(this.#catalog.stages[name], true)!;
  }

  /** The blurred copies of a layer. */
  #reduce(picture: Texture): Texture {
    const { gl } = this;
    let [w, h] = [Math.max(1, this.width >> 1), Math.max(1, this.height >> 1)];
    const copies = this.#freeCopies.pop() ?? this.#texture(w, h, this.#levels, this.#deep ? gl.RGBA16F : gl.RGBA8);
    const limit = (base: number, most: number) => {
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, copies.it);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_BASE_LEVEL, base);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAX_LEVEL, most);
    };
    let [fromW, fromH] = [this.width, this.height];
    for (let level = 0; level < this.#levels; level++) {
      const data = this.#numbers(w, h);
      data[12] = fromW;
      data[13] = fromH;
      if (level) limit(level - 1, level - 1);
      this.#draw(this.#stage("reduce"), copies, level, data, level ? copies : picture);
      [fromW, fromH, w, h] = [w, h, Math.max(1, w >> 1), Math.max(1, h >> 1)];
    }
    limit(0, this.#levels - 1);
    return copies;
  }

  #place(source: Texture, place: Place, clip: Pick<PictureClip, "crop" | "flipX" | "flipY" | "corners">): Texture {
    const [target, data] = [this.#layer(), this.#numbers()];
    this.#put(data, place);
    data[12] = source.w;
    data[13] = source.h;
    data.set(clip.crop, 16);
    data[20] = +clip.flipX;
    data[21] = +clip.flipY;
    data[22] = clip.corners;
    this.#draw(this.#stage("place"), target, 0, data, source);
    return target;
  }

  #blend(below: Texture | null, above: Texture, opacity: number, mode: number): Texture {
    const [target, data] = [this.#layer(), this.#numbers()];
    data[16] = opacity;
    data[17] = mode;
    this.#draw(this.#stage("blend"), target, 0, data, below, above);
    return target;
  }

  /** One clip with its effects, on a layer of its own. */
  #clip(seen: Seen, below: Texture, project: Project, pictures: Pictures): Texture | null {
    const { clip, at } = seen;
    let layer: Texture;
    let place: Place;
    if (clip.content.type === "adjust") {
      const { width, height } = project.canvas;
      place = placeOf(clip, at, { pixels: [width, height] }, project.canvas);
      // Drawn over later, so what is below has to stay as it is.
      layer = isWhole(clip, place) ? this.#blend(null, below, 1, 0) : this.#place(below, place, clip);
    } else {
      const source = clip.content.type === "solid" ? { texture: this.color(clip.content.color), natural: { pixels: [project.canvas.width, project.canvas.height] } as Natural } : pictures(seen);
      if (!source) return null;
      place = placeOf(clip, at, source.natural, project.canvas);
      layer = this.#place(source.texture, place, clip);
    }
    for (const effect of clip.effects) {
      const spec = effect.enabled ? this.#effects.get(effect.kind) : undefined;
      if (!spec) continue;
      const program = this.#program(spec.shader, false);
      if (!program) {
        this.behind = true;
        continue;
      }
      const first = layer;
      for (let pass = 0; pass < spec.passes; pass++) {
        const copies = spec.blur && pass + 1 === spec.passes ? this.#reduce(layer) : null;
        const [target, data] = [this.#layer(), this.#numbers()];
        data[2] = pass;
        data[4] = at;
        data[5] = clip.length;
        this.#put(data, place);
        effectValues(effect, spec, at, data, 16);
        this.#draw(program, target, 0, data, layer, first, copies);
        if (copies) this.#freeCopies.push(copies);
        if (layer !== first) this.#release(layer);
        layer = target;
      }
      if (layer !== first) this.#release(first);
    }
    const opacity = Math.min(1, Math.max(0, valueAt(clip.opacity, at)));
    if (opacity < 1) {
      const faded = this.#blend(null, layer, opacity, 0);
      this.#release(layer);
      layer = faded;
    }
    return layer;
  }

  /** The two sides of a transition, mixed. */
  #change(shown: Shown, layer: Texture, below: Texture, project: Project, pictures: Pictures): Texture {
    const change = shown.transition!;
    const spec = this.#transition(change.by.kind);
    const program = spec && this.#program(spec.shader, false);
    if (!program) {
      this.behind = true;
      return layer;
    }
    const other = change.before ? this.#clip(change.before, below, project, pictures) : null;
    const [from, to] = change.leaves ? [layer, null] : [other, layer];
    const copies = spec.blur ? [this.#reduce(from ?? this.#nothing), this.#reduce(to ?? this.#nothing)] : [];
    const [target, data] = [this.#layer(), this.#numbers()];
    data[4] = change.since;
    data[5] = change.length;
    data[6] = change.progress;
    transitionValues(change.by, spec, data, 16);
    this.#draw(program, target, 0, data, from, to, copies[0], copies[1]);
    this.#freeCopies.push(...copies);
    this.#release(layer, ...(other ? [other] : []));
    return target;
  }

  /** What lies behind everything: a colour, or a blurred copy of the lowest picture. */
  #background(project: Project, all: Shown[], pictures: Pictures): Texture {
    const { background } = project.canvas;
    const plain = { crop: [0, 0, 0, 0] as PictureClip["crop"], flipX: false, flipY: false, corners: 0 };
    if (background !== "blur") return this.#place(this.color(background), WHOLE, plain);
    const base = this.#place(this.color("#000000"), WHOLE, plain);
    const lowest = all.find((shown) => shown.clip.content.type === "media");
    const now = lowest && this.#backdrop(lowest, project, pictures);
    const before = lowest?.transition && !lowest.transition.leaves ? lowest.transition.before : null;
    if (!before) {
      if (now) this.#release(base);
      return now ?? base;
    }
    const old = this.#backdrop(before, project, pictures);
    if (!now) {
      if (old) this.#release(base);
      return old ?? base;
    }
    const mixed = this.#blend(old ?? base, now, Math.min(1, Math.max(0, lowest!.transition!.progress)), 0);
    this.#release(base, now, ...(old ? [old] : []));
    return mixed;
  }
  #backdrop({ clip, at }: Seen, project: Project, pictures: Pictures): Texture | null {
    const source = clip.content.type === "media" ? pictures({ clip, at }) : null;
    if (!source) return null;
    const [width, height] = sizeOf({ crop: clip.crop, fit: "cover" }, source.natural, project.canvas);
    const placed = this.#place(source.texture, { ...WHOLE, width, height }, { ...clip, corners: 0 });
    const copies = this.#reduce(placed);
    const target = this.#layer();
    const data = this.#numbers();
    data[16] = project.canvas.blur;
    this.#draw(this.#stage("backdrop"), target, 0, data, placed, null, copies);
    this.#freeCopies.push(copies);
    this.#release(placed);
    return target;
  }

  /** Draws a moment. `hidden` leaves a clip out, for what is being typed over it. */
  draw(project: Project, at: number, pictures: Pictures, hidden: Id | null = null) {
    this.behind = false;
    const { gl } = this;
    if (gl.isContextLost() || !this.width) return;
    const all = shownAt(project, at + CLOSE / 4);
    let canvas = this.#background(project, all, pictures);
    for (const shown of all) {
      if (shown.clip.id === hidden) continue;
      let layer = this.#clip(shown, canvas, project, pictures);
      if (!layer && !shown.transition?.before) continue;
      if (shown.transition) layer = this.#change(shown, layer ?? this.#place(this.#nothing, WHOLE, { crop: [0, 0, 0, 0], flipX: false, flipY: false, corners: 0 }), canvas, project, pictures);
      const next = this.#blend(canvas, layer!, 1, Math.max(0, BLENDS.indexOf(shown.clip.blend)));
      this.#release(layer!, canvas);
      canvas = next;
    }
    this.#draw(this.#stage("screen"), null, 0, this.#numbers(), canvas);
    this.#release(canvas);
  }

  /** Gives everything back. */
  close() {
    const { gl } = this;
    for (const texture of [...this.#free, ...this.#freeCopies, ...this.#colors.values(), this.#nothing]) gl.deleteTexture(texture.it);
    for (const { it } of this.#programs.values()) gl.deleteProgram(it);
    this.#programs.clear();
    gl.deleteFramebuffer(this.#buffer);
    gl.getExtension("WEBGL_lose_context")?.loseContext();
  }
}
