vec2 tone(vec3 c) {
  return vec2(dot(c, vec3(-0.1146, -0.3854, 0.5)), dot(c, vec3(0.5, -0.4542, -0.0458)));
}
vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = straight(c);
  vec3 key = unpack(p_color);
  vec2 key_tone = tone(key);
  // Averages the colour a little, because videos store it at half the size.
  vec2 off = 1.0 / resolution;
  vec2 here = tone(rgb) * 0.4 + (tone(straight(picture(uv + vec2(off.x, 0.0)))) + tone(straight(picture(uv - vec2(off.x, 0.0))))
    + tone(straight(picture(uv + vec2(0.0, off.y)))) + tone(straight(picture(uv - vec2(0.0, off.y))))) * 0.15;
  float far = distance(here, key_tone);
  float alpha = smoothstep(p_range * 0.5, p_range * 0.5 + 0.02 + p_softness * 0.35, far);
  // Takes the shine of the screen off what stays.
  vec2 way = normalize(key_tone + 0.00001);
  float spill = max(dot(here, way), 0.0) * p_spill;
  vec2 fixed_tone = tone(rgb) - way * spill;
  float light = luma(rgb);
  vec3 to = vec3(light + 1.5748 * fixed_tone.y, light - 0.1873 * fixed_tone.x - 0.4681 * fixed_tone.y, light + 1.8556 * fixed_tone.x);
  if (p_show > 0.5) return vec4(vec3(alpha) * c.a, c.a);
  return covered(to, c.a * alpha);
}
