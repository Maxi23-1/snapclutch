vec4 effect(vec2 uv) {
  float pulse = p_every > 0.01 ? exp(-mod(time, p_every) * 7.0) : 1.0;
  float amount = p_amount * 0.03 * pulse;
  vec2 off = vec2(cos(p_angle), sin(p_angle)) * amount / vec2(aspect(), 1.0);
  // Like a lens: nothing in the middle and more towards the edge.
  vec2 v = (local(uv) - 0.5) * 2.0;
  off = mix(off, v * amount * 0.8 / vec2(aspect(), 1.0), p_lens);
  vec4 a = picture(uv + off);
  vec4 b = picture(uv);
  vec4 c = picture(uv - off);
  return vec4(a.r, b.g, c.b, max(a.a, max(b.a, c.a)));
}
