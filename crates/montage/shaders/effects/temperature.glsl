vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 lin = to_linear(straight(c));
  vec3 gain = exp2(vec3(0.75, 0.05, -0.95) * p_warmth + vec3(0.3, -0.5, 0.3) * p_tint);
  // As bright as before.
  gain /= luma(gain);
  return covered(to_gamma(lin * gain), c.a);
}
