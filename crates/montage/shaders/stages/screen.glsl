// The finished canvas in the window, where rows go upwards.

vec4 stage(vec2 uv) {
  return picture(vec2(uv.x, 1.0 - uv.y));
}
