vec4 effect(vec2 uv) {
  vec2 v = uv * vec2(aspect(), 1.0);
  float paper = clouds(v * 3.2 + 3.0) * 0.72 + clouds(v * 13.0) * 0.28;
  paper = clamp((paper - 0.22) / 0.56, 0.0, 1.0);
  float t = progress * 1.3 - 0.15;
  float far = paper - t;
  vec4 c = far > 0.0 ? old_picture(uv) : new_picture(uv);
  float char_edge = smoothstep(0.13, 0.0, far) * step(0.0, far);
  c.rgb *= 1.0 - 0.93 * char_edge;
  float fire = exp(-pow(far * 55.0, 2.0)) + 0.45 * exp(-pow((far - 0.016) * 26.0, 2.0));
  fire *= 0.75 + 0.5 * noise(v * 20.0 + vec2(0.0, time * 6.0));
  fire *= smoothstep(0.0, 0.06, progress) * (1.0 - smoothstep(0.94, 1.0, progress));
  vec3 light = unpack(p_color) * fire * 1.15 + vec3(0.9, 0.7, 0.35) * pow(max(fire, 0.0), 4.0) * 0.28;
  float alpha = max(c.a, clamp(fire, 0.0, 1.0));
  return vec4(clamp(c.rgb + light, vec3(0.0), vec3(alpha)), alpha);
}
