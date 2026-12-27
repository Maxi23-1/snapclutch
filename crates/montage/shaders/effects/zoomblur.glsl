vec4 effect(vec2 uv) {
  vec2 middle = global(vec2(p_x, p_y));
  vec2 way = (middle - uv) * p_amount * 0.45;
  float start = hash(uv * resolution) - 0.5;
  vec4 sum = vec4(0.0);
  float all = 0.0;
  for (int i = 0; i < 28; i++) {
    float t = (float(i) + 0.5 + start) / 28.0;
    float weight = 1.0 - 0.7 * t;
    sum += picture(uv + way * t) * weight;
    all += weight;
  }
  return sum / all;
}
