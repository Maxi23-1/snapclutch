vec4 effect(vec2 uv) {
  if (pass_index < 0.5) {
    vec4 c = picture(uv);
    vec3 rgb = straight(c);
    float light = max(rgb.r, max(rgb.g, rgb.b));
    return covered(rgb * smoothstep(p_threshold, min(p_threshold + 0.2, 1.0), light), c.a);
  }
  vec4 c = original(uv);
  vec3 light = vec3(0.0);
  float start = hash(uv * resolution) - 0.5;
  for (int i = -14; i <= 14; i++) {
    float t = (float(i) + start) / 14.0;
    float far = t * abs(t) * p_length * 0.42;
    light += blurred(uv + vec2(far, 0.0), 0.0015 + abs(t) * 0.004).rgb * exp(-3.0 * abs(t));
  }
  light *= 0.24 * p_amount * mix(vec3(1.0), unpack(p_color), 0.85);
  vec3 rgb = c.rgb + light * (1.0 - 0.5 * c.rgb);
  return vec4(min(rgb, vec3(c.a)), c.a);
}
