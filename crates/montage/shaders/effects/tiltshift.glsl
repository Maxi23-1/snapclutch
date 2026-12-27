vec4 effect(vec2 uv) {
  vec2 v = (local(uv) - vec2(0.5, p_y)) * vec2(shape(), 1.0);
  float far = abs(rotated(v, -p_angle).y) - p_size * 0.5;
  float amount = smoothstep(0.0, 0.12 + p_softness * 0.5, far) * p_amount;
  vec4 c = blurred(uv, amount * 0.022);
  return covered(saturated(straight(c), 1.0 + 0.22 * p_amount), c.a);
}
