vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec3 rgb = clamp(straight(c), 0.0, 1.0);
  vec3 to = saturated(rgb, 0.72);
  // Faded film: every colour has its own curve, and black is not black any more.
  to = pow(to, vec3(0.88, 0.98, 1.12)) * vec3(0.93, 0.89, 0.76) + vec3(0.075, 0.055, 0.085);
  to = mix(to, to * vec3(1.05, 0.98, 0.86), smoothstep(0.4, 1.0, luma(rgb)));
  vec2 p = local(uv) - 0.5;
  to *= 1.0 - 0.38 * smoothstep(0.35, 0.95, length(p) * 1.35);
  return covered(mix(rgb, to, p_amount), c.a);
}
