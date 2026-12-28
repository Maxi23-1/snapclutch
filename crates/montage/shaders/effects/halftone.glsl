vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  float size = p_size / 1080.0;
  vec2 v = rotated((uv - 0.5) * vec2(aspect(), 1.0), 0.45) / size;
  vec2 cell = floor(v) + 0.5;
  vec2 middle = rotated(cell * size, -0.45) / vec2(aspect(), 1.0) + 0.5;
  vec3 rgb = straight(picture(middle));
  float light = clamp(luma(rgb), 0.0, 1.0);
  // Bright places keep small dots, and only deep shadows are closed.
  float radius = sqrt(1.0 - pow(light, 0.6)) * 0.86;
  float soft_edge = 0.75 / (size * resolution.y);
  float dot_here = 1.0 - smoothstep(radius - soft_edge, radius + soft_edge, length(v - cell));
  vec3 paper = mix(vec3(0.97, 0.95, 0.9), clamp(saturated(pow(rgb, vec3(0.7)), 1.45) * 1.08 + 0.08, 0.0, 1.0), p_color);
  vec3 ink = mix(vec3(0.06, 0.05, 0.08), saturated(rgb, 1.3) * 0.55, p_color);
  return covered(mix(straight(c), mix(paper, ink, dot_here), p_amount), c.a);
}
