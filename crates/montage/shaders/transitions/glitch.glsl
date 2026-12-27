vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float strength = (1.0 - abs(t * 2.0 - 1.0)) * p_amount;
  float frame = floor(time * 24.0);
  float row = floor(uv.y * 14.0 + hash(vec2(frame, 3.0)) * 9.0);
  float thin = floor(uv.y * 90.0);
  float shift = step(1.0 - 0.75 * strength, hash(vec2(row, frame))) * (hash(vec2(row, frame + 5.0)) - 0.5) * 0.4 * strength;
  shift += (hash(vec2(thin, frame)) - 0.5) * 0.05 * strength;
  vec2 at = vec2(uv.x + shift, uv.y);
  vec2 cell = floor(uv * vec2(8.0 * aspect(), 10.0));
  float is_new = step(1.0 - t, hash(cell + frame) * 0.45 + hash(vec2(row, frame + 2.0)) * 0.45 + 0.05);
  is_new = t <= 0.0 ? 0.0 : t >= 1.0 ? 1.0 : is_new;
  vec2 split = vec2(0.03 * strength, 0.0);
  vec4 a = mix(old_picture(folded(at + split)), new_picture(folded(at + split)), is_new);
  vec4 b = mix(old_picture(folded(at)), new_picture(folded(at)), is_new);
  vec4 c = mix(old_picture(folded(at - split)), new_picture(folded(at - split)), is_new);
  vec4 to = vec4(a.r, b.g, c.b, max(b.a, max(a.a, c.a)));
  to.rgb += (hash(vec2(uv.x * 300.0, thin) + frame) - 0.5) * 0.25 * strength * to.a;
  return vec4(clamp(to.rgb, vec3(0.0), vec3(to.a)), to.a);
}
