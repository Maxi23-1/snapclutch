// A small football game under floodlights.
const float STRIDE = .9, REACH = 170., FOG = 220.;
const int STEPS = 120;
const vec3 SUN = vec3(-.45, .78, -.43);
vec3 light() { return vec3(2.0, 2.05, 2.15); }

vec3 sky(vec3 rd) {
  vec3 c = mix(vec3(.13, .20, .42), vec3(.02, .035, .11), pow(max(rd.y, 0.), .5));
  return c + step(.996, hash(floor(rd.xy / max(rd.z, .2) * 90.))) * smoothstep(.2, .5, rd.y) * .6;
}
float shotAt() { return fract(time * .30 + seed); }
vec3 ballAt() {
  float t = shotAt();
  return vec3(mix(-3.2, 2.4 + 2.6 * (seed - .5), t), .42 + 3.6 * sin(min(t * 1.12, 1.) * 3.1416) + .4 * t, mix(3., 26.4, t));
}
vec3 player(float i) {
  float a = hash(i + floor(seed * 30.));
  vec3 p = vec3(-10. + 4.6 * mod(i, 5.) + 2. * a, 0, 5. + 7. * floor(i / 5.) + 6. * hash(i + 4.));
  return p + vec3(.8 * sin(time * 1.1 + i), 0, .8 * cos(time * .9 + i * 2.));
}
vec2 man(vec3 p, float i) {
  float run = sin(time * 8. + i * 2.);
  vec2 d = vec2(blend(capsule(p, vec3(0, .95, 0), vec3(0, 1.35, .05), .27), length(p - vec3(0, 1.3, 0)) - .3, .1), 10. + mod(i, 2.));
  d = near(d, vec2(length(p - vec3(0, 1.98, .04)) - .27, 5.));
  d = near(d, vec2(capsule(p, vec3(.15, .85, 0), vec3(.16, .13, .38 * run), .115), 6.));
  d = near(d, vec2(capsule(p, vec3(-.15, .85, 0), vec3(-.16, .13, -.38 * run), .115), 6.));
  d = near(d, vec2(capsule(vec3(abs(p.x), p.yz), vec3(.32, 1.42, 0), vec3(.52, 1.0, .1), .085), 5.));
  return d;
}
vec2 map(vec3 p) {
  vec2 d = vec2(p.y, 1.);
  d = near(d, vec2(length(p - ballAt()) - .42, 2.));
  vec3 g = p - vec3(0, 0, 27.);
  float posts = min(capsule(vec3(abs(g.x), g.yz), vec3(5., 0, 0), vec3(5., 3.6, 0), .10), capsule(g, vec3(-5., 3.6, 0), vec3(5., 3.6, 0), .10));
  posts = min(posts, capsule(vec3(abs(g.x), g.yz), vec3(5., 3.6, 0), vec3(5., 0., 2.6), .04));
  d = near(d, vec2(posts, 3.));
  // Net: thin lines on the slope behind the goal.
  float slope = dot(g - vec3(0, 3.6, 0), normalize(vec3(0, 2.6, 3.6)));
  vec2 w = abs(fract(vec2(g.x, g.y) * 2.6) - .5) / 2.6;
  float net = max(max(max(abs(slope), min(w.x, w.y)) - .012, abs(g.x) - 5.), max(-g.y, g.y - 3.6));
  d = near(d, vec2(net * .8, 3.));
  // Boards and stands.
  d = near(d, vec2(box(p - vec3(0, .5, 33.), vec3(32., .5, .15), .05), 4.));
  d = near(d, vec2(box(vec3(abs(p.x) - 21., p.y - .5, p.z - 10.), vec3(.15, .5, 23.), .05), 4.));
  vec3 s = p - vec3(0, 0, 36.);
  float back = max(dot(s - vec3(0, 1.4, 0), normalize(vec3(0, 1.7, -1.))), max(abs(s.x) - 60., s.y - 16.));
  vec3 v = vec3(abs(p.x) - 24., p.y, p.z);
  float sides = max(dot(v - vec3(0, 1.4, 0), normalize(vec3(-1., 1.7, 0.))), v.y - 16.);
  d = near(d, vec2(min(back, sides), 7.));
  d = near(d, vec2(box(vec3(abs(p.x) - 19., p.y - 21., p.z - 45.), vec3(4.4, 2.3, .3), .1), 8.));
  d = near(d, vec2(box(vec3(abs(p.x) - 19., p.y - 10., p.z - 45.6), vec3(.4, 10., .4), .1), 9.));
  // Ten in the field, the keeper, and the one who shot.
  for (float i = float(ZERO); i < 12.; i++) {
    vec3 at = i < 10. ? player(i) : i < 11. ? vec3(ballAt().x * .55, 0, 26.2) : vec3(-3.9, 0, 1.2);
    float far = length(p - at - vec3(0, 1., 0)) - 1.6;
    d = near(d, far < .6 ? man(p - at, i) : vec2(far, 5.));
  }
  return d;
}
Skin skin(vec3 p, vec3 n, float kind) {
  if (kind < 1.5) {
    float band = step(.5, fract(p.z / 9.));
    vec3 c = mix(vec3(.09, .34, .10), vec3(.13, .44, .13), band) * (.82 + .36 * noise(p.xz * vec2(9., 5.)));
    vec2 q = vec2(abs(p.x), p.z);
    float l = min(abs(q.y - 27.), abs(q.x - 19.));
    l = min(l, max(abs(q.y - 17.), q.x - 10.)), l = min(l, max(abs(q.x - 10.), 17. - q.y));
    l = min(l, max(abs(q.y - 22.5), q.x - 6.5)), l = min(l, max(abs(q.x - 6.5), 22.5 - q.y));
    l = min(l, max(abs(length(p.xz - vec2(0, 19.)) - 4.6), q.y - 17.));
    l = min(l, abs(q.y + 1.)), l = min(l, abs(length(p.xz - vec2(0, -1.)) - 6.));
    if (q.y > 27.1 || q.x > 19.1) l = 1.;
    return Skin(mix(c, vec3(.92), smoothstep(.10, .06, l)), vec3(0), .05, 0.);
  }
  if (kind < 2.5) {
    vec3 q = p - ballAt();
    q.yz *= turn(time * 6.);
    vec3 a = abs(normalize(q));
    float dark = step(.93, max(max(dot(a, normalize(vec3(0, .85, .53))), dot(a, normalize(vec3(.53, 0, .85)))), dot(a, normalize(vec3(.85, .53, 0)))));
    return Skin(mix(vec3(.95), vec3(.06), dark), vec3(.04), .5, 0.);
  }
  if (kind < 3.5) return Skin(vec3(.92), vec3(.05), .3, 0.);
  if (kind < 4.5) { float c = floor((p.x + p.z) / 7.); return Skin(vec3(.05, .06, .1), (mod(c, 2.) < 1. ? vec3(.95, .40, .02) : vec3(.03, .20, .62)) * .55 * step(.2, p.y), .1, 0.); }
  if (kind < 5.5) return Skin(vec3(.78, .53, .39), vec3(0), 0., 0.);
  if (kind < 6.5) return Skin(vec3(.93), vec3(0), 0., 0.);
  if (kind < 7.5) {
    vec2 g = (p.z > 34. && abs(p.x) < 30. ? p.xy : p.zy) * vec2(1.35, 1.7), i = floor(g);
    float a = hash(i), wave = .5 + .5 * sin(time * 3. + i.x * .35);
    vec3 c = a < .34 ? vec3(.85, .33, .03) : a < .62 ? vec3(.06, .22, .62) : vec3(.55, .5, .46) * (.4 + a);
    float body = smoothstep(.46, .36, length((fract(g) - vec2(.5, .42 + .1 * wave)) * vec2(1., .85)));
    return Skin(mix(vec3(.03, .035, .06), c * .75, body), c * body * .07 + step(.9985, hash(i + floor(time * 9.))) * 5., 0., 0.);
  }
  if (kind < 8.5) return Skin(vec3(.1), vec3(3.4, 3.6, 4.) * smoothstep(.48, .3, length(fract(p.xy * 1.1) - .5)), 0., 0.);
  if (kind < 9.5) return Skin(vec3(.12), vec3(0), 0., 0.);
  if (kind < 10.5) return Skin(vec3(.05, .20, .66), vec3(0), .1, 0.);
  return Skin(vec3(.95, .36, .03), vec3(0), .1, 0.);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  vec3 b = ballAt();
  ro = vec3(-6.4 + b.x * .35, 3.5 + b.y * .12, -6.2 + b.z * .16);
  rd = toEye(uv, ro, vec3(b.x * .62, 1.5 + b.y * .38, 12. + b.z * .4), 1.55);
}
vec3 bloom(vec3 ro, vec3 rd) {
  vec3 c = vec3(0);
  for (float k = -1.; k < 2.; k += 2.) {
    vec3 to = normalize(vec3(19. * k, 21., 44.5) - ro);
    vec3 off = cross(rd, to);
    c += vec3(.75, .85, 1.) * .010 / (.006 + dot(off, off));
  }
  vec3 to = normalize(ballAt() - ro), was = cross(rd, to);
  return c + vec3(1., .75, .3) * .00035 / (.0009 + dot(was, was));
}
