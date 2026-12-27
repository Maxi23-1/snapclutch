vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float amount = pow(1.0 - abs(t * 2.0 - 1.0), 1.5) * p_amount * 0.09;
  float share = smoothstep(0.3, 0.7, t);
  vec4 a = share < 1.0 ? blurred_of(0, uv, amount) : vec4(0.0);
  vec4 b = share > 0.0 ? blurred_of(1, uv, amount) : vec4(0.0);
  return mix(a, b, share);
}
