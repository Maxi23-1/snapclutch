vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float amount = p_amount;
  if (amount >= 0.0) {
    // An S around the middle, so that black and white keep their detail.
    vec3 x = clamp(rgb, 0.0, 1.0);
    float power = 1.0 + amount * 1.6;
    vec3 t = step(vec3(p_middle), x);
    vec3 low = p_middle * pow(x / p_middle, vec3(power));
    vec3 high = 1.0 - (1.0 - p_middle) * pow((1.0 - x) / (1.0 - p_middle), vec3(power));
    rgb = mix(low, high, t);
  } else {
    rgb = mix(rgb, vec3(p_middle), -amount * 0.9);
  }
  return covered(rgb, c.a);
}
