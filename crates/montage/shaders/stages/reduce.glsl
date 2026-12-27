// Draws a copy of half the size. `extra` holds the size of picture 0.

vec4 stage(vec2 uv) {
  // Weights 1 3 3 1 in both directions.
  vec2 off = 0.75 / extra.xy;
  return (picture(uv - off) + picture(uv + off) + picture(uv + vec2(off.x, -off.y))
    + picture(uv + vec2(-off.x, off.y))) * 0.25;
}
