// An astronaut, head and shoulders: white helmet, gold visor mirroring the
// Earth and the Sun.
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
  // ear pieces
  res = opU(res, vec2(sdRoundCyl((a - vec3(.985, -.08, -.06)).yxz, .07, .2, .03), 8.));
  // suit: chest, shoulders, arms, collar
  float body = sdEllipsoid(q - vec3(0, -2.25, -.12), vec3(1.55, 1.3, 1.02));
  body = smin(body, sdSphere(a - vec3(1.42, -1.82, -.12), .62), .35);
  body = smin(body, sdCapsule(a, vec3(1.55, -1.9, -.1), vec3(1.9, -3.4, .05), .52), .25);
  body = smin(body, sdTorus(q - vec3(0, -1.08, .02), .78, .17), .12);
  res = opU(res, vec2(body, 5.));
  // chest pack and backpack
  vec3 c = rotX(radians(-14.)) * (q - vec3(0, -2.02, .93));
  res = opU(res, vec2(sdRoundBox(c, vec3(.56, .36, .16), .07), 6.));
  res = opU(res, vec2(sdRoundBox(q - vec3(0, -1.55, -1.0), vec3(1.16, 1.3, .44), .22), 7.));
  res = opU(res, vec2(sdCapsule(q, vec3(.86, -.3, -1.05), vec3(.86, .62, -1.05), .028), 11.));
  res = opU(res, vec2(sdSphere(q - vec3(.86, .66, -1.05), .06), 12.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S, r.y);
}
// What the visor mirrors: the Earth's blue limb, the black of space, the Sun.
vec3 visorEnv(vec3 rd) {
  vec3 L = normalize(SUN);
  vec3 c = vec3(.014, .012, .02);
  float hgt = rd.y + .30 - .14 * rd.x + .14 * rd.x * rd.x;
  vec3 w = rd + .25 * warp(rd, 2.);
  float cl = smoothstep(.38, .75, fbm(w * vec3(3., 7., 3.) + 2., 6));
  vec3 earth = mix(hex(0x0b3f96), hex(0xf3f6fa), cl * .9) * (1.15 - .6 * sat(-hgt * 1.1));
  c = mix(c, earth, smoothstep(.0, -.02, hgt));
  c += hex(0x8fd0ff) * exp(-abs(hgt) / .022) * 1.4;
  c += hex(0x2f6fe0) * exp(-max(hgt, 0.) / .12) * .3;
  float sd = dot(rd, L);
  c += vec3(1., .95, .85) * (smoothstep(.993, .9988, sd) * 60. + pow(sat(sd), 220.) * 6. + pow(sat(sd), 10.) * .35);
  return c;
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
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
      vec3 c = rotX(radians(-14.)) * (q - vec3(0, -2.02, .93));
      m = Mat(hex(0xcfd3d6), .5, 0., vec3(0));
      float scr = smoothstep(.02, .0, box2(c.xy - vec2(-.2, .05), vec2(.22, .16), .04));
      m.alb = mix(m.alb, hex(0x16202c), scr); m.rough = mix(m.rough, .12, scr);
      m.emit = hex(0x39c0ff) * .5 * scr * smoothstep(.0, .02, sin(c.y * 60.) * .5 + .3) * step(c.x, -.08);
      vec2 kn = c.xy - vec2(.26, .12);
      m.alb = mix(m.alb, hex(0xd8402f), smoothstep(.085, .07, length(kn)));
      m.alb = mix(m.alb, hex(0xe7b53a), smoothstep(.085, .07, length(kn - vec2(0., -.22))));
    }
    else if (hit.y == 7.) m = Mat(hex(0xbfc2c4) * (.85 + .2 * fbm(q * 6., 4)), .8, 0., vec3(0));
    else if (hit.y == 11.) m = Mat(hex(0x9aa3ad), .3, 1., vec3(0));
    else if (hit.y == 12.) m = Mat(hex(0xd8402f), .4, 0., vec3(0));
    else if (hit.y == 8.) {
      m = Mat(hex(0xdcdfe2), .4, 0., vec3(0));
      m.alb = mix(m.alb, hex(0xc8372d), smoothstep(.12, .105, length(q.yz - vec2(-.08, -.06))));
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
