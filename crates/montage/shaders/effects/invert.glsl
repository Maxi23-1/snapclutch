vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  return covered(mix(rgb, 1.0 - rgb, p_amount), c.a);
}
