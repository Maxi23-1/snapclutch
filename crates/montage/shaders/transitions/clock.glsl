vec4 effect(vec2 uv) {
  vec2 v = (uv - 0.5) * vec2(aspect(), 1.0);
  float at = fract(atan(v.x, -v.y) / TAU + 1.0);
  float edge = 1.0 / (TAU * max(length(v), 0.002) * resolution.y);
  float t = progress * (1.0 + 2.0 * edge) - edge;
  return mix(new_picture(uv), old_picture(uv), smoothstep(t - edge, t + edge, at));
}
