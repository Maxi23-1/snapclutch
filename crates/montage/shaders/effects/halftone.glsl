vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  float size = p_size / 1080.0;
  vec2 v = rotated((uv - 0.5) * vec2(aspect(), 1.0), 0.45) / size;
  vec2 cell = floor(v) + 0.5;
  vec2 middle = rotated(cell * size, -0.45) / vec2(aspect(), 1.0) + 0.5;
  vec3 rgb = straight(picture(middle));
  float light = luma(rgb);
  float radius = sqrt(1.0 - light) * 0.72;
  float soft_edge = 0.75 / (size * resolution.y);
  float dot_here = 1.0 - smoothstep(radius - soft_edge, radius + soft_edge, length(v - cell));
  vec3 paper = mix(vec3(0.97, 0.95, 0.9), clamp(saturated(rgb, 1.5) * 1.25 + 0.15, 0.0, 1.0), p_color);
  vec3 ink = mix(vec3(0.06, 0.05, 0.08), rgb * 0.35, p_color * 0.7);
  return covered(mix(straight(c), mix(paper, ink, dot_here), p_amount), c.a);
}
