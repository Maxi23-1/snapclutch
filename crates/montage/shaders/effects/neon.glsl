vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  float light = luma(rgb);
  vec3 low = mix(vec3(0.04, 0.0, 0.16), vec3(0.95, 0.05, 0.62), smoothstep(0.08, 0.6, light));
  vec3 tone = mix(low, vec3(0.35, 0.98, 1.0), smoothstep(0.45, 0.95, light));
  vec3 to = saturated(rgb, 1.5);
  to = mix(to, tone, 0.5);
  to = to * to * (3.0 - 2.0 * to) * 1.08;
  vec3 glow = straight(blurred(uv, 0.022));
  to = 1.0 - (1.0 - clamp(to, 0.0, 1.0)) * (1.0 - 0.42 * glow * glow * vec3(1.0, 0.45, 1.1));
  return covered(mix(rgb, to, p_amount), c.a);
}
