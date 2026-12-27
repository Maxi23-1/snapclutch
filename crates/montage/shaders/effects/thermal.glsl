vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  float heat = mix(luma(rgb), luma(straight(blurred(uv, 0.004))), 0.7);
  vec3 to = mix(vec3(0.02, 0.0, 0.18), vec3(0.45, 0.0, 0.62), smoothstep(0.0, 0.25, heat));
  to = mix(to, vec3(0.93, 0.18, 0.2), smoothstep(0.2, 0.5, heat));
  to = mix(to, vec3(1.0, 0.72, 0.05), smoothstep(0.45, 0.75, heat));
  to = mix(to, vec3(1.0, 1.0, 0.85), smoothstep(0.72, 1.0, heat));
  return covered(mix(rgb, to, p_amount), c.a);
}
