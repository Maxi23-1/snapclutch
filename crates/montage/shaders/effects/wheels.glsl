vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  // Only the hue and strength of a colour count, grey changes nothing.
  vec3 dark = unpack(p_dark);
  vec3 middle = unpack(p_middle);
  vec3 light = unpack(p_light);
  vec3 lift = vec3(p_lift) * 0.35 + (dark - luma(dark)) * 0.4;
  vec3 gamma = exp2(-(vec3(p_gamma) * 1.5 + (middle - luma(middle)) * 1.6));
  vec3 gain = exp2(vec3(p_gain) + (light - luma(light)) * 0.9);
  rgb = rgb + lift * (1.0 - rgb);
  rgb = pow(max(rgb * gain, vec3(0.0)), gamma);
  return covered(rgb, c.a);
}
