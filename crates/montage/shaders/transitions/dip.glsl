vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  vec4 through = vec4(unpack(p_color), 1.0);
  // Stays there for a moment.
  if (t < 0.5) return mix(old_picture(uv), through, smoothstep(0.0, 0.44, t));
  return mix(through, new_picture(uv), smoothstep(0.56, 1.0, t));
}
