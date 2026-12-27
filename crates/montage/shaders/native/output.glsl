// The finished canvas in 8 bits. `extra.x`: 0 is RGBA, 1 the brightness of NV12, 2 its colours.

// A fine pattern hides the steps between 8-bit values in smooth areas. It is a little weaker than one step, so
// that values that are whole already stay exactly as they are.
float pattern(vec2 pixel) {
  float wave = fract(52.9829189 * fract(dot(floor(pixel), vec2(0.06711056, 0.00583715))));
  return (wave - 0.5) * 0.84 / 255.0;
}

vec4 stage(vec2 uv) {
  if (extra.x < 0.5) {
    vec4 c = picture(uv);
    return vec4(straight(c) + pattern(uv * resolution), c.a);
  }
  if (extra.x < 1.5) {
    float y = luma(picture(uv).rgb);
    return vec4((16.0 + 219.0 * y) / 255.0 + pattern(uv * resolution), 0.0, 0.0, 1.0);
  }
  vec2 off = vec2(0.5 / resolution.x, 0.0);
  vec3 rgb = (picture(uv - off * 2.0).rgb + picture(uv).rgb) * 0.5;
  float y = luma(rgb);
  vec2 tone = vec2((rgb.b - y) / 1.8556, (rgb.r - y) / 1.5748);
  return vec4((128.0 + 224.0 * tone) / 255.0 + pattern(uv * resolution * 0.5 + vec2(3.0, 7.0)), 0.0, 1.0);
}
