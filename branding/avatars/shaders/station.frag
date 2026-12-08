// A space station above the Earth (earth.jpg): a long truss of gear, eight
// solar wings turned to the Sun, pleated radiators, modules joined at their
// nodes, two docked ships and a robot arm.
uniform sampler2D earth;
const float S = .53;
const vec3 C = vec3(.0167, .1342, 0.);
mat3 pose() { return rotZ(radians(-22.)) * rotX(radians(40.)) * rotY(radians(-28.)); }
// How far the eye is: near enough for the near wings to look larger.
const float EYE = 3.6;
// Height of the modules' axis under the truss.
const float DECK = -.16;
const vec3 EARTH = vec3(-.3, -2.36, 1.95);   // its disc in the picture: middle, radius
// A module along y, from y0 to y1: a drum whose ends taper to a docking ring.
float module(vec3 p, float y0, float y1, float r) {
  float h = (y1 - y0) * .5;
  p.y -= (y0 + y1) * .5;
  float ends = sdCone(vec3(p.x, abs(p.y) - h + .025, p.z), .025, r, r * .62);
  return min(sdRoundCyl(p, h - .05, r, .012), ends);
}
// A box of gear on the truss, in the cell i of its length.
float gear(vec3 a, float i) {
  float h1 = hash12(vec2(i, 3.)), h2 = hash12(vec2(i, 7.));
  if (i > 12.) return 1e3;
  return sdRoundBox(a - vec3((i + .5) * .11, (h1 - .5) * .03, (h2 - .5) * .03), vec3(.028 + .02 * h1, .042 + .022 * h2, .042 + .022 * h1), .006);
}
vec2 obj(vec3 q) {
  vec3 a = vec3(abs(q.x), q.y, abs(q.z));
  // truss: a beam, boxes of gear along it, the joints that turn the wings
  float truss = sdRoundBox(q, vec3(1.43, .034, .034), .006);
  float cell = floor(a.x / .11);
  truss = min(truss, min(gear(vec3(a.x, q.y, q.z), cell), gear(vec3(a.x, q.y, q.z), cell + (fract(a.x / .11) > .5 ? 1. : -1.))));
  vec2 res = vec2(truss, 1.);
  res = opU(res, vec2(sdRoundCyl((a - vec3(.84, 0, 0)).yxz, .03, .085, .01), 5.));
  // solar wings: two pairs at each end, each a mast between two blankets
  // out of a box, each end turned its own way
  float wings = 1e3, masts = 1e3;
  for (int i = 0; i < 2; i++) {
    vec3 w = a - vec3(1.04 + .3 * float(i), 0, 0);
    masts = min(masts, sdCapsule(w, vec3(0), vec3(0, 0, 1.03), .009));
    w.xy = rot(radians(q.x > 0. ? 24. : -17.) * (q.z > 0. ? 1. : -1.)) * w.xy;
    masts = min(masts, sdRoundBox(w - vec3(0, 0, .105), vec3(.13, .012, .02), .005));
    wings = min(wings, sdRoundBox(vec3(abs(w.x) - .07, w.y, w.z - .58), vec3(.058, .003, .45), .002));
  }
  res = opU(res, vec2(wings, 2.));
  res = opU(res, vec2(masts, 1.5));
  // radiators: three pleated white panels behind the truss on each side,
  // a smaller one hanging under each pair of wings
  float rad = 1e3;
  for (int i = -1; i <= 1; i++) {
    vec3 w = vec3(a.x - .47 - .082 * float(i), q.y, q.z + .05);
    w.xy = rot(radians(9.) * float(i)) * w.xy;
    rad = min(rad, sdRoundBox(w - vec3(0, .012 * sin(w.z * 60.), -.31), vec3(.036, .003, .27), .002));
  }
  vec3 pv = a - vec3(1.19, -.03, 0);
  pv.yz = rot(radians(-24.)) * pv.yz;
  rad = min(rad, sdRoundBox(pv - vec3(0, -.2, .008 * sin(pv.y * 70.)), vec3(.04, .18, .003), .002));
  res = opU(res, vec2(rad, 4.));
  // modules under the truss, end to end from the rear: service module,
  // cargo block, a node, the laboratory, a second node
  vec3 m = q - vec3(0, DECK, 0);
  vec3 along = m.xzy, across = m.zxy;
  float mods = min(module(along, -1.0, -.60, .082), module(along, -.57, -.16, .076));
  mods = min(mods, module(along, -.14, .12, .09));
  mods = min(mods, module(along, .14, .56, .096));
  mods = min(mods, module(along, .58, .82, .09));
  mods = min(mods, sdSphere(m - vec3(0, 0, -.93), .078));
  // across the first node: an airlock, a longer module with a dome of
  // windows under its end
  mods = min(mods, module(across, .08, .30, .072));
  mods = min(mods, module(across, -.40, -.08, .08));
  // across the second node: two laboratories, the longer one with a store
  // on top
  across.x -= .70;
  mods = min(mods, module(across, .08, .44, .088));
  mods = min(mods, module(across, -.66, -.08, .1));
  mods = min(mods, sdRoundCyl(m - vec3(-.5, .14, .70), .06, .066, .012));
  mods = min(mods, sdCapsule(q, vec3(0, -.03, .02), vec3(0, DECK + .08, .02), .045));
  res = opU(res, vec2(mods, 3.));
  res = opU(res, vec2(sdCone(m - vec3(-.36, -.11, .0), .035, .05, .078), 5.));
  // a porch of experiments at the end of the long laboratory
  res = opU(res, vec2(sdRoundBox(m - vec3(-.80, -.02, .70), vec3(.12, .016, .085), .006), 1.));
  // small blue wings on the two rear modules
  float small = sdRoundBox(vec3(abs(m.x) - .31, m.y, m.z + .80), vec3(.2, .003, .05), .002);
  small = min(small, sdRoundBox(vec3(abs(m.x) - .25, m.y, m.z + .36), vec3(.15, .003, .04), .002));
  // a ship docked under the rear: bell, body, its own two wings
  vec3 k = m - vec3(0, -.21, -.42);
  float ship = min(sdRoundCyl(k, .08, .055, .02), sdCone(k - vec3(0, -.13, 0), .05, .075, .05));
  small = min(small, sdRoundBox(vec3(abs(k.x) - .15, k.y - .02, k.z), vec3(.09, .003, .035), .002));
  res = opU(res, vec2(small, 6.));
  // a capsule docked at the front, on its trunk
  vec3 d = (m - vec3(0, 0, .93)).xzy;
  ship = min(ship, min(sdCone(d, .085, .058, .095) - .008, sdRoundCyl(d - vec3(0, .16, 0), .07, .092, .008)));
  res = opU(res, vec2(ship, 7.));
  // the arm, from its cart on the truss over to the laboratory
  vec3 e0 = vec3(.2, .05, .05), e1 = vec3(.31, .33, .2), e2 = vec3(.14, .12, .52);
  float arm = min(sdCapsule(q, e0, e1, .013), sdCapsule(q, e1, e2, .013));
  arm = min(arm, min(sdSphere(q - e1, .024), sdSphere(q - e2, .022)));
  res = opU(res, vec2(min(arm, sdRoundBox(q - vec3(.2, .05, .05), vec3(.045, .016, .06), .006)), 8.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .8, r.y);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the black of space, the better to see the station; the color of the sky
  // is a glow over the edge of the Earth
  float high = length(uv - EARTH.xy) - EARTH.z;
  vec3 col = vec3(.004, .004, .012) + SKY_IN * 1.15 * exp(-max(high, 0.) / .3) + starDust(uv) * smoothstep(0., .35, high);
  col = worldBelow(col, uv, EARTH, earth, rotY(radians(-6.)) * rotX(radians(-118.)), hex(0x5aa8ff), 1.);
  vec3 ro = vec3(0, 0, EYE), rd = normalize(vec3(uv, -EYE));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    vec3 up = transpose(pose()) * n;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      // the truss: struts in triangles over the dark of its inside, gear in
      // white, gray or gold wrapping
      float cell = floor(abs(q.x) / .11), kind = hash12(vec2(cell, sign(q.x) + 5.));
      float strut = abs(fract(abs(q.x) * 18. + (abs(up.y) > .6 ? q.z : q.y) * 13.) - .5);
      vec3 beam = mix(hex(0x30343c), hex(0xb9bec6), smoothstep(.3, .2, strut));
      vec3 wrap = kind < .45 ? hex(0xdddcd6) : kind < .8 ? hex(0x9aa0a9) : hex(0xc79a3c);
      bool onGear = max(abs(q.y), abs(q.z)) > .037 && abs(q.x) < 1.42;
      m = Mat(onGear ? wrap * (.85 + .3 * hash12(floor(q.xy * 40.))) : beam, onGear ? .55 : .4, onGear ? .15 : .7, vec3(0));
    }
    else if (hit.y == 1.5) m = Mat(hex(0xc4c8cd), .4, .7, vec3(0));
    else if (hit.y == 2.) {
      // the blankets: amber cells in fine pleats, each pleat catching the
      // light its own way, a paler back
      float pleat = floor(abs(q.z) * 64.), fold = abs(fract(abs(q.z) * 64.) - .5);
      float tint = hash12(vec2(pleat, sign(q.x) * 3. + sign(q.z)));
      vec3 cells = mix(hex(0x9c5f14), hex(0xd89a2c), tint * tint) * (1. - .55 * smoothstep(.34, .47, fold));
      cells *= 1. - .35 * smoothstep(.42, .48, abs(fract(q.x * 120.) - .5));
      m = Mat(cells, .22 + .2 * tint, .75, vec3(0));
      n = normalize(n + pose() * vec3(0, 0, (tint - .5) * .25));
      if (up.y < 0.) m = Mat(hex(0xa39070) * (.8 + .3 * tint), .5, .4, vec3(0));
    }
    else if (hit.y == 3.) {
      // modules: quilted white blankets with rings and handrails, bare
      // metal where they taper, darker and warmer at the rear
      vec3 w = q - vec3(0, DECK, 0);
      bool isAcross = abs(w.x) > .1 && (abs(w.z) < .11 || abs(w.z - .70) < .12);
      float t = isAcross ? w.x : w.z, turn = isAcross ? atan(w.y, w.z) : atan(w.y, w.x);
      vec3 skin = mix(hex(0xc9c2ae), hex(0xe4e3de), smoothstep(-.2, -.1, w.z));
      skin *= .86 + .2 * fbm(vec3(t * 14., turn * 2., 3.), 3);
      skin *= 1. - .4 * smoothstep(.012, .004, abs(fract(t * 9. + .3) - .5) / 9.);
      skin = mix(skin, hex(0xc9a227), smoothstep(.02, .008, abs(fract(turn / (2. * PI) * 5.) - .5)) * step(.3, fract(t * 9. + .3)) * .8);
      m = Mat(skin, .6, .05, vec3(0));
      // a few round windows along the side that looks down
      float pane = length(vec2((fract(t * 9. + .8) - .5) / 9., (turn + 2.2) * .09)) - .011;
      if (pane < 0. && !isAcross && w.z < .5) m = Mat(hex(0x0d1626), .08, 0., vec3(0));
      if (w.y > .09) m = Mat(hex(0xd9d7d0), .55, .05, vec3(0));
    }
    else if (hit.y == 4.) m = Mat(hex(0xeeede8) * (1. - .28 * smoothstep(.3, .48, abs(fract((abs(q.x) > 1. ? q.y * 11. : q.z * 9.5)) - .5))), .4, 0., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x3a3e46), .4, .8, vec3(0));
    else if (hit.y == 6.) {
      vec2 grid = abs(fract(vec2(q.x * 40., q.z * 50.)) - .5);
      m = Mat(mix(hex(0x16307c), hex(0x7f93c4), smoothstep(.4, .47, max(grid.x, grid.y))), .2, .4, vec3(0));
    }
    else if (hit.y == 7.) {
      // the ships: a white capsule on a trunk half dark with cells, a
      // green-gray ship with a dark bell
      vec3 w = q - vec3(0, DECK, 0);
      m = Mat(mix(hex(0xb7b9a8), hex(0x2c2f36), step(w.y, -.29)), .5, .1, vec3(0));
      if (w.z > .7) m = Mat(mix(hex(0xe9e8e3), hex(0x232a3a), step(1.02, w.z) * step(0., w.x + w.y) * step(w.z, 1.155)), .4, .1, vec3(0));
    }
    else if (hit.y == 8.) m = Mat(mix(hex(0xe8e7e2), hex(0x4a4e57), smoothstep(.03, .022, min(length(q - vec3(.31, .33, .2)), length(q - vec3(.14, .12, .52))))), .45, .1, vec3(0));
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
