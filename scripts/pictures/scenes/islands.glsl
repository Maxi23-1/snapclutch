// A small hero on islands in the sky.
const float STRIDE = .8, REACH = 130., FOG = 150.;
const int STEPS = 150;
const vec3 SUN = vec3(.52, .62, -.58);
vec3 light() { return vec3(2.6, 2.25, 1.8); }
const float GAP = 11.;
float run() { return time * 5.2 + floor(seed * 40.) * GAP; }

vec3 sky(vec3 rd) {
  float h = rd.y;
  vec3 c = mix(vec3(.62, .84, 1.), vec3(.08, .34, .86), smoothstep(-.10, .55, h));
  c = mix(c, vec3(1., .62, .60), smoothstep(.10, -.45, h) * .75);
  c += vec3(1., .8, .5) * .3 * pow(max(dot(rd, SUN), 0.), 12.);
  vec2 q = rd.xz / (abs(h - .02) + .12);
  float cloud = smoothstep(.55, .80, fbm(q * .8 + vec2(time * .02, seed * 7.)));
  return mix(c, vec3(1., .97, .95), cloud * .8 * smoothstep(.0, .12, abs(h)));
}
vec3 place(float i) { return vec3(3.2 * (hash(i + 1.) - .5), 2.6 * (hash(i + 9.) - .5), i * GAP); }
/** Where the hero is, and how high the jump is right now. */
vec4 hero() {
  float i = floor(run() / GAP), f = run() / GAP - i;
  float jump = clamp((f - .30) / .42, 0., 1.);
  vec3 a = place(i), b = place(i + 1.);
  vec3 p = mix(a, b, smoothstep(0., 1., jump));
  return vec4(p.x, p.y + sin(jump * 3.1416) * 2.7, run(), sin(jump * 3.1416));
}
vec2 island(vec3 p, float big, float n) {
  float top = ellipsoid(p, vec3(big, .55, big));
  float rock = ellipsoid(p + vec3(0, .25, 0), vec3(big * .9, big * .95, big * .9)) ;
  rock = max(rock, p.y + .05) + .16 * (noise(p * 1.7 + n) - .5) * smoothstep(3., .5, rock);
  vec2 d = near(vec2(top, 1.), vec2(rock * .8, 2.));
  return d;
}
vec2 tree(vec3 p, float s) {
  vec2 d = vec2(capsule(p, vec3(0), vec3(.08, 1.2, 0) * s, .12 * s), 3.);
  float crown = blend(length(p - vec3(.1, 1.75, 0) * s) - .72 * s, length(p - vec3(-.35, 1.4, .2) * s) - .5 * s, .2);
  return near(d, vec2(crown, 4.));
}
vec2 map(vec3 p) {
  float i = floor(p.z / GAP + .5);
  vec2 d = vec2(1e3, 0.);
  for (float k = -1. + float(ZERO); k < 1.5; k++) {
    float n = i + k;
    vec3 q = p - place(n) + vec3(0, .55, 0);
    d = near(d, island(q, 3.1, n));
    float side = hash(n + 2.) > .5 ? 1. : -1.;
    if (length(q.xz) < 5.) d = near(d, tree(q - vec3(2.0 * side, .3, 1.1), .9 + .4 * hash(n)));
    // Rings to collect, in an arc between two islands.
    vec3 next = place(n + 1.), here = place(n);
    for (float c = float(ZERO); c < 3.; c++) {
      float f = .42 + .16 * c;
      vec3 at = mix(here, next, f) + vec3(0, 1.0 + 2.3 * sin((f - .1) * 3.6), 0);
      if (at.z < hero().z + .3) continue;
      vec3 e = p - at;
      e.xz *= turn(time * 2.5 + c);
      d = near(d, vec2(length(vec2(length(e.xy) - .36, e.z)) - .085, 5.));
    }
  }
  // Others far away on both sides.
  vec3 f = p - vec3(sign(p.x) * 20., -3., 0);
  float cell = floor(f.z / 17.), n = hash(vec2(cell, sign(p.x)));
  f.z = mod(f.z, 17.) - 8.5;
  f.xy -= vec2(sign(p.x) * 9. * n, 11. * hash(n * 9.) - 5.);
  d = near(d, island(f, 2.4 + 2.5 * n, n));
  d = near(d, tree(f - vec3(.4, .3, 0), 1.2 + n));

  vec4 h = hero();
  vec3 q = p - h.xyz;
  if (length(q - vec3(0, .7, 0)) < 3.) {
    float step_ = sin(run() * 2.6) * (1. - h.w);
    vec2 b = vec2(ellipsoid(q - vec3(0, .72, 0), vec3(.33, .42, .28)), 6.);
    b = near(b, vec2(length(q - vec3(0, 1.32, 0)) - .34, 7.));
    b = near(b, vec2(ellipsoid(q - vec3(0, 1.50, -.03), vec3(.39, .26, .39)), 6.));
    b = near(b, vec2(capsule(vec3(abs(q.x), q.yz), vec3(.14, .4, 0), vec3(.15, .10 + .05 * abs(step_), 0), .10), 8.));
    vec3 s = q - vec3(0, 1.08, -.25);
    float wave = .16 * sin(s.z * 4. + time * 9.);
    b = near(b, vec2(box(s - vec3(wave * .4, .10 + wave - .12 * s.z, -.75), vec3(.17, .035, .75), .03) * .7, 9.));
    d = near(d, b);
  }
  return d;
}
Skin skin(vec3 p, vec3 n, float kind) {
  if (kind < 1.5) return Skin(mix(vec3(.20, .50, .13), vec3(.46, .72, .22), noise(p.xz * 1.6) * .7 + .3 * noise(p.xz * 14.)), vec3(0), 0., 0.);
  if (kind < 2.5) return Skin(mix(vec3(.42, .27, .24), vec3(.66, .45, .34), noise(p * vec3(1.2, 3.2, 1.2))), vec3(0), 0., 0.);
  if (kind < 3.5) return Skin(vec3(.36, .20, .11), vec3(0), 0., 0.);
  if (kind < 4.5) return Skin(mix(vec3(.88, .22, .34), vec3(1., .48, .42), noise(p * 3.)), vec3(0), 0., 0.);
  if (kind < 5.5) return Skin(vec3(1., .66, .08), vec3(.55, .30, .02), 1.5, .2);
  if (kind < 6.5) return Skin(vec3(.10, .22, .52), vec3(0), .2, 0.);
  if (kind < 7.5) return Skin(vec3(.95, .72, .56), vec3(0), .1, 0.);
  if (kind < 8.5) return Skin(vec3(.25, .13, .08), vec3(0), 0., 0.);
  return Skin(vec3(.92, .13, .08), vec3(.06, 0, 0), 0., 0.);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  vec4 h = hero();
  ro = vec3(h.x * .5 + 3.1 * cos(time * .23 + seed * 6.), h.y * .45 + 2.7, h.z - 5.8);
  rd = toEye(uv, ro, vec3(h.x * .7, h.y * .6 + 1.2, h.z + 3.), 1.45);
}
vec3 bloom(vec3 ro, vec3 rd) { return vec3(1., .85, .6) * .16 * pow(max(dot(rd, SUN), 0.), 5.); }
