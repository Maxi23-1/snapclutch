# How a project becomes a picture

The export (`src/render`) and the preview (`ui/src/editor`) are two programs that have to draw the same. They share
every shader, which `catalog` hands to the window, and the rules below. `tests/data/preview.json` has values to check
both against. `cargo test -p snapclutch-montage` fails if it and the Rust side differ.

## Time

All times are seconds. Two moments closer than 0.0001 are the same.

**Clips on a track.** A track shows one clip at a time: of those with `start <= t < start + length`, the one that began
last. Hidden tracks show nothing. Tracks are drawn from the first (bottom) to the last (top).

**Length of a project.** The latest end of any clip, pictures and sounds, except clips whose content is `adjust`.

**Source.** At `at` seconds after the start of a clip, the source is at

| | seconds in the source |
| --- | --- |
| forwards | `from + at * speed` |
| `reverse` | `from + (length - at) * speed` |
| `freeze` | `from` |

limited to 0 and the duration. Forwards this is the picture that begins at or before that moment, `floor(time * fps)`.
Backwards it is the one that ends there, `ceil(time * fps) - 1`. Sound uses the same rule.

**Keys.** An `Animated` without keys is its `value`. Otherwise keys are looked up by seconds after the start of the
clip. Before the first and after the last key the value stays. Between two keys it is `a + (b - a) * ease(t)` with the
ease of the first one. If two keys have the same time, the later one counts from that moment on.

| ease | for `t` from 0 to 1 |
| --- | --- |
| `hold` | 0, and 1 at the end |
| `linear` | `t` |
| `in` | `t^3` |
| `out` | `1 - (1-t)^3` |
| `inOut` | `4t^3` below 0.5, then `1 - 4(1-t)^3` |
| `back` | `1 - 2.7(1-t)^3 + 1.7(1-t)^2` |
| `bounce` | with `s = 2.75t`: `s^2` below 1, `(s-1.5)^2 + 0.75` below 2, `(s-2.25)^2 + 0.9375` below 2.5, then `(s-2.625)^2 + 0.984375` |
| `elastic` | `1 + 2^(-10t) * sin((10t - 0.75) * 2pi/3)`, and exactly 0 and 1 at the ends |

Colours (parameters with the unit `color`) are 0xRRGGBB as a number. Red, green and blue are mixed on their own and
rounded.

**Transitions.** `enter` runs for the first `min(enter.length, length)` seconds of a clip, `leave` for the last
`min(leave.length, length - enter)`. Progress is `ease(seconds since it began / its length)`.

- `enter` goes from what the same track showed right before the clip began to the clip. That clip goes on running, past
  its own end if it was cut there. If there was none, it goes from nothing, which is transparent.
- `leave` goes from the clip to nothing. It is ignored if another clip on the track begins at or before the end of this
  one and has an `enter`, because that one already mixes the two.

## Place

`crop` cuts shares off the source: left, top, right, bottom. What is left has `w = width * (1 - left - right)` pixels
across and `h` down. On a canvas of `W` by `H` pixels its size, as shares of the canvas, is

| fit | size |
| --- | --- |
| `contain` | `(w/W, h/H) * min(W/w, H/h)` |
| `cover` | `(w/W, h/H) * max(W/w, H/h)` |
| `stretch` | `(1, 1)` |

A side that comes out between 0.995 and 1.005 becomes exactly 1. Then both are multiplied by `scale`. `x` and `y` are
the middle, `rotation` is clockwise. Flips mirror what is inside. `corners` is the radius as a share of half the shorter
side.

- `solid` is a picture of the size of the canvas in one colour.
- `text` is drawn by the window. Its size is its pixels divided by `density` and by the pixels of the canvas; `fit` does
  not apply. The place is that of the picture, so leave the same margin on both sides.
- `adjust` is the canvas as it is so far, placed like any picture. Without a change of place its effects apply to
  everything below, and with one it zooms everything below.

## Drawing

