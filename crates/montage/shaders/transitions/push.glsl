vec4 effect(vec2 uv) {
  vec2 way = side(p_side);
  vec2 at = uv + way * (1.0 - progress);
  vec2 back = uv - way * progress;
  return new_picture(at) * inside(at) + old_picture(back) * inside(back) * (1.0 - inside(at));
}
