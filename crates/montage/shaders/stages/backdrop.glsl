// The background made of a blurred copy of a picture. Its layer has the picture filling the canvas.
// p: how strong the blur is, 0 to 1

vec4 stage(vec2 uv) {
  vec4 c = blurred(uv, u[4].x * 0.09);
  vec3 rgb = saturated(c.rgb, 1.15) * 0.62;
  return vec4(clamp(rgb, 0.0, 1.0), 1.0);
}
