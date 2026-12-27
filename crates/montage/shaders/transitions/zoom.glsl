vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float speed = t * (1.0 - t) * 4.0;
  float way = p_out > 0.5 ? -1.0 : 1.0;
  // Both go the same way, and are only seen while they are fast.
  float one = exp2(way * t * t * 2.6);
  float two = exp2(-way * (1.0 - t) * (1.0 - t) * 2.6);
  float start = hash(uv * resolution);
  vec4 sum = vec4(0.0);
  float share = smoothstep(0.4, 0.6, t);
  for (int i = 0; i < 16; i++) {
    float smear = 1.0 + (float(i) + start) / 16.0 * 0.3 * speed * p_blur;
    vec2 v = (uv - 0.5) / smear;
    sum += mix(old_picture(folded(v / one + 0.5)), new_picture(folded(v / two + 0.5)), share);
  }
  return sum / 16.0;
}
