vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  // Turns around the grey axis.
  vec3 axis = vec3(0.57735);
  float s1 = sin(p_angle);
  float c1 = cos(p_angle);
  vec3 to = rgb * c1 + cross(axis, rgb) * s1 + axis * dot(axis, rgb) * (1.0 - c1);
  to += luma(rgb) - luma(to);
  return covered(to, c.a);
}
