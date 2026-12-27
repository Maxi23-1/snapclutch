vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  float light = luma(straight(c));
  float edge = 0.01 + p_softness * 0.5;
  float alpha = smoothstep(p_level - edge * 0.5, p_level + edge * 0.5, light);
  return c * (p_remove < 0.5 ? alpha : 1.0 - alpha);
}
