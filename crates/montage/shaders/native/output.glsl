// The finished canvas in 8 bits. `extra.x`: 0 is RGBA, 1 the brightness of NV12, 2 its colours.

// A fine pattern hides the steps between 8-bit values in smooth areas. It is weaker than one step, so that values
// that are whole already stay as they are, even after cards rounded them down to 16 bits twice on the way: above
// a half that takes up to 0.11 of a step each time.
// It rounds here, because cards may be off by more than half a step when they do it.
vec4 whole(vec4 c, vec2 pixel) {
  float wave = fract(52.9829189 * fract(dot(floor(pixel), vec2(0.06711056, 0.00583715))));
  return floor(c * 255.0 + 0.5 + (wave - 0.5) * 0.55) / 255.0;
}

vec4 stage(vec2 uv) {
  if (extra.x < 0.5) {
    vec4 c = picture(uv);
    return vec4(whole(vec4(straight(c), 0.0), uv * resolution).rgb, c.a);
  }
  if (extra.x < 1.5) {
    float y = luma(picture(uv).rgb);
    return whole(vec4((16.0 + 219.0 * y) / 255.0), uv * resolution);
  }
  vec2 off = vec2(0.5 / resolution.x, 0.0);
  vec3 rgb = (picture(uv - off * 2.0).rgb + picture(uv).rgb) * 0.5;
  float y = luma(rgb);
  vec2 tone = vec2((rgb.b - y) / 1.8556, (rgb.r - y) / 1.5748);
  return whole(vec4((128.0 + 224.0 * tone) / 255.0, 0.0, 1.0), uv * resolution * 0.5 + vec2(3.0, 7.0));
}
