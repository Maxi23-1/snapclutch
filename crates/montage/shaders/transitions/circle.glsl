vec4 effect(vec2 uv) {
  vec2 v = (uv - vec2(p_x, p_y)) * vec2(aspect(), 1.0);
  vec2 corner = (abs(vec2(p_x, p_y) - 0.5) + 0.5) * vec2(aspect(), 1.0);
  float edge = 1.5 / resolution.y + p_softness * 0.4;
  float t = p_close > 0.5 ? 1.0 - progress : progress;
  float in_circle = 1.0 - smoothstep(0.0, edge, length(v) - t * (length(corner) + edge) + edge);
  return mix(old_picture(uv), new_picture(uv), p_close > 0.5 ? 1.0 - in_circle : in_circle);
}
