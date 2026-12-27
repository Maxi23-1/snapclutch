// Where a ray from the eye meets a side of the cube that is turned by `angle`, as a place on that side.
vec3 meet(vec2 v, float angle, float half_width) {
  float eye = 2.2;
  vec3 ray = vec3(v, -eye);
  vec3 normal = vec3(sin(angle), 0.0, cos(angle));
  vec3 from = vec3(0.0, 0.0, eye + half_width);
  float down = dot(ray, normal);
  if (down > -0.0001) return vec3(-1.0);
  float far = (half_width - dot(from, normal)) / down;
  vec3 hit = from + ray * far;
  float x = dot(hit, vec3(cos(angle), 0.0, -sin(angle)));
  return vec3(x / (2.0 * half_width) + 0.5, hit.y + 0.5, 1.0);
}
vec4 effect(vec2 uv) {
  float t = clamp(progress, 0.0, 1.0);
  float way = p_back > 0.5 ? -1.0 : 1.0;
  float half_width = aspect() * 0.5;
  float back = 1.0 + 0.28 * sin(t * PI);
  vec2 v = (uv - 0.5) * vec2(aspect(), 1.0) * back;
  vec4 c = vec4(0.0, 0.0, 0.0, 1.0) * max(old_picture(vec2(0.5)).a, new_picture(vec2(0.5)).a) * sin(t * PI);
  vec3 a = meet(v, -way * t * PI * 0.5, half_width);
  vec3 b = meet(v, way * (1.0 - t) * PI * 0.5, half_width);
  if (a.z > 0.0 && inside(a.xy) > 0.5 && t < 1.0) {
    c = old_picture(a.xy);
    c.rgb *= 1.0 - 0.6 * t;
  }
  if (b.z > 0.0 && inside(b.xy) > 0.5 && t > 0.0) {
    vec4 d = new_picture(b.xy);
    d.rgb *= 0.4 + 0.6 * t;
    c = over(d, c * (1.0 - d.a));
  }
  return c;
}
