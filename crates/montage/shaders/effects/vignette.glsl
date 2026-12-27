vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 p = local(uv) - 0.5;
  // From the shape of the clip to a circle.
  p.x *= mix(1.0, shape(), p_round);
  float far = length(p) / length(vec2(0.5 * mix(1.0, shape(), p_round), 0.5));
  float edge = smoothstep(1.0 - p_size, 1.0 - p_size + 0.15 + p_softness, far);
  vec3 rgb = straight(c);
  // Multiplies light, so that bright places at the edge do not turn grey.
  vec3 dark = to_gamma(to_linear(rgb) * pow(1.0 - 0.97 * edge, 1.6));
  vec3 to = mix(dark, mix(rgb, unpack(p_color), edge), step(0.5, p_color));
  return covered(mix(rgb, to, p_amount), c.a);
}
