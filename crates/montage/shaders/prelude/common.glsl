
// What every shader gets. Pictures are premultiplied and gamma encoded, as they come from a video.
// `uv` goes from 0,0 at the top left of the canvas to 1,1 at the bottom right.

#define resolution (u[0].xy)
#define pass_index (u[0].z)
#define blur_levels (u[0].w)
#define time (u[1].x)
#define duration (u[1].y)
#define progress (u[1].z)
#define turn (u[1].w)
#define place (u[2])
#define extra (u[3])

const float PI = 3.14159265;
const float TAU = 6.28318531;

// `pow` has no answer for numbers below 0, and some cards then draw nothing at all.
float squared(float x) { return x * x; }

float aspect() { return resolution.x / resolution.y; }

vec2 rotated(vec2 v, float angle) {
  float c = cos(angle);
  float s1 = sin(angle);
  return vec2(v.x * c - v.y * s1, v.x * s1 + v.y * c);
}

// Clips can lie anywhere on the canvas. `local` turns a place on the canvas into one on the clip, where 0,0
// is its own top left corner, and `global` goes back. For a clip that fills the canvas both change nothing.
vec2 local(vec2 uv) {
  vec2 v = rotated((uv - place.xy) * vec2(aspect(), 1.0), -turn);
  return v / max(vec2(place.z * aspect(), place.w), vec2(0.0001)) + 0.5;
}
vec2 global(vec2 p) {
  vec2 v = rotated((p - 0.5) * vec2(place.z * aspect(), place.w), turn);
  return v / vec2(aspect(), 1.0) + place.xy;
}
// Width of the clip divided by its height.
float shape() { return place.z * aspect() / max(place.w, 0.0001); }

vec4 picture(vec2 uv) { return read(0, uv, 0.0); }
// For effects that are drawn several times: what came in before the first time.
vec4 original(vec2 uv) { return read(1, uv, 0.0); }
// For transitions: what goes and what comes.
vec4 old_picture(vec2 uv) { return read(0, uv, 0.0); }
vec4 new_picture(vec2 uv) { return read(1, uv, 0.0); }
// Nothing is outside of the canvas.
float inside(vec2 uv) {
  return (uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0) ? 1.0 : 0.0;
}
// Folds places outside of the canvas back into it, so that a moved picture has no empty edge.
vec2 folded(vec2 uv) { return 1.0 - abs(1.0 - mod(uv, 2.0)); }

vec3 straight(vec4 c) { return c.a > 0.0001 ? c.rgb / c.a : vec3(0.0); }
vec4 covered(vec3 rgb, float alpha) { return vec4(clamp(rgb, 0.0, 1.0) * alpha, alpha); }
vec4 over(vec4 top, vec4 below) { return top + below * (1.0 - top.a); }

float luma(vec3 c) { return dot(c, vec3(0.2126, 0.7152, 0.0722)); }
vec3 to_linear(vec3 c) { return pow(max(c, vec3(0.0)), vec3(2.2)); }
vec3 to_gamma(vec3 c) { return pow(max(c, vec3(0.0)), vec3(1.0 / 2.2)); }
vec3 saturated(vec3 c, float amount) { return mix(vec3(luma(c)), c, amount); }
// Bends what is too bright towards white instead of cutting it off.
vec3 shoulder(vec3 c) {
  vec3 above = max(c - 0.75, vec3(0.0));
  return min(c, vec3(0.75)) + 0.25 * (1.0 - exp(-above * 4.0));
}
// 0xRRGGBB as one number.
vec3 unpack(float c) {
  float r = floor(c / 65536.0);
  float g = floor((c - r * 65536.0) / 256.0);
  return vec3(r, g, c - r * 65536.0 - g * 256.0) / 255.0;
}
vec3 to_hsv(vec3 c) {
  float high = max(c.r, max(c.g, c.b));
  float range = high - min(c.r, min(c.g, c.b));
  float hue = 0.0;
  if (range > 0.00001) {
    if (high == c.r) hue = mod((c.g - c.b) / range, 6.0);
    else if (high == c.g) hue = (c.b - c.r) / range + 2.0;
    else hue = (c.r - c.g) / range + 4.0;
  }
  return vec3(hue / 6.0, high > 0.0 ? range / high : 0.0, high);
}
vec3 from_hsv(vec3 c) {
  vec3 k = abs(mod(c.x * 6.0 + vec3(0.0, 4.0, 2.0), 6.0) - 3.0) - 1.0;
  return c.z * mix(vec3(1.0), clamp(k, 0.0, 1.0), c.y);
}

