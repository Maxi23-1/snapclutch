#version 450 core

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;
layout(set = 0, binding = 0, std140) uniform Data { vec4 u[8]; };
layout(set = 0, binding = 1) uniform sampler linear_sampler;
layout(set = 0, binding = 2) uniform texture2D t0;
layout(set = 0, binding = 3) uniform texture2D t1;
layout(set = 0, binding = 4) uniform texture2D t2;
layout(set = 0, binding = 5) uniform texture2D t3;

vec4 read(int which, vec2 uv, float level) {
  if (which == 0) return textureLod(sampler2D(t0, linear_sampler), uv, 0.0);
  if (which == 1) return textureLod(sampler2D(t1, linear_sampler), uv, 0.0);
  if (which == 2) return textureLod(sampler2D(t2, linear_sampler), uv, level);
  return textureLod(sampler2D(t3, linear_sampler), uv, level);
}
