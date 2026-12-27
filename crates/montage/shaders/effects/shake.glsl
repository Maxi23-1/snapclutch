vec2 wander(float t, float row) {
  return vec2(noise(vec2(t, row)), noise(vec2(t, row + 7.0))) + 0.5 * vec2(noise(vec2(t * 2.3, row + 13.0)), noise(vec2(t * 2.3, row + 19.0))) - 0.75;
}
vec4 effect(vec2 uv) {
  // Dies away after each beat if it is wanted.
  float since = p_every > 0.01 ? mod(time, p_every) : time;
  float left = p_fade > 0.01 ? exp(-since * 4.0 * p_fade) : 1.0;
  float t = time * p_speed;
  float strength = p_amount * left;
  vec2 move = wander(t, 1.0) * vec2(0.09, 0.09 * aspect()) * strength;
  float angle = wander(t, 40.0).x * 0.12 * strength * p_turn;
  // A little closer, so that the edges are seen less.
  vec2 v = (uv - place.xy) * vec2(aspect(), 1.0) / (1.0 + 0.09 * strength);
  vec2 at = rotated(v, angle) / vec2(aspect(), 1.0) + place.xy + move;
  if (p_blur < 0.01) return picture(folded(at));
  vec2 way = (wander(t + 0.02 * p_speed, 1.0) - wander(t - 0.02 * p_speed, 1.0)) * vec2(0.09, 0.09 * aspect()) * strength * p_blur;
  vec4 sum = vec4(0.0);
  float start = hash(uv * resolution);
  for (int i = 0; i < 10; i++) sum += picture(folded(at + way * ((float(i) + start) / 10.0 - 0.5)));
  return sum / 10.0;
}
