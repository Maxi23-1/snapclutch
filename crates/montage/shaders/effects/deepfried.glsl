vec4 effect(vec2 uv) {
  float amount = p_amount;
  // Bad compression: colours in large blocks and brightness in small ones.
  float rows = mix(1080.0, 135.0, p_blocks);
  vec2 cells = vec2(rows * aspect(), rows);
  vec2 cell = (floor(uv * cells) + 0.5) / cells;
  vec4 c = mix(picture(uv), picture(cell), 0.55 * p_blocks);
  vec3 rgb = straight(c);
  vec2 off = vec2(0.0032) / vec2(aspect(), 1.0);
  vec3 around = straight(picture(uv - vec2(off.x, 0.0))) + straight(picture(uv + vec2(off.x, 0.0)))
    + straight(picture(uv - vec2(0.0, off.y))) + straight(picture(uv + vec2(0.0, off.y)));
  rgb += (rgb - around * 0.25) * 2.6 * amount;
  rgb = mix(rgb, vec3(luma(rgb)) + (rgb - luma(rgb)) * 2.6, amount);
  rgb = (rgb - 0.42) * (1.0 + 1.5 * amount) + 0.48;
  rgb *= mix(vec3(1.0), vec3(1.22, 0.96, 0.62), amount);
  float steps = mix(64.0, 7.0, amount);
  rgb = mix(rgb, floor(clamp(rgb, 0.0, 1.0) * steps + 0.5) / steps, 0.6 * amount);
  rgb += (hash(uv * resolution + floor(time * 15.0)) - 0.5) * 0.14 * amount;
  return covered(rgb, c.a);
}
