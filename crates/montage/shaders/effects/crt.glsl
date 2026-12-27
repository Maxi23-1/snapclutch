vec4 effect(vec2 uv) {
  vec2 p = local(uv) * 2.0 - 1.0;
  // Bulges like old glass.
  vec2 q = p * (1.0 + p_curve * 0.14 * vec2(p.y * p.y, p.x * p.x));
  float edge = box(q, vec2(1.0), 0.06 * p_curve);
  float glass = 1.0 - smoothstep(-0.008, 0.002, edge);
  vec2 at = global(q * 0.5 + 0.5);
  vec4 c = picture(at);
  vec3 rgb = straight(c);
  rgb.r = mix(rgb.r, picture(at + vec2(0.0011, 0.0)).r, 0.8);
  rgb.b = mix(rgb.b, picture(at - vec2(0.0011, 0.0)).b, 0.8);
  vec3 lin = to_linear(rgb);
  lin += to_linear(straight(blurred(at, 0.006))) * 0.35;
  float lines = mix(240.0, 480.0, p_fine);
  float beam = 0.5 + 0.5 * cos((at.y * lines + 0.5) * TAU);
  float bright = luma(lin);
  lin *= mix(1.0, mix(0.28, 1.35, pow(beam, mix(1.5, 0.6, clamp(bright, 0.0, 1.0)))), p_lines);
  // Stripes of red, green and blue phosphor.
  float x = fract(at.x * lines * aspect() * 0.75) * 3.0;
  vec3 mask = clamp(1.6 - abs(x - vec3(0.5, 1.5, 2.5)) * 1.3, 0.0, 1.0);
  mask = max(mask, clamp(1.6 - abs(x - vec3(3.5, 4.5, -0.5)) * 1.3, 0.0, 1.0));
  lin *= mix(vec3(1.0), 0.45 + mask * 0.95, p_lines * 0.55);
  lin *= 1.0 - 0.45 * dot(p, p) * 0.5 * p_curve;
  lin *= 1.0 + 0.025 * sin(time * 50.0);
  float alpha = max(c.a, picture(uv).a);
  return covered(to_gamma(lin * 1.12) * glass, alpha);
}
