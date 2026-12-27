// The background made of a blurred copy of a picture. Its layer has the picture filling the canvas.

vec4 stage(vec2 uv) {
  vec4 c = blurred(uv, 0.045);
  vec3 rgb = saturated(c.rgb, 1.15) * 0.62;
  return vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
