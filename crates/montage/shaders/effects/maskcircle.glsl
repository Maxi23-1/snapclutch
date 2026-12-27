vec4 effect(vec2 uv) {
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  vec2 size = max(vec2(p_size, p_size * p_stretch), vec2(0.001)) * 0.5;
  // Close enough to the distance to an ellipse.
  float r = length(v / size);
  float far = (r - 1.0) * min(size.x, size.y);
  float edge = 0.7 / resolution.y + p_softness * 0.25;
  float alpha = 1.0 - smoothstep(-edge, edge, far);
  return picture(uv) * (p_outside > 0.5 ? 1.0 - alpha : alpha);
}
