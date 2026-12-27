vec4 effect(vec2 uv) {
  float since = p_every > 0.01 ? mod(time, p_every) : time;
  // Jumps in within a few pictures and glides back.
  float hit = smoothstep(0.0, 0.05, since) * exp(-max(since - 0.05, 0.0) * mix(14.0, 2.5, p_length));
  vec2 middle = global(vec2(p_x, p_y));
  float zoom = 1.0 + hit * p_amount * 0.6;
  vec2 v = uv - middle;
  float smear = hit * p_blur * 0.12;
  float start = hash(uv * resolution);
  vec4 sum = vec4(0.0);
  for (int i = 0; i < 12; i++) {
    float t = (float(i) + start) / 12.0;
    sum += picture(folded(middle + v / (zoom * (1.0 + smear * t))));
  }
  return sum / 12.0;
}
