// A space station: a long truss, eight solar wings turned to the Sun,
// modules joined at their nodes, a docked capsule, white radiators.
const float S = .53;
const vec3 C = vec3(.0069, .0844, 0.);
mat3 pose() { return rotZ(radians(-22.)) * rotX(radians(40.)) * rotY(radians(-28.)); }
// A module lying along z, from z0 to z1.
float module(vec3 q, float z0, float z1, float r) {
  return sdRoundCyl(vec3(q.x, q.z - (z0 + z1) * .5, q.y), (z1 - z0) * .5, r, .03);
}
vec2 obj(vec3 q) {
  vec3 a = vec3(abs(q.x), q.y, abs(q.z));
  // truss: a beam, the boxes it carries, the joints that turn the wings
  float truss = sdRoundBox(q, vec3(1.44, .045, .045), .008);
  truss = min(truss, sdRoundBox(a - vec3(.3, .0, 0), vec3(.09, .065, .07), .01));
  truss = min(truss, sdRoundBox(a - vec3(.62, .01, 0), vec3(.06, .07, .06), .01));
  vec2 res = vec2(truss, 1.);
  res = opU(res, vec2(sdRoundCyl((a - vec3(.84, 0, 0)).yxz, .03, .085, .01), 5.));
  // solar wings: two pairs at each end, each a mast between two blankets,
  // each end turned its own way
  float wings = 1e3, masts = 1e3;
  for (int i = 0; i < 2; i++) {
    vec3 w = a - vec3(1.04 + .3 * float(i), 0, 0);
    masts = min(masts, sdCapsule(w, vec3(0), vec3(0, 0, 1.02), .011));
    w.xy = rot(radians(q.x > 0. ? 24. : -17.) * (q.z > 0. ? 1. : -1.)) * w.xy;
    wings = min(wings, sdRoundBox(vec3(abs(w.x) - .068, w.y, w.z - .57), vec3(.056, .004, .44), .003));
  }
  res = opU(res, vec2(wings, 2.));
  res = opU(res, vec2(masts, 1.));
  // radiators: three white panels behind the truss on each side, fanned out
  float rad = 1e3;
  for (int i = -1; i <= 1; i++) {
    vec3 w = vec3(a.x - .46 - .075 * float(i), q.y + .01, q.z + .06);
    w.xy = rot(radians(14.) * float(i)) * w.xy;
    rad = min(rad, sdRoundBox(w - vec3(0, 0, -.3), vec3(.032, .004, .27), .003));
  }
  res = opU(res, vec2(rad, 4.));
  // modules below the truss, end to end along z, two more across at the
  // front node, a dome of windows under the middle one
  vec3 m = q - vec3(0, -.15, 0);
  float mods = min(module(m, -.98, -.56, .085), module(m, -.52, -.14, .078));
  mods = min(mods, sdSphere(m, .115));
  mods = min(mods, module(m, .13, .52, .1));
  mods = min(mods, sdSphere(m - vec3(0, 0, .64), .112));
  mods = min(mods, module(vec3(m.z - .64, m.y, m.x), -.48, -.13, .09));
  mods = min(mods, module(vec3(m.z - .64, m.y, m.x), .13, .56, .098));
  mods = min(mods, sdCapsule(q, vec3(0, -.04, 0), vec3(0, -.1, 0), .05));
  res = opU(res, vec2(mods, 3.));
  res = opU(res, vec2(sdRoundBox(m - vec3(.52, .0, .8), vec3(.1, .012, .07), .006), 1.));
  res = opU(res, vec2(sdCone(m - vec3(0, -.15, .0), .045, .07, .1), 5.));
  // small blue wings on the two rear modules
  float small = sdRoundBox(vec3(abs(m.x) - .3, m.y, m.z + .78), vec3(.18, .004, .055), .003);
  small = min(small, sdRoundBox(vec3(abs(m.x) - .26, m.y, m.z + .33), vec3(.15, .004, .045), .003));
  res = opU(res, vec2(small, 6.));
  // a capsule docked under the rear: bell, body, its own two wings
  vec3 k = m - vec3(0, -.2, -.42);
  float cap = min(sdRoundCyl(k, .08, .055, .02), sdCone(k - vec3(0, -.13, 0), .05, .075, .05));
  res = opU(res, vec2(cap, 7.));
  res = opU(res, vec2(sdRoundBox(vec3(abs(k.x) - .15, k.y - .02, k.z), vec3(.09, .004, .035), .003), 6.));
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
    if (hit.y == 1.) m = Mat(hex(0xaab0b8) * (.7 + .3 * step(.5, fract(q.x * 9.))), .4, .9, vec3(0));
    else if (hit.y == 2.) {
      // gold blankets, their cells in a fine grid, a paler back
      vec2 cell = abs(fract(vec2(abs(q.x) * 36., abs(q.z) * 20.)) - .5);
      float line = smoothstep(.38, .46, max(cell.x, cell.y));
      float tint = hash12(floor(vec2(abs(q.x) * 6., abs(q.z) * 5.)) + sign(q.x) * 3. + sign(q.z));
      m = Mat(mix(hex(0xd08d24) * (.8 + .4 * tint), hex(0x4f3609), line), .2, .7, vec3(0));
      if ((transpose(pose()) * n).y < 0.) m = Mat(hex(0x9a8a6c), .5, .4, vec3(0));
    }
    else if (hit.y == 3.) {
      // white blankets on the rear modules, bare metal on the others,
      // a dark ring where they join, a row of small windows
      vec3 w = q - vec3(0, -.15, 0);
      float across = step(.115, abs(w.x)) * step(.5, w.z);
      float along = across > 0. ? w.x : w.z;
      m = Mat(mix(hex(0xd9d6cc), hex(0xb3b8bf), step(-.05, w.z)), .45, .3 * step(-.05, w.z), vec3(0));
      m.alb *= 1. - .45 * smoothstep(.014, .006, abs(fract(along * 5.5 + .2) - .5) / 5.5);
      m.alb *= .9 + .2 * hash12(vec2(floor(along * 5.5 + .2), across));
      float port = smoothstep(.009, .006, length(vec2(fract(along * 5.5 + .45) - .5, 0.) / 5.5 + vec2(0, w.y - .05)));
      m.alb = mix(m.alb, hex(0x0d1626), port * step(0., w.y)); m.rough = mix(m.rough, .1, port);
    }
    else if (hit.y == 4.) m = Mat(hex(0xecebe6) * (1. - .2 * smoothstep(.42, .48, abs(fract(q.z * 9.) - .5))), .4, 0., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x3a3e46), .4, .8, vec3(0));
    else if (hit.y == 6.) {
      vec2 cell = abs(fract(vec2(q.x * 26., q.z * 30.)) - .5);
      m = Mat(mix(hex(0x1a3a9a), hex(0x8fa0c8), smoothstep(.4, .47, max(cell.x, cell.y))), .18, .3, vec3(0));
    }
    else if (hit.y == 7.) m = Mat(mix(hex(0xd8d6cf), hex(0x2c2f36), step(q.y, -.44)), .5, .1, vec3(0));
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
