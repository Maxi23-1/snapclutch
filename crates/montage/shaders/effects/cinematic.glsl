vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  float light = luma(rgb);
  // Shadows go to teal and light to orange, along an S that leaves the blacks a little open.
  vec3 to = mix(rgb, rgb * rgb * (3.0 - 2.0 * rgb), 0.55);
  vec3 cold = vec3(-0.055, 0.018, 0.05);
  vec3 warm = vec3(0.075, 0.018, -0.075);
  to += mix(cold, warm, smoothstep(0.12, 0.72, light)) * (1.0 - pow(abs(light * 2.0 - 1.0), 3.0));
  to = saturated(to, 0.92);
  to = to * 0.965 + vec3(0.012, 0.017, 0.022);
  return covered(mix(rgb, to, p_amount), c.a);
}
