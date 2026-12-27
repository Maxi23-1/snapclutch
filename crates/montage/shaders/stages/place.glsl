// Lays a picture onto an empty layer: cut, moved, sized, turned, mirrored and with round corners.
// Picture 0 is the source, and `extra` holds its size in pixels.
// p: cut (left, top, right, bottom), then flip x, flip y, corners

#define p_cut (u[4])
#define p_flip (u[5].xy)
#define p_corners (u[5].z)

vec4 sharp(vec2 at, vec2 size, vec2 low, vec2 high) {
  // A cubic curve that keeps edges crisp when a picture is enlarged.
  vec2 i = floor(at - 0.5) + 0.5;
  vec2 f = at - i;
  vec2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
  vec2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
  vec2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
  vec2 w3 = f * f * (-0.5 + 0.5 * f);
  vec2 w12 = w1 + w2;
  vec2 a = clamp(i - 1.0, low, high) / size;
  vec2 b = clamp(i + w2 / w12, low, high) / size;
  vec2 c = clamp(i + 2.0, low, high) / size;
  vec4 sum = picture(vec2(b.x, a.y)) * w12.x * w0.y
    + (picture(vec2(a.x, b.y)) * w0.x + picture(b) * w12.x + picture(vec2(c.x, b.y)) * w3.x) * w12.y
    + picture(vec2(b.x, c.y)) * w12.x * w3.y;
  float all = w12.x * w0.y + (w0.x + w12.x + w3.x) * w12.y + w12.x * w3.y;
  sum /= all;
  sum.a = clamp(sum.a, 0.0, 1.0);
  return vec4(clamp(sum.rgb, vec3(0.0), vec3(sum.a)), sum.a);
}

vec4 stage(vec2 uv) {
  vec2 p = local(uv);
  vec2 pixels = vec2(place.z, place.w) * resolution;
  vec2 half_size = pixels * 0.5;
  float corner = p_corners * min(half_size.x, half_size.y);
  float edge = clamp(0.5 - box((p - 0.5) * pixels, half_size, corner), 0.0, 1.0);
  if (edge <= 0.0) return vec4(0.0);

  p = clamp(p, 0.0, 1.0);
  p = mix(p, 1.0 - p, p_flip);
  vec2 size = extra.xy;
  vec2 from = p_cut.xy * size;
  vec2 cut = (1.0 - p_cut.xy - p_cut.zw) * size;
  vec2 at = from + p * cut;
  // Never read what was cut away, not even half a pixel of it.
  vec2 low = min(from + 0.5, from + cut * 0.5);
  vec2 high = max(from + cut - 0.5, from + cut * 0.5);
  vec2 step_size = cut / max(pixels, vec2(1.0));
  float reduced = max(step_size.x, step_size.y);
  if (reduced < 0.999) return sharp(at, size, low, high) * edge;
  if (reduced < 1.001) return picture(clamp(at, low, high) / size) * edge;

  // Smaller than the source: read all that falls onto this pixel, or it flickers when it moves.
  vec2 wide = rotated(vec2(1.0, 0.0), -turn) * step_size;
  vec2 tall = rotated(vec2(0.0, 1.0), -turn) * step_size;
  int count = int(clamp(ceil(reduced), 2.0, 6.0));
  vec4 sum = vec4(0.0);
  for (int y = 0; y < count; y++) {
    for (int x = 0; x < count; x++) {
      vec2 part = (vec2(float(x), float(y)) + 0.5) / float(count) - 0.5;
      sum += picture(clamp(at + wide * part.x + tall * part.y, low, high) / size);
    }
  }
  return sum / float(count * count) * edge;
}
