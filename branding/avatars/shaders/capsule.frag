// A capsule coming home under its parachute.
const float S = .78;
const vec3 C = vec3(.0586, .02, 0.);
mat3 pose() { return rotZ(radians(9.)) * rotX(radians(-10.)) * rotY(radians(20.)); }
const vec3 TOP = vec3(0, .46, 0), HOOK = vec3(0, -.42, 0), POD = vec3(0, -.72, 0);
vec2 obj(vec3 q) {
  // canopy: a shell swollen between its seams, open below
  vec3 c = q - TOP;
  float a = atan(c.z, c.x);
  float puff = 1. + .04 * abs(sin(a * 8.)) * smoothstep(.45, -.05, c.y);
  vec3 cq = vec3(c.x / puff, c.y, c.z / puff);
  float shell = abs(sdEllipsoid(cq, vec3(.74, .5, .74))) - .008;
  shell = max(shell, -(c.y + .02 + .03 * abs(sin(a * 8.))));
  shell = max(shell, -(length(c.xz) - .06));
  vec2 res = vec2(shell * .7, 1.);
  // lines from the seams down to the hook
  float sa = (floor(a / (2. * PI) * 16.) + .5) / 16. * 2. * PI;
  vec3 rimp = TOP + vec3(cos(sa) * .74, -.02, sin(sa) * .74);
  res = opU(res, vec2(sdCapsule(q, rimp, HOOK, .0035), 2.));
  res = opU(res, vec2(sdCapsule(q, HOOK, POD + vec3(0, .2, 0), .012), 2.));
  // capsule: a blunt cone on a rounded heat shield
  vec3 p = q - POD;
  float pod = sdCone(p, .17, .30, .11) - .012;
  pod = min(pod, sdRoundCyl(p - vec3(0, .19, 0), .025, .1, .01));
  res = opU(res, vec2(pod, 3.));
  res = opU(res, vec2(sdEllipsoid(p - vec3(0, -.185, 0), vec3(.315, .075, .315)), 4.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .85, r.y);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      vec3 c = q - TOP;
      float gore = step(.5, fract(atan(c.z, c.x) / (2. * PI) * 8.));
      vec3 cloth = mix(hex(0xe9e6de), hex(0xe2591f), gore);
      cloth = mix(cloth, hex(0xe2591f), step(.36, c.y));
      // the inside of the canopy is in its own shade
      bool inside = dot(n, normalize(c / vec3(.74, .5, .74))) < 0.;
      m = Mat(cloth * (inside ? .55 : 1.), .8, 0., cloth * (inside ? .0 : .0));
      if (dot(n, v) < 0.) n = -n;
    }
    else if (hit.y == 2.) m = Mat(hex(0xd8d4c8), .6, 0., vec3(0));
    else if (hit.y == 3.) {
      vec3 pp = q - POD;
      float a = atan(pp.z, pp.x);
      m = Mat(hex(0xc9ced3), .32, .85, vec3(0));
      m.alb *= 1. - .3 * smoothstep(.006, .002, abs(fract(a / (2. * PI) * 10.) - .5) - .49 + .5) ;
      m.alb *= 1. - .3 * smoothstep(.01, .004, abs(pp.y - .02));
      // a window
      float w = smoothstep(.05, .04, length(vec2((fract(a / (2. * PI) * 5. + .12) - .5) * .9, pp.y + .02) * vec2(1., 1.)));
      m.alb = mix(m.alb, hex(0x0f1c33), w); m.metal = mix(m.metal, 0., w); m.rough = mix(m.rough, .08, w);
    }
    else if (hit.y == 4.) m = Mat(hex(0x3a2a22) * (.8 + .4 * fbm(q * 30., 3)), .85, 0., vec3(0));
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
