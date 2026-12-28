// A castle of blocks on a hill by the water. Walks from cell to cell instead of measuring distances.
const vec3 SUN = vec3(-.56, .42, -.71);
vec3 light() { return seed < .5 ? vec3(3.2, 2.0, 1.2) : vec3(2.7, 2.45, 2.0); }

vec3 sky(vec3 rd) {
  float h = max(rd.y, 0.);
  vec3 c = seed < .5 ? mix(vec3(1.0, .60, .42), vec3(.24, .33, .66), pow(h, .5)) : mix(vec3(.86, .90, .95), vec3(.22, .50, .86), pow(h, .5));
  c += vec3(1., .55, .25) * .5 * pow(max(dot(rd, SUN), 0.), 10.);
  float cloud = smoothstep(.55, .62, fbm(floor(rd.xz / (h + .13) * 5.) / 5. * 1.2 + seed * 5.));
  return mix(c, vec3(1., .92, .88), cloud * .6 * smoothstep(.03, .2, h));
}
const float WATER = 2.;
float hill(vec2 p) {
  float d = length(p * vec2(1., 1.15));
  float h = 7.5 * smoothstep(25., 9., d) + 11. * fbm(p * .045 + seed * 13. + 2.) - 3.6;
  h += 13. * smoothstep(36., 80., d) * noise(p * .06 + 5.);
  return floor(max(h, 0.));
}
float tower(vec3 c, vec2 at, float r, float top) {
  vec2 q = abs(c.xz - at);
  float m = max(q.x, q.y);
  if (m > r + 1. || c.y > top + r * 2. + 3.) return 0.;
  if (m <= r && c.y <= top) {
    float mid = min(q.x, q.y);
    return m == r && mid < .5 && mod(c.y, 4.) == 2. && c.y > 10. ? 8. : 7.;
  }
  // A roof in steps, a little wider than the tower.
  float up = c.y - top - 1.;
  return up >= 0. && m <= r + 1. - floor(up * .55) ? 9. : 0.;
}
/** What is in a cell. 0 is air. */
float cell(vec3 c) {
  if (c.y < 0.) return 3.;
  float h = hill(c.xz), base = 9.;
  if (c.y <= 26. && max(abs(c.x), abs(c.z)) < 13.) {
    float t = max(max(tower(c, vec2(-7, -7), 2., 16.), tower(c, vec2(7, -7), 2., 14.)), max(tower(c, vec2(-7, 7), 2., 14.), tower(c, vec2(7, 7), 2., 17.)));
    t = max(t, tower(c, vec2(1, 1), 3., 19.));
    if (t > 0.) return t;
    vec2 q = abs(c.xz);
    float m = max(q.x, q.y);
    if (m == 7. && min(q.x, q.y) < 6.) {
      float gate = step(q.x, 1.) * step(c.z, 0.) * step(c.y, base + 3.);
      if (gate < .5 && (c.y <= base + 3. || (c.y == base + 4. && mod(c.x + c.z, 2.) == 0.))) return 7.;
    }
    if (m < 7. && c.y > h) return 0.;
  }
  if (c.y <= h) return h <= WATER ? 4. : c.y == h ? (h > 15. ? 10. : h > 12. ? 3. : 1.) : c.y > h - 2. ? 2. : 3.;
  // Trees, one at most in a place of six by six.
  vec2 g = floor(c.xz / 6.), at = g * 6. + 2. + floor(hash(g + 5.) * 2.);
  float foot = hill(at);
  if (hash(g + seed) > .42 && foot > WATER + .5 && foot < 12. && length(at) > 14.) {
    vec3 q = c - vec3(at.x, foot, at.y);
    if (max(abs(q.x), abs(q.z)) < .5 && q.y <= 3.) return 5.;
    float r = q.y > 5.5 ? 1. : 2.;
    if (q.y > 2.5 && q.y < 7.5 && abs(q.x) + abs(q.z) < r + 1.5 && max(abs(q.x), abs(q.z)) <= r) return hash(g + 9.) > .72 ? 11. : 6.;
  }
  return 0.;
}
/** The way from `ro` to the first cell with something in it. */
float walk(vec3 ro, vec3 rd, int steps, out vec3 n, out vec3 c, out float kind) {
  c = floor(ro);
  vec3 by = sign(rd), per = 1. / max(abs(rd), 1e-5), next = (by * (c - ro) + .5 + by * .5) * per;
  n = vec3(0);
  float t = 0.;
  for (int i = ZERO; i < steps; i++) {
    n = step(next, next.yzx) * step(next, next.zxy);
    t = dot(n, next);
    next += n * per;
    c += n * by;
    n *= -by;
    if (c.y > 34. && by.y > 0.) break;
    if (c.y < 34.) { kind = cell(c); if (kind > 0.) return t; }
  }
  kind = 0.;
  return 1e3;
}
vec3 paint(float kind, vec3 c, vec3 n, out vec3 glow) {
  float a = hash(c);
  glow = vec3(0);
  if (kind == 1.) return n.y > .5 ? mix(vec3(.24, .46, .12), vec3(.40, .60, .18), a) : vec3(.34, .24, .13);
  if (kind == 2.) return vec3(.36, .24, .15) * (.85 + .3 * a);
  if (kind == 3.) return vec3(.40, .40, .43) * (.8 + .35 * a);
  if (kind == 4.) return vec3(.78, .66, .43) * (.9 + .15 * a);
  if (kind == 5.) return vec3(.28, .17, .10);
  if (kind == 6.) return mix(vec3(.12, .32, .10), vec3(.24, .46, .14), a);
  if (kind == 7.) return vec3(.70, .62, .54) * (.82 + .28 * a);
  if (kind == 8.) { glow = vec3(2.8, 1.35, .35); return vec3(.4); }
  if (kind == 9.) return mix(vec3(.10, .26, .42), vec3(.15, .36, .55), a);
  if (kind == 10.) return vec3(.90, .93, .98);
  return mix(vec3(.82, .36, .16), vec3(.95, .55, .20), a);
}
vec3 look(vec3 ro, vec3 rd, bool twice) {
  vec3 n, c, glow;
  float kind, t = walk(ro, rd, twice ? 190 : 70, n, c, kind);
  float sea = (WATER + .8 - ro.y) / rd.y;
  bool wet = twice && sea > 0. && sea < t;
  vec3 back = sky(rd), col = back;
  if (kind > 0.) {
    vec3 p = ro + rd * t, m, e, w;
    float other;
    float sun = max(dot(n, SUN), 0.);
    if (sun > 0. && twice) sun *= step(500., walk(p + n * .01, SUN, 44, m, e, other));
    // Darker where blocks meet, by looking at the cells around the face.
    vec3 u = n.yzx, v = n.zxy, f = p - c - .5;
    float x = dot(f, u), y = dot(f, v), dark = 0.;
    if (twice) {
      dark += step(.5, cell(c + n + u)) * smoothstep(0., .5, x) + step(.5, cell(c + n - u)) * smoothstep(0., .5, -x);
      dark += step(.5, cell(c + n + v)) * smoothstep(0., .5, y) + step(.5, cell(c + n - v)) * smoothstep(0., .5, -y);
    }
    vec3 dye = paint(kind, c, n, glow);
    dye *= 1. - .10 * smoothstep(.45, .5, max(abs(x), abs(y)));
    col = dye * (light() * sun + sky(vec3(n.x * .3, .6, n.z * .3)) * (.52 + .25 * n.y) * (1. - .42 * min(dark, 1.6))) + glow;
    col = mix(col, back, 1. - exp(-pow(t / 95., 2.2)));
  }
  return col;
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - size) / size.y;
  float a = time * .06 + seed * 6.283;
  vec3 ro = vec3(cos(a) * 39., 17.5 + 2.5 * sin(time * .2), sin(a) * 39.);
  ro.y = max(ro.y, hill(ro.xz) + 4.);
  vec3 rd = toEye(uv, ro, vec3(0, 10.5, 0), 1.55);
  vec3 col = look(ro, rd, true);
  float sea = (WATER + .8 - ro.y) / rd.y;
  vec3 n, c;
  float kind;
  if (sea > 0. && sea < walk(ro, rd, 190, n, c, kind)) {
    vec3 p = ro + rd * sea;
    vec2 ripple = vec2(noise(p.xz * 1.9 + time * .8), noise(p.zx * 2.1 - time * .7)) - .5;
    vec3 up = normalize(vec3(ripple.x * .10, 1., ripple.y * .10)), away = reflect(rd, up);
    float edge = .12 + .88 * pow(1. - max(dot(up, -rd), 0.), 4.);
    vec3 water = mix(mix(col, vec3(.03, .20, .26), .72), look(p + vec3(0, .02, 0), away, false), edge);
    water += light() * .5 * pow(max(dot(away, SUN), 0.), 300.);
    col = mix(water, sky(rd), 1. - exp(-pow(sea / 95., 2.2)));
  }
  uv.x /= size.x / size.y;
  result = vec4(film(col) * (1. - .16 * dot(uv, uv)), 1);
}
