// A still picture. Its alpha is not multiplied in yet.

vec4 stage(vec2 uv) {
  vec4 c = picture(uv);
  return vec4(c.rgb * c.a, c.a);
}
