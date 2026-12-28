// A ship on its way through rocks, towards a planet with rings.
const float STRIDE = .85, REACH = 120., FOG = 400.;
const int STEPS = 110;
const vec3 SUN = vec3(-.72, .38, -.58);
vec3 light() { return vec3(3.1, 2.7, 2.3); }
float fly() { return time * 13. + seed * 90.; }
vec3 dye() { return seed < .34 ? vec3(.95, .42, .16) : seed < .67 ? vec3(.20, .62, .85) : vec3(.62, .34, .85); }

vec3 sky(vec3 rd) {
  vec3 c = vec3(.006, .008, .02);
  vec2 q = rd.xy * 2.2 + seed * 11.;
  float cloud = fbm(q + 1.4 * fbm(q * 1.7 + 4.));
  c += mix(vec3(.10, .03, .22), dye() * .55, smoothstep(.35, .75, cloud)) * smoothstep(.36, .85, cloud) * 1.25;
  for (float k = 0.; k < 2.; k++) {
    vec2 g = rd.xy / max(rd.z, .2) * (70. + 60. * k), i = floor(g);
    float n = hash(i + k * 17.);
    c += step(.975, n) * smoothstep(.45, .0, length(fract(g) - .5)) * (.5 + 1.6 * hash(i.yx)) * mix(vec3(1., .8, .65), vec3(.7, .85, 1.), hash(i + 2.));
  }
  // The planet is far away, so only the direction matters.
  vec3 to = normalize(vec3(.62, .26, 1.));
  float b = dot(rd, to), r = .36, d2 = 1. - b * b;
  vec3 ring = normalize(vec3(.32, 1., -.42));
  float down = dot(rd, ring) , hit = dot(to, ring) / down;
  vec3 on = rd * hit - to;
  float far = length(on) / r;
  float band = smoothstep(1.32, 1.36, far) * smoothstep(2.25, 2.15, far) * (.35 + .65 * noise(vec2(far * 26., 1.))) * step(0., hit);
  vec3 rings = dye().zyx * .5 + .45;
  if (d2 < r * r && b > 0.) {
    float t = b - sqrt(r * r - d2);
    vec3 n = (rd * t - to) / r;
    float line = dot(n, ring) + .06 * fbm(n.xz * 5.);
    vec3 paint = mix(dye(), dye().yzx * .8 + .15, noise(vec2(line * 9., seed * 9.)));
    float day = max(dot(n, SUN), 0.);
    c = paint * (day * 1.9 + .015) + dye() * pow(1. - max(dot(n, -rd), 0.), 3.) * .5 * (day + .1);
    band *= step(hit, t);
  } else c += dye() * .35 * exp(-(sqrt(d2) - r) * 26.) * step(0., b);
  return mix(c, rings * 1.1, band * .75);
}
vec3 ship(vec3 p) {
  p -= vec3(1.1 * sin(time * .9), .5 * sin(time * 1.2) - .55, fly() + 7.);
  p.xy *= turn(-.42 * cos(time * .9));
  return p;
}
vec2 map(vec3 p) {
  // Rocks, one in each cell but not in the way.
  vec3 i = floor(p / 13.), q = mod(p, 13.) - 6.5;
  float n = hash(i + floor(seed * 50.));
  vec3 o = (vec3(hash(i + 1.), hash(i + 2.), hash(i + 3.)) - .5) * 5.;
  float big = 1.0 + 2.2 * n * n, clear = length(p.xy) - 6.5;
  float rock = length(q - o) - big;
  if (rock < 1.) rock += .75 * (noise((q - o) * 1.3 + n * 40.) - .5) + .22 * (noise((q - o) * 4. + n) - .5);
  rock = n > .74 ? max(rock * .7, -clear) : 2.6;
  vec2 d = vec2(min(rock, 3.2), 1.);
  vec3 s = ship(p);
  if (length(s) < 5.) {
    float hull = ellipsoid(s, vec3(.42, .34, 2.1));
    vec3 a = vec3(abs(s.x), s.y, s.z);
    float wing = box(vec3(a.x - 1.35, a.y + .05 - .12 * a.x, a.z + .55 + .55 * a.x), vec3(1.25, .045, .52), .03);
    hull = blend(hull, wing, .12);
    hull = min(hull, box(vec3(a.x - 2.5, a.y - .25, a.z + 1.85), vec3(.05, .42, .55), .03));
    vec2 e = vec2(blend(hull, capsule(a, vec3(.62, -.02, -1.9), vec3(.62, -.02, -.5), .25), .1), 2.);
    e = near(e, vec2(ellipsoid(s - vec3(0, .26, .45), vec3(.24, .2, .62)), 3.));
    e = near(e, vec2(length(a - vec3(.62, -.02, -2.08)) - .2, 4.));
    d = near(d, e);
  }
  return d;
}
Skin skin(vec3 p, vec3 n, float kind) {
  if (kind < 1.5) return Skin(mix(vec3(.20, .17, .16), vec3(.44, .37, .33), noise(p * 1.1) * .6 + .4 * noise(p * 6.)), vec3(0), 0., 0.);
  if (kind < 2.5) {
    vec3 s = ship(p);
    float mark = step(abs(abs(s.x) - 1.5), .16) + step(abs(s.x), .07);
    return Skin(mix(vec3(.62, .65, .70) * (.85 + .15 * step(.06, fract(s.z * 2.))), vec3(.95, .40, .03), clamp(mark, 0., 1.)), vec3(0), 1., .12);
  }
  if (kind < 3.5) return Skin(vec3(.02, .05, .08), vec3(.0, .05, .08), 1.5, .5);
  return Skin(vec3(0), vec3(1.2, 3., 5.), 0., 0.);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  ro = vec3(.35 * sin(time * .9 - .5), 1.1, fly());
  rd = toEye(uv, ro, ro + vec3(.25, -.02, 9.), 1.35);
}
vec3 bloom(vec3 ro, vec3 rd) {
  vec3 c = vec3(0);
  for (float k = -1.; k < 2.; k += 2.) {
    vec3 at = vec3(.62 * k, -.02, -2.2);
    at.xy *= turn(.42 * cos(time * .9));
    at += vec3(1.1 * sin(time * .9), .5 * sin(time * 1.2) - .55, fly() + 7.) - ro;
    float off = length(cross(rd, normalize(at)));
    c += vec3(.22, .55, 1.) * (.0016 / (.0009 + off * off)) * (.8 + .2 * sin(time * 50.));
  }
  return c;
}
