vec4 effect(vec2 uv) {
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  vec2 size = vec2(p_width * shape(), p_height) * 0.5;
  float edge = 0.7 / resolution.y + p_softness * 0.25;
  float alpha = 1.0 - smoothstep(-edge, edge, box(rotated(v, -p_angle), size, p_round * min(size.x, size.y)));
  return picture(uv) * (p_outside > 0.5 ? 1.0 - alpha : alpha);
}
