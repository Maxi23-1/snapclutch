vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  // Quickly there, slowly gone.
  float light = t < 0.3 ? pow(t / 0.3, 2.0) : pow(1.0 - (t - 0.3) / 0.7, 2.0);
  vec4 c = t < 0.3 ? old_picture(uv) : new_picture(uv);
  vec3 rgb = to_gamma(to_linear(c.rgb) * (1.0 + 7.0 * light));
  float alpha = max(c.a, light);
  rgb = mix(rgb, unpack(p_color), light);
  return vec4(clamp(rgb, vec3(0.0), vec3(alpha)), alpha);
}
