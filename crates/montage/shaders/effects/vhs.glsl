vec4 effect(vec2 uv) {
  float frame = floor(time * 30.0);
  vec2 at = uv;
  float row = floor(uv.y * 240.0);
  // The tape does not run evenly.
  at.x += (noise(vec2(row * 0.09, time * 9.0)) - 0.5) * 0.005 * p_amount;
  at.x += (hash(vec2(row, frame)) - 0.5) * 0.0016 * p_amount;
  // A crease that wanders over the picture, and the torn lines at the bottom.
  float crease = fract(time * 0.13);
  float near = exp(-pow((uv.y - crease * 1.3 + 0.15) * 26.0, 2.0)) * p_tracking;
  float foot = smoothstep(0.955, 1.0, uv.y) * p_tracking;
  at.x += near * (noise(vec2(row * 0.5, frame)) - 0.35) * 0.055 + foot * (0.035 + 0.05 * noise(vec2(row, frame)));
  vec4 c = picture(at);
  float alpha = max(c.a, picture(uv).a);
  // Sharp brightness, smeared colours that come late.
  float light = 0.0;
  vec3 tone = vec3(0.0);
  for (int i = 0; i < 9; i++) {
    float t = float(i) / 8.0;
    vec3 part = picture(at + vec2((t - 0.75) * 0.018 * p_amount, 0.001)).rgb;
    tone += (part - luma(part)) / 9.0;
    light += luma(picture(at + vec2((t - 0.5) * 0.0032 * p_amount, 0.0)).rgb) / 9.0;
  }
  vec3 rgb = vec3(light + (light - luma(picture(at + vec2(0.003, 0.0)).rgb)) * 0.55 * p_amount) + tone * mix(1.0, 1.25, p_amount);
  rgb = mix(rgb, rgb * vec3(1.02, 0.97, 1.0) * 0.93 + vec3(0.045, 0.03, 0.06), p_amount);
  rgb += (hash(vec2(uv.x * 420.0, row) + frame * 7.0) - 0.5) * 0.1 * p_noise;
  float spark = step(0.993 - 0.05 * near, hash(vec2(floor(uv.x * 90.0), row + frame * 3.0)));
  rgb += spark * (near + foot) * 0.65;
  rgb *= 1.0 - 0.09 * p_amount * step(0.5, fract(uv.y * 240.0));
  return covered(rgb, alpha);
}
