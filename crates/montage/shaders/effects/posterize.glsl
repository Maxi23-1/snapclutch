vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  float steps = max(p_steps - 1.0, 1.0);
  // The brightness gets the steps, so that colours stay what they are.
  float light = max(rgb.r, max(rgb.g, rgb.b));
  float x = light * steps;
  float edge = max(p_softness * 0.5, 0.02);
  float to = (floor(x) + smoothstep(0.5 - edge, 0.5 + edge, fract(x))) / steps;
  vec3 even = rgb * (to / max(light, 0.001));
  return covered(mix(even, saturated(even, 1.35), 0.6), c.a);
}
