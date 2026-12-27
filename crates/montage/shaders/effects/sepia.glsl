vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float grey = luma(rgb);
  vec3 tone = pow(vec3(grey), vec3(0.78, 1.0, 1.42)) * vec3(1.0, 0.94, 0.84) + vec3(0.03, 0.015, 0.0);
  return covered(mix(rgb, tone, p_amount), c.a);
}
