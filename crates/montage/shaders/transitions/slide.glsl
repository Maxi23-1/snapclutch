vec4 effect(vec2 uv) {
  vec2 way = side(p_side);
  vec2 at = uv + way * (1.0 - progress);
  vec4 top = new_picture(at) * inside(at);
  // What it covers moves away a little and gets darker.
  vec2 back = uv - way * progress * 0.18;
  vec4 below = old_picture(back) * inside(back);
  below.rgb *= 1.0 - 0.45 * clamp(progress, 0.0, 1.0);
  return over(top, below * (1.0 - smoothstep(0.92, 1.0, progress)));
}
