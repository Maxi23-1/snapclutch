vec4 effect(vec2 uv) {
  vec2 way = vec2(cos(p_angle), sin(p_angle)) * p_length * 0.25 / vec2(aspect(), 1.0);
  float start = hash(uv * resolution) - 0.5;
  vec4 sum = vec4(0.0);
  float all = 0.0;
  for (int i = 0; i < 28; i++) {
    float t = (float(i) + 0.5 + start) / 28.0 - 0.5;
    float weight = 1.0 - 1.2 * abs(t);
    sum += picture(uv + way * t) * weight;
    all += weight;
  }
  return sum / all;
}
