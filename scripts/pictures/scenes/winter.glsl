// Snow, pines, a hut with light in it, and a long way to go.
const float STRIDE = .62, REACH = 260., FOG = 190.;
const int STEPS = 190;
const vec3 SUN = vec3(.55, .50, -.67);
bool night() { return seed < .6; }
vec3 light() { return night() ? vec3(.42, .58, .85) : vec3(2.5, 1.9, 1.5); }
float walk() { return time * 1.1 + seed * 30.; }

vec3 sky(vec3 rd) {
  float h = max(rd.y, 0.);
  if (!night()) {
    vec3 c = mix(vec3(.98, .74, .62), vec3(.30, .48, .74), pow(h, .55));
    return mix(c, vec3(1., .88, .84), .6 * smoothstep(.45, .75, fbm(rd.xz / (h + .2) * 1.3)));
  }
  vec3 c = mix(vec3(.10, .24, .34), vec3(.012, .025, .075), pow(h, .5));
  vec2 g = rd.xy / max(rd.z, .15) * 80., i = floor(g);
  c += step(.982, hash(i)) * smoothstep(.4, .05, length(fract(g) - .5)) * smoothstep(.05, .3, h) * 1.1;
  float glow = 0.;
  for (float k = float(ZERO); k < 14.; k++) {
    float y = .24 + .034 * k;
    vec2 q = rd.xz / (h + .05) * y * 2.4;
    float curtain = noise(vec2(q.x * 1.1 + .9 * noise(q * .8 + time * .05), q.y * .7 + time * .04) + seed * 8.);
    glow += smoothstep(.10, .0, abs(curtain - .5)) * (1. - k / 14.) * .12;
  }
  vec3 dye = mix(vec3(.10, .95, .52), vec3(.45, .25, .95), smoothstep(.25, .65, h));
  return c + dye * glow * smoothstep(.06, .22, h) * 1.25;
}
float trail(float z) { return 3. * sin(z * .05) + 1.5 * sin(z * .11 + 2.); }
float ground(vec2 p) {
  float far = smoothstep(26., 120., length(p - vec2(0, walk())));
  float h = 1.7 * noise(p * .07 + 4.) + .25 * noise(p * .4);
  h += far * (52. * pow(fbm(p * .021 + 3.), 1.65));
  float path = smoothstep(2.6, .4, abs(p.x - trail(p.y)));
  return h - .22 * path;
}
vec3 hut() { float z = floor(walk() / 60.) * 60. + 58.; vec2 p = vec2(trail(z) + 7.5, z); return vec3(p.x, ground(p), p.y); }
vec3 me() { float z = walk() + 7.5; vec2 p = vec2(trail(z), z); return vec3(p.x, ground(p), p.y); }
vec2 map(vec3 p) {
  vec2 d = vec2((p.y - ground(p.xz)) * .8, 1.);
  float away = p.z - walk();
  if (away < 75.) {
    vec2 i = floor(p.xz / 5.2);
    for (int a = ZERO; a < 4; a++) {
      vec2 c = i + vec2(a & 1, a >> 1) + (step(.5, fract(p.xz / 5.2)) - 1.);
      float n = hash(c);
      vec2 at = (c + .5 + .55 * (vec2(hash(c + 3.), hash(c + 7.)) - .5)) * 5.2;
      if (n < .38 || abs(at.x - trail(at.y)) < 3.4 || length(at - hut().xz) < 6.5) continue;
      float s = 2.3 + 3.2 * hash(c + 1.);
      vec3 q = p - vec3(at.x, ground(at), at.y);
      if (length(q.xz) > 3.4) { d = near(d, vec2(length(q.xz) - 2.2, 2.)); continue; }
      float t = capsule(q, vec3(0), vec3(0, s * .4, 0), .14);
      float ruffle = .10 * sin(atan(q.x, q.z) * 9. + n * 9.);
      for (float k = float(ZERO); k < 4.; k++) t = min(t, cone(q - vec3(0, s * (.22 + .24 * k), 0), s * (.36 - .075 * k) + ruffle, s * .44) * .8);
      d = near(d, vec2(t, 2.));
    }
  }
  vec3 h = p - hut();
  h.xz *= turn(.5);
  if (length(h) < 9.) {
    d = near(d, vec2(box(h - vec3(0, 1.1, 0), vec3(2.3, 1.5, 1.8), .05), 3.));
    vec3 r = h - vec3(0, 2.6, 0);
    d = near(d, vec2(max(abs(dot(vec2(abs(r.z), r.y - 1.35), normalize(vec2(1.35, 2.2)))) - .13, max(abs(r.x) - 2.8, max(-r.y - .35, r.y - 1.6))) * .9, 4.));
    d = near(d, vec2(box(h - vec3(1.3, 3.8, .5), vec3(.28, .9, .28), .03), 5.));
  }
  vec3 q = p - me();
  if (length(q - vec3(0, .9, 0)) < 2.4) {
    float s = sin(walk() * 4.2);
    vec2 b = vec2(capsule(vec3(q.x, q.yz), vec3(.12, .8, 0), vec3(.13, .08, .26 * s), .10), 6.);
    b = near(b, vec2(capsule(q, vec3(-.12, .8, 0), vec3(-.13, .08, -.26 * s), .10), 6.));
    float cape = cone(q - vec3(0, .42, -.05), .46 + .03 * sin(time * 5. + q.y * 5.), 1.55);
    b = near(b, vec2(max(cape * .8, q.y - 1.62), 7.));
    b = near(b, vec2(length(q - vec3(0, 1.62, 0)) - .21, 7.));
    b = near(b, vec2(length(q - vec3(.52, .92, .22)) - .10, 8.));
    d = near(d, b);
  }
  return d;
}
Skin skin(vec3 p, vec3 n, float kind) {
  if (kind < 1.5) {
    float rock = smoothstep(.72, .55, n.y) * smoothstep(20., 40., p.z - walk());
    float steps = smoothstep(.16, .1, length(vec2(abs(p.x - trail(p.z)) - .16, mod(p.z, .8) - .4))) * step(p.z, me().z);
    vec3 c = mix(vec3(.86, .91, .98), vec3(.20, .22, .27) * (.6 + .8 * noise(p.xz * .8)), rock);
    vec3 lamp = me() + vec3(.52, .92, .22) - p, home = hut() + vec3(-2.4, 1.2, -2.) - p;
    vec3 glow = c * vec3(1., .52, .16) * (.75 / (.5 + dot(lamp, lamp)) + 3.4 / (3. + dot(home, home)));
    return Skin(c * (1. - .35 * steps), night() ? glow : vec3(0), .06, 0.);
  }
  if (kind < 2.5) return Skin(mix(vec3(.045, .13, .10), vec3(.82, .89, .96), smoothstep(.25, .62, n.y + .35 * (noise(p * 5.) - .5))), vec3(0), 0., 0.);
  if (kind < 3.5) {
    vec3 h = p - hut();
    h.xz *= turn(.5);
    float window = step(abs(abs(h.x) - 1.15), .42) * step(abs(h.y - 1.35), .42) * step(1.7, abs(h.z)) + step(abs(h.z), .5) * step(abs(h.y - 1.35), .42) * step(2.2, abs(h.x));
    float bars = step(.05, abs(abs(h.x) - 1.15)) * step(.05, abs(h.y - 1.35));
    return Skin(vec3(.26, .14, .075) * (.7 + .5 * step(.12, fract(h.y * 3.4))), vec3(3.2, 1.55, .42) * window * bars, 0., 0.);
  }
  if (kind < 4.5) return Skin(n.y > .1 ? vec3(.88, .93, .99) : vec3(.2, .12, .08), vec3(0), 0., 0.);
  if (kind < 5.5) return Skin(vec3(.3, .28, .27), vec3(0), 0., 0.);
  if (kind < 6.5) return Skin(vec3(.09, .07, .06), vec3(0), 0., 0.);
  if (kind < 7.5) return Skin(vec3(.68, .055, .045), night() ? vec3(.07, .012, .006) : vec3(0), 0., 0.);
  return Skin(vec3(0), vec3(5., 2.6, .8), 0., 0.);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  float z = walk();
  vec2 at = vec2(trail(z) - .9, z);
  ro = vec3(at.x, max(ground(at), me().y) + 1.9, z);
  rd = toEye(uv, ro, vec3(trail(z + 12.) + 1.4, me().y + 2.5, z + 12.), 1.4);
}
vec3 bloom(vec3 ro, vec3 rd) {
  if (!night()) return vec3(0);
  vec3 a = cross(rd, normalize(me() + vec3(.52, .92, .22) - ro)), b = cross(rd, normalize(hut() + vec3(-1.2, 1.4, -1.4) - ro));
  return vec3(1., .52, .16) * (.0009 / (.0010 + dot(a, a)) + .0022 / (.008 + dot(b, b)));
}
