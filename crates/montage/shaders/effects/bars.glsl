vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 seen = min(vec2(p_shape / aspect(), aspect() / p_shape), vec2(1.0));
  // They come in from outside.
  vec2 far = abs(uv - 0.5) - 0.5 * mix(vec2(1.0), seen, p_amount);
  return mix(c, vec4(unpack(p_color), 1.0), step(0.0, max(far.x, far.y)));
}
