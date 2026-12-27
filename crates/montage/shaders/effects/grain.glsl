vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  float frame = floor(time * 24.0);
  vec2 at = uv * vec2(aspect(), 1.0) * 1080.0 / max(p_size, 0.5) + vec2(hash(vec2(frame, 1.0)), hash(vec2(frame, 2.0))) * 997.0;
  float a = noise(at) + noise(at * 1.9 + 31.0) - 1.0;
  float r = noise(at + 211.0) + noise(at * 1.9 + 77.0) - 1.0;
  float b = noise(at + 419.0) + noise(at * 1.9 + 113.0) - 1.0;
  vec3 dirt = mix(vec3(a), vec3(r, a, b), p_color);
  // Film shows it most in the middle tones.
  float light = luma(rgb);
  float much = 0.35 + 1.3 * light * (1.0 - light) * 2.0;
  return covered(rgb + dirt * p_amount * 0.26 * much, c.a);
}
