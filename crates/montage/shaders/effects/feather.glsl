vec4 effect(vec2 uv) {
  vec2 v = (local(uv) - 0.5) * vec2(shape(), 1.0);
  vec2 size = vec2(shape(), 1.0) * 0.5;
  float wide = max(p_size * 0.5, 0.0005);
  float alpha = smoothstep(0.0, wide, -box(v, size, p_round * min(size.x, size.y)));
  return picture(uv) * alpha;
}
