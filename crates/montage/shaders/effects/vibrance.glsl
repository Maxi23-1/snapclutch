vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float range = max(rgb.r, max(rgb.g, rgb.b)) - min(rgb.r, min(rgb.g, rgb.b));
  // Pale colours get the most, and skin less than the rest.
  float skin = clamp(1.0 - abs(to_hsv(rgb).x - 0.07) * 14.0, 0.0, 1.0);
  float gain = p_amount * (1.0 - range) * (1.0 - 0.5 * skin * step(0.0, p_amount));
  return covered(saturated(rgb, 1.0 + gain * 1.4), c.a);
}
