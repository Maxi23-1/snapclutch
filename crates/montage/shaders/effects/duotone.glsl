vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float grey = clamp((luma(rgb) - 0.5) * (1.0 + p_contrast) + 0.5, 0.0, 1.0);
  vec3 tone = to_gamma(mix(to_linear(unpack(p_dark)), to_linear(unpack(p_light)), grey * grey));
  tone = mix(tone, mix(unpack(p_dark), unpack(p_light), grey), 0.5);
  return covered(mix(rgb, tone, p_amount), c.a);
}
