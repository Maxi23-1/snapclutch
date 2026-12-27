vec4 effect(vec2 uv) {
  vec2 p = local(uv);
  vec2 v = (p - 0.5) * vec2(shape(), 1.0);
  float part = TAU / (2.0 * floor(p_sides + 0.5));
  float angle = atan(v.y, v.x) + p_angle + time * p_speed;
  angle = abs(mod(angle, 2.0 * part) - part);
  vec2 q = vec2(cos(angle), sin(angle)) * length(v) / p_zoom;
  vec2 to = folded(q / vec2(shape(), 1.0) + 0.5);
  return picture(global(to)) * step(0.0001, picture(uv).a);
}
