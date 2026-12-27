vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 off = vec2(cos(p_angle), sin(p_angle)) * p_distance * 0.12 / vec2(aspect(), 1.0);
  float alpha = blurred(uv - off, p_softness * 0.045).a * p_amount;
  return over(c, vec4(unpack(p_color) * alpha, alpha));
}
