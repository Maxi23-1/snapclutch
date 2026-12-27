vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  // A black and white copy of the film lies on top of it.
  float light = luma(rgb);
  vec3 low = 2.0 * rgb * light;
  vec3 high = 1.0 - 2.0 * (1.0 - rgb) * (1.0 - light);
  vec3 to = mix(low, high, smoothstep(0.45, 0.55, light));
  return covered(mix(rgb, saturated(to, 0.72), p_amount), c.a);
}
