vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 p = local(uv);
  vec2 v = (p - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  vec2 size = vec2(p_width * shape(), p_height) * 0.5;
  if (box(v, size, p_round * min(size.x, size.y)) > 0.0) return c;
  // The grid belongs to the area, so it moves with it.
  float block = p_size / 1080.0;
  vec2 cell = (floor(v / block) + 0.5) * block;
  vec4 sum = vec4(0.0);
  for (int y = 0; y < 5; y++) {
    for (int x = 0; x < 5; x++) {
      vec2 q = cell + ((vec2(float(x), float(y)) + 0.5) / 5.0 - 0.5) * block;
      sum += picture(global(clamp(q / vec2(shape(), 1.0) + vec2(p_x, p_y), 0.0, 1.0)));
    }
  }
  return sum / 25.0;
}
