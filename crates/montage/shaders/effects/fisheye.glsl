vec4 effect(vec2 uv) {
  vec2 p = local(uv);
  vec2 v = (p - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  float edge = length(vec2(shape(), 1.0)) * 0.5;
  float r = length(v) / edge;
  float a = p_amount;
  // The corner stays where it is, so nothing empty comes in.
  float to = a >= 0.0 ? mix(r, r * r * (1.7 - 0.7 * r) , a * 0.85) : mix(r, sqrt(max(r, 0.0)), -a * 0.6);
  vec2 q = vec2(p_x, p_y) + v * (r > 0.0001 ? to / r : 1.0) / vec2(shape(), 1.0);
  return picture(global(clamp(q, 0.0, 1.0)));
}
