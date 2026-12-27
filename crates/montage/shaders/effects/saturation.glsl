vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  return covered(saturated(straight(c), p_amount), c.a);
}
