vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  float light = luma(rgb);
  // Eyes see little colour in the dark. Lamps stay as they are.
  vec3 dark = mix(vec3(light), rgb, 0.45) * vec3(0.3, 0.42, 0.72);
  vec3 lamp = rgb * vec3(1.05, 0.92, 0.72);
  vec3 to = mix(dark, lamp, smoothstep(0.6, 1.0, light) * smoothstep(0.6, 1.0, light) * 0.9);
  return covered(mix(rgb, to, p_amount), c.a);
}
