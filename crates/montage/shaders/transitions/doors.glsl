vec4 effect(vec2 uv) {
  bool is_wide = p_direction < 0.5;
  float x = is_wide ? uv.x : uv.y;
  float t = progress * 0.5;
  float from_middle = abs(x - 0.5);
  if (from_middle < t) {
    // The new picture comes a little closer behind the gap.
    vec4 c = new_picture((uv - 0.5) * mix(1.12, 1.0, clamp(progress, 0.0, 1.0)) + 0.5 - (uv - 0.5) * 0.12 * (1.0 - clamp(progress, 0.0, 1.0)));
    c.rgb *= mix(1.0, smoothstep(0.0, 0.06, t - from_middle) * 0.4 + 0.6, 1.0 - clamp(progress, 0.0, 1.0));
    return c;
  }
  float moved = x + (x < 0.5 ? t : -t);
  return old_picture(is_wide ? vec2(moved, uv.y) : vec2(uv.x, moved));
}
