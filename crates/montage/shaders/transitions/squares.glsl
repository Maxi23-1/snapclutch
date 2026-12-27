vec4 effect(vec2 uv) {
  vec2 cells = vec2(floor(p_count * aspect() + 0.5), floor(p_count + 0.5));
  vec2 cell = floor(uv * cells);
  vec2 v = abs(fract(uv * cells) - 0.5) * 2.0;
  float order = mix(hash(cell + 3.0), dot(cell / cells, vec2(0.5)), p_order);
  float t = clamp((progress * 1.5 - order * 0.5), 0.0, 1.0);
  float edge = 3.0 * cells.y / resolution.y;
  float grown = smoothstep(max(v.x, v.y) - edge, max(v.x, v.y), t * (1.0 + edge));
  return mix(old_picture(uv), new_picture(uv), grown);
}
