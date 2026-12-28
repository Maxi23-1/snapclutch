// A wet street at night, between neon signs.
const float STRIDE = .9, REACH = 160., FOG = 95.;
const int STEPS = 130;
const vec3 SUN = vec3(-.35, .55, -.76);
vec3 light() { return vec3(.30, .34, .55); }
float drive() { return time * 22. + seed * 40.; }
float bend(float z) { return 9. * sin(z * .011) + 5. * sin(z * .023 + 1.); }
vec3 tone(float n) { return n < .34 ? vec3(1., .12, .55) : n < .67 ? vec3(.1, .75, 1.) : vec3(1., .55, .08); }

vec3 sky(vec3 rd) {
  float h = max(rd.y, 0.);
  vec3 c = mix(vec3(.34, .10, .36), vec3(.02, .025, .09), pow(h, .42));
  c += vec3(.55, .16, .28) * exp(-9. * h);
  vec2 g = rd.xy / max(abs(rd.z), .1) * 90.;
  return c + step(.993, hash(floor(g))) * smoothstep(.12, .5, h) * .7;
}
float carX() { float z = drive() + 6.4; return bend(z) + 1.5 * sin(time * .7 + seed); }
vec2 car(vec3 p, float paint) {
  float body = box(p - vec3(0, .52, 0), vec3(.98, .24, 2.1), .16);
  body = blend(body, box(p - vec3(0, .92, .15), vec3(.70, .26, 1.0), .22), .16);
  body = max(body, -(length(vec3(0, p.y - .36, abs(p.z) - 1.28)) - .43) * step(.6, abs(p.x)) - 9. * step(abs(p.x), .6));
  body = min(body, box(p - vec3(0, 1.12, -1.95), vec3(.94, .035, .20), .03));
  body = min(body, box(vec3(abs(p.x) - .6, p.y - .95, p.z + 1.9), vec3(.04, .18, .1), .02));
  vec2 d = vec2(body, paint);
  vec3 w = vec3(abs(p.x) - .86, p.y - .36, abs(p.z) - 1.28);
  d = near(d, vec2(cylinder(w.yxz, .36, .15) - .02, 5.));
  d = near(d, vec2(box(p - vec3(0, .68, -2.1), vec3(.82, .035, .05), .02), 6.));
  d = near(d, vec2(box(p - vec3(0, .95, -.75), vec3(.55, .16, .20), .1), 7.));
  return d;
}
vec2 map(vec3 p) {
  float x = p.x - bend(p.z);
  vec2 d = vec2(p.y, 1.);
  d = near(d, vec2(box(vec3(abs(x) - 8.2, p.y - .35, 0), vec3(.16, .35, 9.), .05), 2.));
  // Houses on both sides, never wider than their place.
  float side = sign(x), cell = floor(p.z / 14.), n = hash(vec2(cell, side) + seed);
  vec3 h = vec3(abs(x) - 17. - 3. * n, p.y, mod(p.z, 14.) - 7.);
  float tall = 9. + 26. * n * n;
  d = near(d, vec2(box(h - vec3(3., tall, 0), vec3(7., tall, 5.6), .1), 3.));
  // Arches over the road.
  float z = mod(p.z, 46.) - 23.;
  vec2 a = abs(vec2(x, p.y - 2.)) - vec2(9.6, 6.2);
  float frame = abs(length(max(a, 0.)) + min(max(a.x, a.y), 0.)) - .16;
  d = near(d, vec2(max(frame, abs(z) - .16), 4.));
  float mine = drive() + 6.4;
  d = near(d, car(p - vec3(carX(), 0, mine), 10.));
  float his = mine + 13. + 4. * sin(time * .5 + seed * 3.);
  d = near(d, car(p - vec3(bend(his) - 3.2, 0, his), 11.));
  float third = mine + 27.;
  return near(d, car(p - vec3(bend(third) + 3.4, 0, third), 12.));
}
Skin skin(vec3 p, vec3 n, float kind) {
  float x = p.x - bend(p.z);
  if (kind < 1.5) {
    float line = smoothstep(.10, .06, abs(abs(x) - 7.3)) + smoothstep(.09, .05, abs(x)) * step(.45, fract(p.z / 9.));
    float wet = smoothstep(.35, .7, fbm(p.xz * vec2(.35, .12)));
    return Skin(mix(vec3(.05, .05, .065) * (.7 + .6 * noise(p.xz * 14.)), vec3(.75), clamp(line, 0., 1.)), vec3(0), .3, .30 + .55 * wet);
  }
  if (kind < 2.5) return Skin(vec3(.2), tone(step(0., x) * .5) * smoothstep(.5, .7, p.y) * 1.5, .2, .2);
  if (kind < 3.5) {
    float side = sign(x), cell = floor(p.z / 14.), own = hash(vec2(cell, side) + seed);
    vec2 g = abs(n.z) > .5 ? vec2(p.x, p.y) : vec2(p.z, p.y);
    vec2 w = g / vec2(1.25, 1.9), i = floor(w), f = fract(w);
    float on = step(.62, hash(i + own * 31.)) * step(.18, f.x) * step(f.x, .82) * step(.25, f.y) * step(f.y, .78) * step(abs(n.y), .5);
    vec3 glow = mix(vec3(1., .72, .38), vec3(.55, .8, 1.), step(.7, hash(i.yx + own))) * on * (.25 + .5 * hash(i + 3.));
    // A sign down one corner.
    float sign_ = step(.5, own) * step(abs(mod(p.z, 14.) - 3.2), .5) * step(3., p.y) * step(p.y, 9. + 8. * own) * step(.5, abs(n.x));
    return Skin(vec3(.05, .055, .08), glow + tone(hash(own * 7.)) * sign_ * 1.7, .1, 0.);
  }
  if (kind < 4.5) return Skin(vec3(.1), tone(hash(floor(p.z / 46.) + seed)) * 2.6, 0., 0.);
  if (kind < 5.5) return Skin(vec3(.03), vec3(0), .5, 0.);
  if (kind < 6.5) return Skin(vec3(.2, 0, 0), vec3(3.2, .16, .10), 0., 0.);
  if (kind < 7.5) return Skin(vec3(.02, .025, .04), vec3(0), 1., .5);
  vec3 paint = kind < 10.5 ? (seed < .5 ? vec3(.95, .42, .02) : vec3(.85, .06, .10)) : kind < 11.5 ? vec3(.04, .30, .75) : vec3(.72);
  return Skin(paint, paint * .10, 1.4, .38);
}
void eye(vec2 uv, out vec3 ro, out vec3 rd) {
  float z = drive();
  ro = vec3(mix(bend(z), carX(), .7) + .3 * sin(time), 2.15, z);
  rd = toEye(uv, ro, vec3(mix(bend(z + 26.), carX(), .35), 1.55, z + 22.), 1.35);
}
vec3 bloom(vec3 ro, vec3 rd) {
  vec3 c = vec3(0);
  vec3 tail = vec3(carX(), .68, drive() + 4.3) - ro;
  c += vec3(1., .08, .05) * .035 / (.02 + pow(length(cross(rd, tail)), 2.) * 2.) * .5;
  return c;
}
