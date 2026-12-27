vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  // Each picture bends towards the brightness of the other.
  vec2 v = uv * vec2(aspect(), 1.0) * 2.5;
  vec2 way = vec2(clouds(v), clouds(v + 41.0)) - 0.5;
  way += (luma(old_picture(uv).rgb) - luma(new_picture(uv).rgb)) * 0.35;
  way *= p_amount * 0.55;
  vec4 a = old_picture(folded(uv + way * t));
  vec4 b = new_picture(folded(uv - way * (1.0 - t)));
  return mix(a, b, smoothstep(0.15, 0.85, t));
}
