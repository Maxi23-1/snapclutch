vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 off = vec2(p_size / 1080.0) / vec2(aspect(), 1.0);
  vec4 n = picture(uv - vec2(0.0, off.y));
  vec4 s1 = picture(uv + vec2(0.0, off.y));
  vec4 w = picture(uv - vec2(off.x, 0.0));
  vec4 e = picture(uv + vec2(off.x, 0.0));
  vec3 low = min(c.rgb, min(min(n.rgb, s1.rgb), min(w.rgb, e.rgb)));
  vec3 high = max(c.rgb, max(max(n.rgb, s1.rgb), max(w.rgb, e.rgb)));
  float detail = luma(c.rgb) - luma(n.rgb + s1.rgb + w.rgb + e.rgb) * 0.25;
  // Never far beyond what is around it, so edges get no halo.
  vec3 room = (high - low) * 0.18 + 0.004;
  vec3 rgb = clamp(c.rgb + detail * p_amount * 2.6, low - room, high + room);
  return vec4(clamp(rgb, vec3(0.0), vec3(c.a)), c.a);
}
