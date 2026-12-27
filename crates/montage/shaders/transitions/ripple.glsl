vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  vec2 v = (uv - vec2(p_x, p_y)) * vec2(aspect(), 1.0);
  float r = length(v);
  float strength = sin(t * PI);
  float front = t * 1.9;
  float ring = sin((r - front) * 34.0) * exp(-abs(r - front) * 2.6) * strength * p_amount;
  vec2 off = v / max(r, 0.001) * ring * 0.055 / vec2(aspect(), 1.0);
  vec4 c = mix(old_picture(folded(uv + off)), new_picture(folded(uv + off)), smoothstep(0.0, 0.35, front - r));
  // The slope of a wave catches the light.
  c.rgb = clamp(c.rgb * (1.0 + ring * 0.55), vec3(0.0), vec3(c.a));
  return c;
}
