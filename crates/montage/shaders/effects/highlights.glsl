vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float light = clamp(luma(rgb), 0.0, 1.0);
  float dark = 1.0 - smoothstep(0.0, 0.55, light);
  float bright = smoothstep(0.45, 1.0, light);
  float to = light + p_shadows * dark * 0.35 * (0.25 + light) + p_highlights * bright * 0.35 * (1.25 - light)
    + p_blacks * 0.18 * pow(1.0 - light, 4.0) + p_whites * 0.18 * pow(light, 3.0);
  to = max(to, 0.0);
  rgb = light > 0.001 ? mix(rgb * (to / light), rgb + to - light, 0.4) : vec3(to);
  return covered(rgb, c.a);
}
