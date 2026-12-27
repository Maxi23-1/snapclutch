vec4 back_side(vec2 at, float light) {
  vec4 c = old_picture(at);
  return vec4(mix(c.rgb, vec3(0.94, 0.93, 0.9) * c.a, 0.78) * light, c.a);
}
vec4 effect(vec2 uv) {
  // The page bends around a cylinder that moves to the left, and lies flat again behind it.
  float radius = 0.1;
  float tilt = 0.35 * (1.0 - progress);
  vec2 way = vec2(cos(tilt), sin(tilt));
  vec2 square = vec2(aspect(), 1.0);
  float reach = 0.5 * (aspect() * way.x + way.y);
  float line = mix(reach, -reach - radius, progress);
  float far = dot((uv - 0.5) * square, way) - line;
  if (far > radius) {
    vec4 below = new_picture(uv);
    below.rgb *= 1.0 - 0.5 * exp(-(far - radius) * 12.0) * (1.0 - smoothstep(0.9, 1.0, progress));
    return below;
  }
  if (far > 0.0) {
    float angle = asin(far / radius);
    vec2 back = uv + way * (radius * (PI - angle) - far) / square;
    if (inside(back) > 0.5) return back_side(back, 0.62 + 0.38 * cos(angle));
    vec2 front = uv + way * (radius * angle - far) / square;
    if (inside(front) > 0.5) {
      vec4 c = old_picture(front);
      return vec4(c.rgb * (0.5 + 0.5 * cos(angle)), c.a);
    }
    return new_picture(uv) * vec4(vec3(0.6), 1.0);
  }
  vec2 back = uv + way * (radius * PI - 2.0 * far) / square;
  if (inside(back) > 0.5) return back_side(back, 1.0);
  // The part that lies above throws a shadow.
  float past = max(max(back.x - 1.0, back.y - 1.0), -back.y);
  vec4 c = old_picture(uv);
  c.rgb *= 1.0 - 0.35 * exp(-max(past, 0.0) * 14.0) * smoothstep(0.0, 0.08, progress);
  return c;
}
