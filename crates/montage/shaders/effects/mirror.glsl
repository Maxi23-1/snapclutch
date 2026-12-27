vec4 effect(vec2 uv) {
  vec2 p = local(uv);
  if (p.x < 0.0 || p.x > 1.0 || p.y < 0.0 || p.y > 1.0) return picture(uv);
  float line = p_line;
  if (p_side < 0.5) p.x = line - abs(p.x - line);
  else if (p_side < 1.5) p.x = line + abs(p.x - line);
  else if (p_side < 2.5) p.y = line - abs(p.y - line);
  else if (p_side < 3.5) p.y = line + abs(p.y - line);
  else p = line - abs(p - line);
  return picture(global(folded(p)));
}
