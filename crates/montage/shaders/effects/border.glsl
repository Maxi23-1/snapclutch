vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  float wide = p_width * 0.05;
  // Grows around whatever is seen: a clip, cut-out shapes or letters.
  float most = c.a;
  for (int ring = 1; ring <= 3; ring++) {
    float r = wide * float(ring) / 3.0;
    for (int i = 0; i < 20; i++) {
      float a = (float(i) + 0.33 * float(ring)) * TAU / 20.0;
      most = max(most, picture(uv + vec2(cos(a), sin(a)) * r / vec2(aspect(), 1.0)).a * inside(uv + vec2(cos(a), sin(a)) * r / vec2(aspect(), 1.0)));
    }
  }
  vec4 line = vec4(unpack(p_color), 1.0) * smoothstep(0.2, 0.8, most);
  return over(c, line);
}
