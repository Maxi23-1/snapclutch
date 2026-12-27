vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 p = local(uv);
  p.x *= shape();
  float t = time * p_speed;
  // Two soft bodies of light that wander along the edge.
  vec2 bend = vec2(clouds(p * 0.9 + vec2(t * 0.12, 4.0)), clouds(p * 0.9 + vec2(9.0, t * 0.1))) - 0.5;
  vec2 q = p + bend * 0.7;
  vec2 one = vec2(shape() * (0.04 + 0.12 * sin(t * 0.37)), 0.25 + 0.3 * sin(t * 0.23 + 1.0));
  vec2 two = vec2(shape() * (0.98 + 0.08 * sin(t * 0.31 + 2.0)), 0.7 + 0.3 * sin(t * 0.29));
  float a = exp(-3.2 * dot(q - one, q - one));
  float b = exp(-4.0 * dot(q - two, q - two));
  float pulse = 0.82 + 0.18 * noise(vec2(t * 1.7, 3.0));
  vec3 first = unpack(p_color);
  vec3 tone = to_hsv(first);
  vec3 second = from_hsv(vec3(fract(tone.x + 0.93), tone.y, 1.0));
  vec3 light = (first * a * 1.15 + second * b * 0.8 + vec3(1.0, 0.85, 0.6) * a * a * 0.45) * pulse * p_amount;
  vec3 rgb = straight(c);
  return covered(1.0 - (1.0 - rgb) * (1.0 - clamp(light, 0.0, 1.0)), c.a);
}
