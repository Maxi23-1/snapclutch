vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 light = vec3(0.0);
  vec3 tint = unpack(p_color);
  for (int i = 0; i < 3; i++) {
    float layer = float(i);
    float cells = mix(5.0, 16.0, p_density) * (1.0 + layer * 0.6);
    vec2 v = uv * vec2(aspect(), 1.0) * cells;
    v.y += time * p_speed * (0.6 + 0.5 * layer);
    v.x += sin(time * 0.5 + layer * 2.0) * 0.35 * p_speed;
    vec2 cell = floor(v);
    vec2 at = v - cell - 0.5 - (vec2(hash(cell + layer * 17.0), hash(cell + 51.0 + layer)) - 0.5) * 0.7;
    float pulse = 0.5 + 0.5 * sin(time * (2.0 + 4.0 * hash(cell + 5.0)) + hash(cell + 9.0) * TAU);
    float size = (0.018 + 0.05 * hash(cell + 23.0)) * p_size * 2.0;
    float r = length(at);
    float star = size * size / (r * r + size * size * 0.15) * smoothstep(0.32, 0.05, r);
    light += tint * min(star, 3.0) * pulse * pulse * step(0.45, hash(cell + 77.0)) * (1.0 - layer * 0.25);
  }
  vec3 rgb = straight(c);
  return covered(1.0 - (1.0 - rgb) * exp(-light * p_amount), c.a);
}
