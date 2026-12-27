vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = to_gamma(to_linear(straight(c)) * exp2(p_stops));
  return covered(mix(rgb, shoulder(rgb), clamp(p_stops, 0.0, 1.0)), c.a);
}
