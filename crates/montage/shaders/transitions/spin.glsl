vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float speed = t * (1.0 - t) * 4.0;
  float way = p_back > 0.5 ? -1.0 : 1.0;
  float angle = way * p_angle * (t < 0.5 ? 4.0 * t * t * t : 4.0 * (t - 1.0) * squared(t - 1.0));
  float zoom = 1.0 + 0.35 * speed;
  float start = hash(uv * resolution);
  vec2 v = (uv - 0.5) * vec2(aspect(), 1.0) / zoom;
  vec4 sum = vec4(0.0);
  for (int i = 0; i < 20; i++) {
    float smear = ((float(i) + start) / 20.0 - 0.5) * 0.4 * speed * speed * p_blur;
    vec2 at = folded(rotated(v, -angle + smear) / vec2(aspect(), 1.0) + 0.5);
    sum += t < 0.5 ? old_picture(at) : new_picture(at);
  }
  return sum / 20.0;
}
