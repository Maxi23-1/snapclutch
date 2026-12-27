vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  vec2 way = side(p_side);
  // A camera that turns quickly: three pictures wide, with the smear of that speed.
  float eased = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
  float speed = 30.0 * t * t * (t - 1.0) * (t - 1.0) / 1.875;
  float far = eased * 3.0;
  float start = hash(uv * resolution);
  vec4 sum = vec4(0.0);
  for (int i = 0; i < 26; i++) {
    float smear = ((float(i) + start) / 26.0 - 0.5) * speed * 0.55 * p_blur;
    float at = far + smear;
    vec2 p = folded(uv - way * at);
    sum += at < 1.5 ? old_picture(p) : new_picture(folded(uv - way * (at - 3.0)));
  }
  return sum / 26.0;
}
