vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float strength = 1.0 - abs(t * 2.0 - 1.0);
  float share = smoothstep(0.4, 0.6, t);
  if (strength < 0.02) return mix(old_picture(uv), new_picture(uv), share);
  // Doubles in steps, so that the blocks do not crawl.
  float rows = exp2(floor(mix(9.0, 8.0 - 5.0 * p_size, strength)));
  vec2 cells = vec2(rows * aspect(), rows);
  vec2 cell = (floor((uv - 0.5) * cells) + 0.5) / cells + 0.5;
  vec4 sum = vec4(0.0);
  for (int y = 0; y < 3; y++) {
    for (int x = 0; x < 3; x++) {
      vec2 at = cell + ((vec2(float(x), float(y)) + 0.5) / 3.0 - 0.5) / cells;
      sum += mix(old_picture(at), new_picture(at), share);
    }
  }
  return sum / 9.0;
}
