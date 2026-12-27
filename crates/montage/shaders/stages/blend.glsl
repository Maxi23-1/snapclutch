// Puts a layer onto the canvas. Picture 0 is the canvas so far, picture 1 the layer.
// p: opacity, blend mode in the order of `Blend`

#define p_opacity (u[4].x)
#define p_mode (u[4].y)

vec3 soft_light(vec3 low, vec3 top) {
  vec3 curve = mix(sqrt(low), ((16.0 * low - 12.0) * low + 4.0) * low, step(low, vec3(0.25)));
  vec3 darker = low - (1.0 - 2.0 * top) * low * (1.0 - low);
  vec3 lighter = low + (2.0 * top - 1.0) * (curve - low);
  return mix(lighter, darker, step(top, vec3(0.5)));
}

vec4 stage(vec2 uv) {
  vec4 below = read(0, uv, 0.0);
  vec4 layer = read(1, uv, 0.0) * p_opacity;
  int mode = int(p_mode + 0.5);
  if (mode == 0) return over(layer, below);
  if (mode == 1) return vec4(min(below.rgb + layer.rgb, vec3(1.0)), max(below.a, layer.a));
  vec3 low = straight(below);
  vec3 top = straight(layer);
  vec3 mixed = top;
  if (mode == 2) mixed = low * top;
  else if (mode == 3) mixed = low + top - low * top;
  else if (mode == 4) mixed = mix(2.0 * low * top, 1.0 - 2.0 * (1.0 - low) * (1.0 - top), step(vec3(0.5), low));
  else if (mode == 5) mixed = soft_light(low, top);
  else if (mode == 6) mixed = max(low, top);
  else if (mode == 7) mixed = min(low, top);
  else mixed = abs(low - top);
  // Where there is nothing below, the layer is seen as it is.
  mixed = mix(top, mixed, below.a);
  return over(vec4(mixed * layer.a, layer.a), below);
}