// Whole numbers, so that every graphics card draws the same noise.
float hash(vec2 p) {
  ivec2 whole = ivec2(floor(p));
  uint x = uint(whole.x) * 1664525u + 1013904223u;
  uint y = uint(whole.y) * 1664525u + 1013904223u;
  x += y * 1664525u;
  y += x * 1664525u;
  x = x ^ (x >> 16u);
  y = y ^ (y >> 16u);
  x += y * 1664525u;
  x = x ^ (x >> 16u);
  return float(x >> 8u) / 16777216.0;
}
float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = p - i;
  f = f * f * (3.0 - 2.0 * f);
  float top = mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x);
  float low = mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x);
  return mix(top, low, f.y);
}
float clouds(vec2 p) {
  float sum = 0.0;
  float part = 0.5;
  for (int i = 0; i < 4; i++) {
    sum += part * noise(p);
    p = rotated(p, 0.6) * 2.03 + 17.0;
    part *= 0.5;
  }
  return sum / 0.9375;
}

// Distance to a rounded rectangle around the origin. Negative inside.
float box(vec2 p, vec2 size, float corner) {
  vec2 d = abs(p) - size + corner;
  return length(max(d, vec2(0.0))) + min(max(d.x, d.y), 0.0) - corner;
}

// Reads between pixels with a cubic curve instead of a straight one, from a texture of this size. Four
// readings do the work of sixteen.
vec2 soft_offset(vec2 f, out vec2 share, out vec2 far) {
  vec2 a = 1.0 - f;
  vec2 w0 = a * a * a / 6.0;
  vec2 w1 = 2.0 / 3.0 - f * f * (1.0 - f * 0.5);
  vec2 w3 = f * f * f / 6.0;
  vec2 w2 = 1.0 - w0 - w1 - w3;
  share = w0 + w1;
  far = 1.5 + w3 / (w2 + w3);
  return w1 / share - 0.5;
}
vec4 soft(int which, vec2 uv, vec2 size, float level) {
  vec2 share;
  vec2 far;
  vec2 at = uv * size - 0.5;
  vec2 i = floor(at);
  vec2 near = (i + soft_offset(at - i, share, far)) / size;
  far = (i + far) / size;
  vec4 low = mix(read(which, far, level), read(which, vec2(near.x, far.y), level), share.x);
  vec4 top = mix(read(which, vec2(far.x, near.y), level), read(which, near, level), share.x);
  return mix(low, top, share.y);
}
// Each copy is half as large as the one before. The first is half as large as the picture.
vec4 soft_copy(int which, vec2 uv, float level) {
  vec2 size = max(floor(resolution / exp2(level + 1.0)), vec2(1.0));
  return soft(which + 2, uv, size, level);
}

// The picture with a blur that can differ from place to place. `amount` is the standard deviation as a
// share of the canvas height. It mixes ready-made smaller copies, so a wide blur costs as much as a narrow one.
vec4 blurred_of(int which, vec2 uv, float amount) {
  float pixels = amount * resolution.y / 0.764;
  if (pixels < 1.0) return mix(read(which, uv, 0.0), soft(which, uv, resolution, 0.0), max(pixels, 0.0));
  float level = min(log2(pixels), blur_levels);
  if (level < 1.0) return mix(soft(which, uv, resolution, 0.0), soft_copy(which, uv, 0.0), level);
  float whole = floor(level);
  return mix(soft_copy(which, uv, whole - 1.0), soft_copy(which, uv, min(whole, blur_levels - 1.0)), level - whole);
}
vec4 blurred(vec2 uv, float amount) { return blurred_of(0, uv, amount); }

// Sides by number: left, right, top, bottom. The way something moves that comes from there.
vec2 side(float which) {
  return which < 0.5 ? vec2(1.0, 0.0) : which < 1.5 ? vec2(-1.0, 0.0) : which < 2.5 ? vec2(0.0, 1.0) : vec2(0.0, -1.0);
}
