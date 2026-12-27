vec4 effect(vec2 uv) {
  float rows = max(1080.0 / max(p_size, 1.0), 2.0);
  vec2 cells = vec2(rows * aspect(), rows);
  vec2 cell = (floor((uv - 0.5) * cells) + 0.5) / cells + 0.5;
  // The average of the block, not one pixel of it, so it does not flicker.
  vec4 sum = vec4(0.0);
  for (int y = 0; y < 4; y++) {
    for (int x = 0; x < 4; x++) {
      sum += picture(cell + ((vec2(float(x), float(y)) + 0.5) / 4.0 - 0.5) / cells);
    }
  }
  return sum / 16.0;
}
