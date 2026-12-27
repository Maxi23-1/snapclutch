vec4 effect(vec2 uv) {
  vec2 way = vec2(cos(p_angle), sin(p_angle));
  float x = dot((uv - 0.5) * vec2(aspect(), 1.0), way);
  float all = 0.5 * (abs(way.x) * aspect() + abs(way.y));
  float at = (x / all * 0.5 + 0.5);
  // One after the other.
  float strip = at * floor(p_count + 0.5);
  float late = floor(strip) / floor(p_count + 0.5);
  float t = clamp(progress * 1.6 - late * 0.6, 0.0, 1.0);
  float edge = floor(p_count + 0.5) / (2.0 * all * resolution.y);
  return mix(new_picture(uv), old_picture(uv), smoothstep(t * (1.0 + edge) - edge, t * (1.0 + edge), fract(strip)));
}
