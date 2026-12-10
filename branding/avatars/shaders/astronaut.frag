// An astronaut, head and shoulders: white helmet with its lamps, gold visor
// mirroring the Sun, the suit's controls on the chest, out in space above
// the Earth (earth.jpg).
uniform sampler2D earth;
const vec3 EARTH = vec3(-.6, -2.3, 2.6);   // its middle and its radius in the picture
const float S = .46;
const vec3 C = vec3(.0137, .17, 0.);
mat3 pose() { return rotX(radians(5.)) * rotY(radians(-22.)) * rotZ(radians(-3.)); }
float box2(vec2 p, vec2 b, float r) { vec2 q = abs(p) - b + r; return length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r; }
// The visor's window on the helmet, as a distance along its surface.
float window(vec3 q) {
  vec3 d = normalize(q);
  return box2(vec2(atan(d.x, d.z), asin(d.y) - .06), vec2(1.02, .56), .46);
}
vec2 obj(vec3 q) {
  float o = window(q), l = length(q);
  float shell = max(l - 1., -max(o * .8, .9 - l));
  vec2 res = vec2(shell, 1.);
  res = opU(res, vec2(max(l - .945, o * .8 - .08), 2.));
  res = opU(res, vec2(length(vec2(o * .85, l - 1.005)) - .055, 3.));
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.93, .02), .085, .74, .04), 4.));
  vec3 a = vec3(abs(q.x), q.yz);
  // hinges of the visor, a lamp at each temple
  res = opU(res, vec2(sdRoundCyl((a - vec3(.985, -.08, -.06)).yxz, .07, .2, .03), 8.));
  res = opU(res, vec2(sdRoundBox(rotY(radians(-38.)) * (a - vec3(.78, .6, .5)), vec3(.13, .1, .1), .035), 11.));
  // suit: chest, shoulders, arms, collar
  float body = sdEllipsoid(q - vec3(0, -2.25, -.12), vec3(1.55, 1.3, 1.02));
  body = smin(body, sdSphere(a - vec3(1.42, -1.82, -.12), .62), .35);
  body = smin(body, sdCapsule(a, vec3(1.55, -1.9, -.1), vec3(1.9, -3.4, .05), .52), .25);
  body = smin(body, sdTorus(q - vec3(0, -1.08, .02), .78, .17), .12);
  res = opU(res, vec2(body, 5.));
  // chest pack and backpack
  vec3 c = rotX(radians(-14.)) * (q - vec3(0, -1.94, .95));
  res = opU(res, vec2(sdRoundBox(c, vec3(.56, .36, .16), .07), 6.));
  res = opU(res, vec2(sdRoundBox(q - vec3(0, -1.55, -1.0), vec3(1.16, 1.3, .44), .22), 7.));
  // on the chest pack: a dial, three switches under their guard
  res = opU(res, vec2(sdRoundCyl((c - vec3(.34, -.04, .18)).xzy, .05, .11, .02), 12.));
  float sw = sdCapsule(vec3(abs(c.x + .2) > .08 ? abs(c.x + .2) - .16 : c.x + .2, c.yz), vec3(0, -.14, .15), vec3(0, -.1, .23), .022);
  res = opU(res, vec2(min(sw, sdRoundBox(c - vec3(-.2, -.24, .17), vec3(.27, .018, .05), .012)), 12.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S, r.y);
}
// What the visor mirrors: the Earth's blue limb, the black of space, the Sun.
vec3 visorEnv(vec3 rd) {
  // what lies before him: the black of space and the Sun, only a faint
  // blue light from the Earth below at the bottom
  vec3 L = normalize(SUN);
  vec3 c = vec3(.014, .012, .02) + hex(0x2f6fe0) * .1 * smoothstep(-.2, -.75, rd.y);
  float sd = dot(rd, L);
  c += vec3(1., .95, .85) * (smoothstep(.993, .9988, sd) * 60. + pow(sat(sd), 220.) * 6. + pow(sat(sd), 10.) * .35);
  return c;
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // out on a spacewalk: the black of space, the Earth turning below
  vec3 col = worldBelow(space(uv), uv, EARTH, earth, rotY(radians(-6.)) * rotX(radians(-118.)), hex(0x5aa8ff), 1.);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y >= 1. && hit.y <= 3.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.9), .35, 0., vec3(0));
    if (hit.y == 1.) m = Mat(hex(0xecebe6), .2, 0., vec3(0));
    else if (hit.y == 3.) m = Mat(hex(0x9aa3ad), .3, 1., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0x2f6fe0), .32, 1., vec3(0));
    else if (hit.y == 5.) {
      float w = fbm(q * 5., 5);
      m = Mat(hex(0xe4e2db) * (.93 + .1 * w), .85, 0., vec3(0));
      float e = .02;
      vec3 f = vec3(1.6, 4.2, 1.6);
      vec3 g = vec3(fbm((q + vec3(e, 0, 0)) * f, 3), fbm((q + vec3(0, e, 0)) * f, 3), fbm((q + vec3(0, 0, e)) * f, 3)) - fbm(q * f, 3);
      n = normalize(n - pose() * g / e * .10);
      // seams around the shoulders and down the chest
      float seam = smoothstep(.022, .008, abs(length(vec3(abs(q.x), q.yz) - vec3(1.42, -1.82, -.12)) - .74));
      m.alb *= 1. - .45 * seam;
      // red band on the upper arm
      float arm = smoothstep(.07, .05, abs(q.y + 2.62 - .12 * abs(q.x))) * step(1.2, abs(q.x));
      m.alb = mix(m.alb, hex(0xc8372d), arm);
    }
    else if (hit.y == 6.) {
      // the chest pack under its cloth cover: a small screen, a red valve
      vec3 c = rotX(radians(-14.)) * (q - vec3(0, -1.94, .95));
      m = Mat(hex(0xd4d5d1) * (.92 + .12 * fbm(q * 9., 4)), .7, 0., vec3(0));
      m.alb *= 1. - .35 * smoothstep(.02, .008, abs(box2(c.xy, vec2(.5, .3), .06)));
      float scr = smoothstep(.015, .0, box2(c.xy - vec2(-.2, .14), vec2(.25, .09), .025));
      m.alb = mix(m.alb, hex(0x10161c), scr); m.rough = mix(m.rough, .12, scr);
      m.emit = hex(0x8dffb8) * .22 * scr * step(.35, hash12(floor(c.xy * vec2(46., 22.)))) * step(abs(fract(c.y * 22.) - .5), .3) * step(abs(c.y - .14), .06) * step(abs(c.x + .2), .21);
      m.alb = mix(m.alb, hex(0xb3261c), smoothstep(.05, .04, length(c.xy - vec2(.36, .2))));
    }
    else if (hit.y == 7.) m = Mat(hex(0xbfc2c4) * (.85 + .2 * fbm(q * 6., 4)), .8, 0., vec3(0));
    else if (hit.y == 11.) {
      // lamp: a white housing, its glass lit from inside
      vec3 l = rotY(radians(-38.)) * (vec3(abs(q.x), q.yz) - vec3(.78, .6, .5));
      float glass = smoothstep(.085, .07, length(l.xy)) * step(.06, l.z);
      m = Mat(mix(hex(0xe2e1dc), hex(0x2a2d33), glass), mix(.4, .1, glass), 0., hex(0xfff1cf) * 1.6 * glass * smoothstep(.07, .0, length(l.xy)));
    }
    else if (hit.y == 12.) m = Mat(hex(0x8e949c), .35, .9, vec3(0));
    else if (hit.y == 8.) {
      m = Mat(hex(0xdcdfe2), .4, 0., vec3(0));
      m = Mat(mix(m.alb, hex(0x5d646e), smoothstep(.12, .105, length(q.yz - vec2(-.08, -.06)))), .4, .5 * smoothstep(.12, .105, length(q.yz - vec2(-.08, -.06))), vec3(0));
    }
    if (hit.y == 2.) {
      vec3 r = reflect(rd, n);
      float fr = pow(1. - sat(dot(n, v)), 4.);
      vec3 e = visorEnv(r);
      vec3 c = mix(e, e * hex(0xffb24a) * 1.5, .62) * (.9 + .5 * fr);
      c += hex(0xffa53a) * (.035 + .25 * fr);
      c *= mix(.55, 1., occlusion(p, n));
      col = c;
    } else col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
