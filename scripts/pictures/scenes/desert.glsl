// A town of sandstone in the late sun, with drones over it.
const float STRIDE = .72, REACH = 150., FOG = 120.;
const int STEPS = 170;
const vec3 SUN = vec3(-.62, .42, .66);
vec3 light() { return vec3(3.0, 2.15, 1.35); }
float walk() { return time * 1.6 + seed * 60.; }

vec3 sky(vec3 rd) {
  float h = max(rd.y, 0.), s = max(dot(rd, SUN), 0.);
  vec3 c = mix(vec3(1.0, .74, .50), vec3(.20, .42, .70), pow(h, .5));
  c += vec3(1., .62, .28) * (.35 * pow(s, 8.) + 3. * pow(s, 900.));
  float cloud = smoothstep(.52, .8, fbm(rd.xz / (h + .16) * 1.1 + seed * 9.));
  return mix(c, vec3(1., .86, .74), cloud * .55 * smoothstep(.02, .25, h));
}
float ground(vec2 p) { return .9 * sin(p.x * .11 + 1.) * sin(p.y * .09) + .35 * noise(p * .5) - .6 * smoothstep(7., 2., abs(p.x)); }
vec3 drone(float i) {
  float z = walk() + 10. + 4.5 * i;
  return vec3(-3.6 + 4.2 * i + 1.3 * sin(time * 1.3 + i * 2.1), 2.7 + .5 * sin(time * 2. + i) + .7 * i, z);
}
vec3 held(vec3 p) {
  p -= vec3(.55 + .02 * sin(time * 3.), 1.62 + .02 * sin(time * 6.), walk());
  p.yz *= turn(.05);
  return p - vec3(.02, -.42, .95);
}
vec2 map(vec3 p) {
  vec2 d = vec2(p.y - ground(p.xz), 1.);
  // Houses in a row on both sides, each with its own height.
  float side = sign(p.x), cell = floor(p.z / 11.), n = hash(vec2(cell, side * 3.) + floor(seed * 9.));
  vec3 q = vec3(abs(p.x) - 11.5 - 2. * n, p.y, mod(p.z, 11.) - 5.5);
  float tall = 2.6 + 3.4 * n;
  float house = box(q - vec3(0, tall * .5, 0), vec3(4.4, tall * .5 + .6, 4.5), .12);
  house = min(house, box(q - vec3(1., tall + 1.2, .8), vec3(2.4, 1.6, 2.6), .1));
  house = max(house, -box(q - vec3(0, tall + .75, 0), vec3(4.1, .5, 4.2), .02) * step(q.x, -1.6) - 9. * step(-1.6, q.x));
  house = max(house, -box(q - vec3(-4.4, 1.0, 1.6), vec3(.45, 1.5, .75), .3));
  house = max(house, -box(vec3(q.x + 4.4, q.y - tall * .72, abs(q.z + 1.4) - 1.0), vec3(.4, .55, .42), .2));
  d = near(d, vec2(house, 2.));
  if (n > .55) d = near(d, vec2(length(q - vec3(1., tall + 2.8, .8)) - 2., 3.));
  // Cloth over the street.
  float at = mod(p.z, 33.) - 9.;
  float hang = 5.4 - 1.1 * (1. - p.x * p.x / 90.) + .1 * sin(p.x * 2. + time * 2.);
  d = near(d, vec2(max(max(abs(p.y - hang) - .03, abs(at) - 1.5 - .3 * sin(p.x)), abs(p.x) - 9.5) * .7, 4.));
  // Crates.
  float c = floor(p.z / 9.);
  vec3 b = p - vec3((hash(c + 5.) - .5) * 11., 0, c * 9. + 4.5);
  b.y -= ground(vec2(p.x - b.x, c * 9. + 4.5)) + .55;
  if (abs(p.x - b.x) > 2.2) { b.xz *= turn(hash(c) * 3.); d = near(d, vec2(box(b, vec3(.62), .05), 5.)); }
  for (float i = float(ZERO); i < 3.; i++) {
    vec3 e = p - drone(i);
    float body = length(e) - .62;
    if (body < 2.) {
      d = near(d, vec2(length(e - vec3(0, 0, -.50)) - .25, 7.));
      body = min(max(body, -(abs(e.y) - .04) * 1.), length(e) - .57);
      vec3 w = vec3(abs(e.x) - 1.15, e.y - .12, e.z);
      body = min(body, min(max(abs(length(w.xz) - .36) - .05, abs(w.y) - .07), capsule(e, vec3(-1.1, .1, 0), vec3(1.1, .1, 0), .06)));
    }
    d = near(d, vec2(body, 6.));
  }
  vec3 g = held(p);
  if (length(g) < 2.) {
    float gun = box(g - vec3(0, .02, 0), vec3(.075, .10, .46), .035);
    gun = min(gun, box(g - vec3(0, -.18, -.24), vec3(.055, .17, .085), .03));
    gun = min(gun, capsule(g, vec3(0, .06, .3), vec3(0, .06, .72), .045));
    d = near(d, vec2(gun, 8.));
    d = near(d, vec2(box(g - vec3(0, .125, .08), vec3(.03, .025, .24), .012), 9.));
    d = near(d, vec2(capsule(g, vec3(.02, -.24, -.26), vec3(.18, -.5, -.9), .085), 10.));
  }
  return d;
}
Skin skin(vec3 p, vec3 n, float kind) {
  if (kind < 1.5) return Skin(mix(vec3(.62, .40, .22), vec3(.80, .58, .36), noise(p.xz * 1.4) * .6 + .4 * noise(p.xz * 19.)), vec3(0), 0., 0.);
  if (kind < 2.5) {
    vec2 g = abs(n.x) > .5 ? p.zy : p.xy;
    float row = floor(g.y / .42), f = fract(g.x / .95 + .5 * mod(row, 2.));
    float seam = smoothstep(.0, .05, fract(g.y / .42)) * smoothstep(0., .03, f);
    vec3 c = mix(vec3(.66, .46, .29), vec3(.84, .64, .43), hash(vec2(row, floor(g.x / .95 + .5 * mod(row, 2.)))) * .5 + .5 * noise(p * .8));
    return Skin(c * mix(.78, 1., seam), vec3(0), 0., 0.);
  }
  if (kind < 3.5) return Skin(vec3(.10, .40, .42), vec3(0), .5, .12);
  if (kind < 4.5) return Skin(mod(floor(p.x * .9), 2.) < 1. ? vec3(.70, .13, .08) : vec3(.88, .72, .48), vec3(.05, .01, 0), 0., 0.);
  if (kind < 5.5) return Skin(vec3(.36, .22, .11) * (.8 + .4 * step(.1, fract(p.y * 3.))), vec3(0), .1, 0.);
  if (kind < 6.5) return Skin(vec3(.13, .15, .17), vec3(0), .8, .15);
  if (kind < 7.5) return Skin(vec3(.2, 0, 0), vec3(4., .25, .10), 0., 0.);
  if (kind < 8.5) return Skin(vec3(.10, .12, .13), vec3(0), .7, .12);
  if (kind < 9.5) return Skin(vec3(.0), vec3(.05, 1.5, 1.1), 0., 0.);
  return Skin(vec3(.16, .12, .09), vec3(0), 0., 0.);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  float z = walk();
  ro = vec3(0, 1.75 + .03 * sin(time * 6.), z);
  rd = toEye(uv, ro, ro + vec3(.9 * sin(time * .5 + seed * 5.), .75, 9.), 1.25);
}
vec3 bloom(vec3 ro, vec3 rd) {
  vec3 c = vec3(1., .6, .3) * .22 * pow(max(dot(rd, SUN), 0.), 6.);
  float shot = fract(time * 2.2);
  if (shot < .3) {
    vec3 from = vec3(.57, 1.3, walk() + 1.9), to = drone(1.);
    vec3 at = mix(from, to, shot / .3) - ro;
    c += vec3(.1, 1., .75) * .004 / (.0006 + dot(cross(rd, normalize(at)), cross(rd, normalize(at)))) * step(0., dot(rd, at));
  }
  return c;
}
