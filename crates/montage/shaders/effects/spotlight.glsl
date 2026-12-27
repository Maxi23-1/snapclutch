vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  float far = length(v / vec2(max(p_width, 0.01), max(p_height, 0.01))) * 2.0;
  float light = 1.0 - smoothstep(1.0 - p_softness * 0.6, 1.0 + p_softness * 0.6 + 0.01, far);
  vec3 rgb = straight(c);
  vec3 dark = saturated(rgb, 1.0 - 0.4 * p_amount) * (1.0 - 0.9 * p_amount);
  return covered(mix(dark, rgb, light), c.a);
}
