vec4 effect(vec2 uv) {
  // Long steps at the end. Two passes before that fill the gaps between them, the first one with the finest steps.
  float far = p_length * 0.42 / 8.0;
  if (pass_index < 1.5) {
    float near = far / (pass_index < 0.5 ? 64.0 : 8.0);
    vec4 sum = vec4(0.0);
    for (int i = -7; i <= 7; i++) {
      vec4 c = picture(uv + vec2(near * float(i), 0.0));
      if (pass_index < 0.5) {
        vec3 rgb = straight(c);
        float light = max(rgb.r, max(rgb.g, rgb.b));
        c.rgb *= smoothstep(p_threshold, min(p_threshold + 0.2, 1.01), light);
      }
      sum += c * (1.0 - abs(float(i)) / 8.0) / 8.0;
    }
    return sum;
  }
  vec4 c = original(uv);
  vec3 light = vec3(0.0);
  for (int i = -8; i <= 8; i++) {
    light += picture(uv + vec2(far * float(i), 0.0)).rgb * exp(-2.4 * abs(float(i)) / 8.0);
  }
  light *= 0.9 * p_amount * mix(vec3(1.0), unpack(p_color), 0.85);
  return vec4(min(1.0 - (1.0 - c.rgb) * exp(-light), vec3(c.a)), c.a);
}
