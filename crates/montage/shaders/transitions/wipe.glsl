vec4 effect(vec2 uv) {
  vec2 way = vec2(cos(p_angle), sin(p_angle));
  // Every angle begins and ends exactly in a corner.
  float reach = abs(way.x) + abs(way.y);
  float x = dot(uv - 0.5, way) / reach + 0.5;
  float edge = 0.002 + p_softness * 0.4;
  float t = progress * (1.0 + edge);
  return mix(new_picture(uv), old_picture(uv), smoothstep(t - edge, t, x));
}
