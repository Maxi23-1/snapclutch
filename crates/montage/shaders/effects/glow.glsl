vec4 effect(vec2 uv) {
  if (pass_index < 0.5) {
    vec4 c = picture(uv);
    vec3 rgb = straight(c);
    float light = max(rgb.r, max(rgb.g, rgb.b));
    float keep = smoothstep(p_threshold - 0.12, p_threshold + 0.18, light);
    return covered(rgb * keep, c.a);
  }
  vec4 c = original(uv);
  // Several widths at once: a tight core and a wide haze.
  vec4 wide = blurred(uv, p_size * 0.012) * 0.45 + blurred(uv, p_size * 0.035) * 0.33 + blurred(uv, p_size * 0.09) * 0.32;
  vec3 light = wide.rgb * p_amount * 2.9 * mix(vec3(1.0), unpack(p_color), 0.8);
  // It shines onto what is around the clip as well.
  float alpha = max(c.a, clamp(max(light.r, max(light.g, light.b)), 0.0, 1.0));
  // Comes close to white, but never cuts off.
  vec3 rgb = 1.0 - (1.0 - c.rgb) * exp(-light);
  return vec4(min(rgb, vec3(alpha)), alpha);
}
