vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  float since = p_every > 0.01 ? mod(time, p_every) : time;
  float left = pow(clamp(1.0 - since / max(p_length, 0.01), 0.0, 1.0), 2.0) * p_amount;
  vec3 rgb = to_gamma(to_linear(straight(c)) * (1.0 + 5.0 * left));
  return covered(mix(rgb, unpack(p_color), left * 0.92), c.a);
}
