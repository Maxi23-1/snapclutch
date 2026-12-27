vec4 effect(vec2 uv) {
  return blurred(uv, p_size * 0.08);
}
