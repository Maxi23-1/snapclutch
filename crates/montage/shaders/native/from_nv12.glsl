// A video picture, as its two planes, to RGB. BT.709, limited range. `extra` holds its size.

vec4 stage(vec2 uv) {
  float y = (picture(uv).r * 255.0 - 16.0) / 219.0;
  // Colours sit on the left one of two pixels, in the middle between two lines.
  vec2 tone = original(uv + vec2(0.5 / extra.x, 0.0)).rg;
  tone = (tone * 255.0 - 128.0) / 224.0;
  return vec4(y + 1.5748 * tone.y, y - 0.187324 * tone.x - 0.468124 * tone.y, y + 1.8556 * tone.x, 1.0);
}
