vec4 effect(vec2 uv) {
  float frame = floor(time * (6.0 + 18.0 * p_speed));
  // Comes in bursts, not all the time.
  float burst = smoothstep(0.35, 0.65, noise(vec2(time * 3.1 * (0.4 + p_speed), 5.0)));
  float amount = p_amount * mix(1.0, burst, 1.0 - p_steady);
  vec2 at = uv;
  float shift = 0.0;
  for (int i = 0; i < 3; i++) {
    float rows = 5.0 + 11.0 * float(i * i);
    float row = floor(uv.y * rows + hash(vec2(frame, float(i))) * rows);
    float is_moved = step(1.0 - 0.32 * amount, hash(vec2(row, frame + float(i) * 31.0)));
    shift += is_moved * (hash(vec2(row + 9.0, frame)) - 0.5) * 0.2 * amount;
  }
  at.x += shift;
  // Blocks that show another part of the picture.
  vec2 cell = floor(uv * vec2(9.0 * aspect(), 12.0));
  float lost = step(1.0 - 0.07 * amount, hash(cell + frame * 3.0));
  at += lost * (vec2(hash(cell + frame), hash(cell - frame)) - 0.5) * 0.25;
  float split = (0.004 + abs(shift) * 0.35) * amount;
  vec4 a = picture(vec2(at.x + split, at.y));
  vec4 b = picture(at);
  vec4 c = picture(vec2(at.x - split, at.y));
  vec4 to = vec4(a.r, b.g, c.b, max(b.a, max(a.a, c.a) * step(0.001, amount)));
  vec3 rgb = straight(to);
  float line = step(0.5, fract(uv.y * 270.0));
  rgb *= 1.0 - 0.13 * amount * line;
  rgb += (hash(uv * vec2(480.0, 270.0) + frame) - 0.5) * 0.16 * amount;
  rgb = mix(rgb, rgb.gbr, lost * 0.55);
  return covered(rgb, to.a);
}
