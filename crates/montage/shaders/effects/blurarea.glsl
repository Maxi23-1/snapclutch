vec4 effect(vec2 uv) {
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  vec2 size = vec2(p_width * shape(), p_height) * 0.5;
  float corner = p_round * min(size.x, size.y);
  float edge = 0.0015 + p_softness * 0.12;
  float in_area = 1.0 - smoothstep(-edge, edge, box(v, size, corner));
  in_area = p_outside > 0.5 ? 1.0 - in_area : in_area;
  vec4 c = picture(uv);
  if (in_area <= 0.0) return c;
  return mix(c, blurred(uv, p_amount * 0.05), in_area);
}
