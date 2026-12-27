float grey(vec2 uv) { return luma(picture(uv).rgb); }
vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 off = vec2(p_width / 1080.0) / vec2(aspect(), 1.0);
  float a = grey(uv + vec2(-off.x, -off.y));
  float b = grey(uv + vec2(0.0, -off.y));
  float d = grey(uv + vec2(off.x, -off.y));
  float e = grey(uv + vec2(-off.x, 0.0));
  float f = grey(uv + vec2(off.x, 0.0));
  float g = grey(uv + vec2(-off.x, off.y));
  float h = grey(uv + vec2(0.0, off.y));
  float i = grey(uv + vec2(off.x, off.y));
  vec2 slope = vec2(d + 2.0 * f + i - a - 2.0 * e - g, g + 2.0 * h + i - a - 2.0 * b - d);
  float line = smoothstep(0.12, 0.75, length(slope) * (0.6 + 1.6 * p_amount));
  vec3 rgb = straight(c);
  vec3 to = mix(rgb * (1.0 - p_dark), unpack(p_color), line);
  return covered(to, c.a);
}
