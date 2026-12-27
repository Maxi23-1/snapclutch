vec4 effect(vec2 uv) {
  // Dark places change first, or the bright ones.
  vec4 a = old_picture(uv);
  vec4 b = new_picture(uv);
  float light = luma(a.rgb) * 0.85 + noise(uv * vec2(aspect(), 1.0) * 60.0) * 0.15;
  light = p_bright > 0.5 ? 1.0 - light : light;
  float edge = 0.05 + 0.45 * p_softness;
  float t = progress * (1.0 + edge);
  return mix(b, a, smoothstep(t - edge, t, light));
}
