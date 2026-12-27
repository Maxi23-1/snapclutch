vec4 effect(vec2 uv) {
  float t = time * p_speed * TAU * 0.5;
  float count = p_count * TAU;
  vec2 p = local(uv);
  vec2 off = vec2(sin(p.y * count + t), sin(p.x * count * shape() + t * 0.8)) * p_amount * 0.06;
  off *= p_direction < 0.5 ? vec2(1.0, 0.0) : p_direction < 1.5 ? vec2(0.0, 1.0) : vec2(0.7);
  return picture(folded(uv + off / vec2(aspect(), 1.0)));
}
