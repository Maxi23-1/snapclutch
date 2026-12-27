vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  vec3 soft_light = straight(blurred(uv, 0.018));
  vec3 to = 1.0 - (1.0 - rgb) * (1.0 - soft_light * soft_light * 0.6);
  to = mix(to, to * vec3(1.03, 0.96, 1.05) + vec3(0.035, 0.015, 0.05), 0.8);
  return covered(mix(rgb, to, p_amount), c.a);
}