Rows go from top to bottom: row 0 of every texture is the top of the picture, also in WebGL. Upload with
`UNPACK_FLIP_Y_WEBGL` off and `UNPACK_PREMULTIPLY_ALPHA_WEBGL` on. All layers have the size of the canvas (or of the
preview, which may be smaller), filter linearly and clamp to the edge. Blending of WebGL stays off. Best is `RGBA16F`
with `EXT_color_buffer_float`; `RGBA8` works too, with a little banding.

A fragment shader is `prelude + stages.<name>` or `prelude + spec.shader`. `vertex` belongs to all of them. Draw
`gl.drawArrays(gl.TRIANGLES, 0, 3)` without buffers.

**Pictures** are `t0` to `t3`. **Numbers** are one array `uniform vec4 u[8]`, so 32 floats:

| at | what |
| --- | --- |
| 0, 1 | size of the target in pixels |
| 2 | number of the pass, from 0 |
| 3 | how many smaller copies there are |
| 4 | effects: seconds after the start of the clip. Transitions: seconds since it began |
| 5 | effects: length of the clip. Transitions: length of the transition |
| 6 | progress of a transition, eased |
| 7 | rotation in radians |
| 8 to 11 | place: middle x, middle y, width, height. `0.5, 0.5, 1, 1` if there is none |
| 12 to 15 | extra, see below |
| 16 to 31 | parameters in the order of `spec.params`, as they are in the project, limited to `min` and `max`. Choices are rounded, missing ones take the default |

| stage | pictures | extra | 16 and up |
| --- | --- | --- | --- |
| `place` | `t0` the source | its size in pixels | crop (4), flip x, flip y, corners |
| `blend` | `t0` the canvas, `t1` the layer | | opacity, number of the blend mode in the order of `Blend` |
| `reduce` | `t0` what gets smaller | its size in pixels | |
| `backdrop` | `t0` the placed source, `t2` its copies | | `canvas.blur` |
| `screen` | `t0` the finished canvas | | |

**Smaller copies.** If `spec.blur` is set, the shader reads blurred pictures from `t2` (and from `t3`, which belongs to
`t1`, in transitions). They are one texture with levels: level 0 is `floor(size / 2)`, each next one half of that, at
least 1. There are `clamp(floor(log2(min(width, height) / 2)) - 2, 1, 8)` levels, with integer division. Each is drawn
with `reduce` from the one before, level 0 from the picture itself. Read a level while drawing the next by setting
`TEXTURE_BASE_LEVEL` and `TEXTURE_MAX_LEVEL` to it. Filter with `LINEAR_MIPMAP_NEAREST`.

**A frame.**

1. The canvas is filled with the background colour. For `blur`, take the lowest track that shows a clip with a source.
   Place that source with its crop and flips but with `cover`, no other change, make the copies, and draw `backdrop`.
   During an `enter` do the same for the clip before (its colour if there is none) and `blend` the new one over it with
   the progress, limited to 0 and 1, as opacity.
2. For each track from the bottom, for the clip it shows:
   1. `place` it. An `adjust` clip that is not moved, scaled, turned, cut or mirrored is the canvas itself.
   2. Draw its effects in their order. Leave out those that are off or unknown. `t0` is what came out before. With
      `passes` above 1 draw the same shader again and again: `t0` is then the pass before, `t1` what the effect got in the
      beginning, and only the last pass has the smaller copies, made from its `t0`. The place is that of the clip.
   3. If the opacity is below 1, `blend` it onto nothing with this opacity.
   4. During a transition do the same for the other clip, at its own time. Draw the transition with `t0` old and `t1` new.
      A side that is missing is an empty texture. An unknown kind is `fade`.
   5. `blend` the result onto the canvas with opacity 1 and the blend mode of the clip.

Places of effects, such as `x`, `y`, `width` and `height`, are percent of the clip, not of the canvas. So a circle around
a face stays there when the clip is moved. Handles in the preview have to go through the place of the clip.
