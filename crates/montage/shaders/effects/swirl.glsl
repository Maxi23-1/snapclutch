vec4 effect(vec2 uv) {
  vec2 p = local(uv);
  vec2 v = (p - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  float near = clamp(1.0 - length(v) / max(p_size, 0.01), 0.0, 1.0);
  v = rotated(v, near * near * (3.0 - 2.0 * near) * p_angle);
  return picture(global(folded(v / vec2(shape(), 1.0) + vec2(p_x, p_y))));
}
