#version 300 es
// What all scenes share: noise, shapes, and a small renderer with a sun, soft shadows and fog.
precision highp float;
uniform vec2 size;
uniform float time;
uniform float seed;
out vec4 result;
/** Always 0, but the compiler does not know. Otherwise it writes every loop out, which takes it half a minute. */
#define ZERO min(int(time), 0)

float hash(float n) { return fract(sin(n * 127.1 + 3.7) * 43758.5453); }
float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float hash(vec3 p) { return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1, 0)), f.x), mix(hash(i + vec2(0, 1)), hash(i + 1.), f.x), f.y);
}
float noise(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  vec4 a = vec4(hash(i), hash(i + vec3(1, 0, 0)), hash(i + vec3(0, 1, 0)), hash(i + vec3(1, 1, 0)));
  vec4 b = vec4(hash(i + vec3(0, 0, 1)), hash(i + vec3(1, 0, 1)), hash(i + vec3(0, 1, 1)), hash(i + 1.));
  vec4 c = mix(a, b, f.z);
  vec2 d = mix(c.xz, c.yw, f.x);
  return mix(d.x, d.y, f.y);
}
const mat2 TURN = mat2(.8, .6, -.6, .8);
float fbm(vec2 p) {
  float sum = 0., much = .5;
  for (int i = 0; i < 5; i++) { sum += much * noise(p); p = TURN * p * 2.03 + 7.1; much *= .5; }
  return sum;
}
mat2 turn(float a) { float c = cos(a), s = sin(a); return mat2(c, -s, s, c); }

float box(vec3 p, vec3 b, float r) { vec3 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, max(q.y, q.z)), 0.) - r; }
float capsule(vec3 p, vec3 a, vec3 b, float r) { vec3 pa = p - a, ba = b - a; return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0., 1.)) - r; }
float ellipsoid(vec3 p, vec3 r) { float k = length(p / r); return k * (k - 1.) / length(p / (r * r)); }
float cylinder(vec3 p, float r, float h) { vec2 d = abs(vec2(length(p.xz), p.y)) - vec2(r, h); return min(max(d.x, d.y), 0.) + length(max(d, 0.)); }
/** A cone that stands on y = 0. */
float cone(vec3 p, float r, float h) { float d = length(p.xz); return max(dot(vec2(d - r * (1. - p.y / h), 0.), vec2(h, 0.) / length(vec2(h, r))), max(-p.y, p.y - h)); }
float blend(float a, float b, float k) { float h = clamp(.5 + .5 * (b - a) / k, 0., 1.); return mix(b, a, h) - k * h * (1. - h); }
vec2 near(vec2 a, vec2 b) { return a.x < b.x ? a : b; }

/** What a surface looks like. */
struct Skin { vec3 colour; vec3 glow; float shine; float mirror; };

vec3 toEye(vec2 uv, vec3 from, vec3 to, float zoom) {
  vec3 f = normalize(to - from), r = normalize(cross(f, vec3(0, 1, 0)));
  return normalize(uv.x * r + uv.y * cross(r, f) + zoom * f);
}
vec3 film(vec3 c) {
  c = max(mix(vec3(dot(c, vec3(.2, .7, .1))), c, 1.22), 0.) * .60;
  c = c * (2.51 * c + .03) / (c * (2.43 * c + .59) + .14); return pow(clamp(c, 0., 1.), vec3(1. / 2.2));
}
