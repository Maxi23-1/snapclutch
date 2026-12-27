#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;

in vec2 v_uv;
out vec4 o_color;
uniform vec4 u[8];
uniform sampler2D t0;
uniform sampler2D t1;
uniform sampler2D t2;
uniform sampler2D t3;

// Whole numbers name the pictures. 0 and 1 are what comes in, 2 and 3 are smaller, blurred copies of them.
vec4 read(int which, vec2 uv, float level) {
  if (which == 0) return textureLod(t0, uv, 0.0);
  if (which == 1) return textureLod(t1, uv, 0.0);
  if (which == 2) return textureLod(t2, uv, level);
  return textureLod(t3, uv, level);
}
