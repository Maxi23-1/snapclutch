vec4 effect(vec2 uv) {
  vec4 c = picture(uv);
  vec2 v = (local(uv) - vec2(p_x, p_y)) * vec2(shape(), 1.0);
  float r = length(v);
  float turned = (atan(v.y, v.x) + PI) / TAU;
  float frame = floor(time * 14.0);
  float ink = 0.0;
  for (int i = 0; i < 2; i++) {
    float count = floor((50.0 + 70.0 * float(i)) * (0.4 + 1.2 * p_density));
    float x = turned * count;
    float cell = floor(x);
    vec2 seed = vec2(mod(cell, count), frame + float(i) * 57.0);
    float is_there = step(hash(seed + 3.0), 0.35 + 0.4 * p_density);
    float start = p_size * 0.62 + hash(seed) * 0.4;
    float wide = 0.48 * smoothstep(start, start + 0.65, r) * (0.35 + 0.65 * hash(seed + 11.0));
    float edge = count / (TAU * max(r, 0.01) * resolution.y);
    ink = max(ink, is_there * (1.0 - smoothstep(wide - edge, wide + edge, abs(fract(x) - 0.5))) * step(start, r));
  }
  return covered(mix(straight(c), unpack(p_color), ink * p_amount), c.a);
}
