vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  float radius = p_size * 0.5;
  float r = length(v);
  float pixel = 1.0 / resolution.y;
  // It shows what is under its middle, or what is somewhere else.
  vec2 from = mix(vec2(p_x, p_y), vec2(p_from_x, p_from_y), step(0.5, p_elsewhere));
  float bend = mix(1.0, 0.82 + 0.18 * r / max(radius, 0.001), p_glass);
  vec4 near = picture(global(clamp(from + v / p_zoom / bend / vec2(shape(), 1.0), 0.0, 1.0)));
  float ring = p_ring * 0.012;
  float shade = exp(-max(r - radius - ring, 0.0) * 42.0) * 0.5 * step(radius, r);
  vec4 to = vec4(c.rgb * (1.0 - shade), c.a);
  vec4 frame = vec4(unpack(p_color), 1.0);
  to = mix(to, frame, 1.0 - smoothstep(radius + ring - pixel, radius + ring + pixel, r));
  return mix(to, near, 1.0 - smoothstep(radius - pixel, radius + pixel, r));
}
