// The renderer for scenes made of distances. They bring map, skin, sky, eye, light(), SUN and the numbers below.
float march(vec3 ro, vec3 rd, float from, int steps, out float kind) {
  float t = from;
  kind = -1.;
  for (int i = ZERO; i < steps; i++) {
    vec2 h = map(ro + rd * t);
    if (h.x < .0007 * t + .0008) { kind = h.y; return t; }
    t += h.x * STRIDE;
    if (t > REACH) break;
  }
  return t;
}
vec3 normal(vec3 p, float t) {
  vec3 n = vec3(0);
  for (int i = ZERO; i < 4; i++) {
    vec3 e = .5773 * (2. * vec3((((i + 3) >> 1) & 1), ((i >> 1) & 1), (i & 1)) - 1.);
    n += e * map(p + e * (.0009 + .0006 * t)).x;
  }
  return normalize(n);
}
float shadow(vec3 p, vec3 to) {
  float lit = 1., t = .04;
  for (int i = ZERO; i < 44; i++) {
    float h = map(p + to * t).x;
    lit = min(lit, 11. * h / t);
    t += clamp(h, .03, 1.2);
    if (lit < .003 || t > 40.) break;
  }
  return clamp(lit, 0., 1.);
}
float corner(vec3 p, vec3 n) {
  float dark = 0., much = 1.;
  for (int i = ZERO + 1; i < 5; i++) { float h = .11 * float(i); dark += (h - map(p + n * h).x) * much; much *= .7; }
  return clamp(1. - 1.5 * dark, 0., 1.);
}
/** Goes on once from a surface that mirrors, in the same loop, so that everything is compiled only once. */
vec3 look(vec3 ro, vec3 rd) {
  vec3 c = vec3(0);
  float much = 1.;
  for (int turn_ = ZERO; turn_ < 2; turn_++) {
    float kind, t = march(ro, rd, .05, turn_ == 0 ? STEPS : STEPS / 2, kind);
    if (kind < 0.) return c + much * sky(rd);
    vec3 p = ro + rd * t, n = normal(p, t);
    Skin s = skin(p, n, kind);
    float sun = max(dot(n, SUN), 0.);
    if (sun > 0. && turn_ == 0) sun *= shadow(p + n * .02, SUN);
    float open = corner(p, n);
    vec3 up = sky(vec3(n.x * .3, .55, n.z * .3));
    vec3 seen = s.colour * (light() * sun + up * (.42 + .38 * n.y) * open + light() * .10 * max(.2 - n.y, 0.) * open);
    seen += light() * s.shine * sun * pow(max(dot(n, normalize(SUN - rd)), 0.), 60.) + s.glow;
    float fog = 1. - exp(-pow(t / FOG, 1.7)), mirror = turn_ == 0 ? s.mirror * (.25 + .75 * pow(1. - max(dot(n, -rd), 0.), 4.)) : 0.;
    c += much * mix(seen * (1. - mirror), sky(normalize(vec3(rd.x, max(rd.y, .02), rd.z))), fog);
    much *= mirror * (1. - fog);
    if (much < .01) break;
    ro = p + n * .03;
    rd = reflect(rd, n);
  }
  return c;
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - size) / size.y;
  vec3 ro, rd;
  eye(uv, ro, rd);
  vec3 c = film(look(ro, rd) + bloom(ro, rd));
  uv.x /= size.x / size.y;
  result = vec4(c * (1. - .16 * dot(uv, uv)), 1);
}
