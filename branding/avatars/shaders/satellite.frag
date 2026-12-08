// A satellite above Mars (mars.jpg): a body wrapped in gold foil, two blue
// solar wings of three panels each, a white dish, a camera looking down.
uniform sampler2D mars;
const float S = .50;
const vec3 C = vec3(-.0727, -.0595, 0.);
mat3 pose() { return rotZ(radians(31.)) * rotX(radians(24.)) * rotY(radians(-34.)); }
const mat3 WING = mat3(1, 0, 0, 0, .906, .423, 0, -.423, .906);   // wings turned 25 degrees to the Sun
const float PANEL = .52;      // from one panel of a wing to the next
const vec3 MARS = vec3(1.08, -1.92, 1.72);   // its disc in the picture: middle, radius
vec3 wingSpace(vec3 q) { return WING * (vec3(abs(q.x), q.yz) - vec3(1.22, 0, 0)); }
vec3 dishSpace(vec3 q) { return rotX(radians(-38.)) * rotZ(radians(14.)) * (q - vec3(0, .66, .1)); }
vec2 obj(vec3 q) {
  // body, the ring that held it on its rocket, a radiator on the front
  vec2 res = vec2(sdRoundBox(q, vec3(.37, .46, .37), .05), 1.);
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.5, 0), .04, .29, .012), 4.));
  res = opU(res, vec2(sdRoundBox(q - vec3(-.13, .16, .375), vec3(.17, .2, .012), .006), 7.));
  vec3 a = vec3(abs(q.x), q.yz);
  // wings: a yoke from the body, three panels hinged together, a spar behind
  res = opU(res, vec2(min(sdCapsule(vec3(a.x, abs(a.y), a.z), vec3(.36, .16, 0), vec3(.66, .0, 0), .022), sdCapsule(a, vec3(.6, 0, 0), vec3(.72, 0, 0), .028)), 4.));
  vec3 w = wingSpace(q);
  float k = clamp(floor(w.x / PANEL + .5), -1., 1.);
  res = opU(res, vec2(sdRoundBox(w - vec3(k * PANEL, 0, 0), vec3(.245, .31, .012), .008), 2.));
  res = opU(res, vec2(sdCapsule(w, vec3(-.78, 0, -.03), vec3(.78, 0, -.03), .02), 4.));
  // dish on top, its mast, the feed on three struts
  vec3 d = dishSpace(q);
  res = opU(res, vec2(max(abs(length(d - vec3(0, .62, 0)) - .62) - .012, d.y - .2), 3.));
  float mast = sdCapsule(q, vec3(0, .44, .05), vec3(0, .64, .1), .05);
  for (int i = 0; i < 3; i++) {
    float t = float(i) * 2.0944 + .3;
    mast = min(mast, sdCapsule(d, vec3(cos(t) * .42, .15, sin(t) * .42), vec3(0, .4, 0), .011));
  }
  mast = min(mast, sdRoundCyl(d - vec3(0, .4, 0), .035, .045, .01));
  res = opU(res, vec2(mast, 4.));
  // camera on the front with its lens, a small aerial below, a thruster behind
  vec3 c = (q - vec3(.14, -.16, .4)).xzy;
  res = opU(res, vec2(max(sdRoundCyl(c, .09, .12, .02), -sdCylinder(c - vec3(0, .09, 0), .03, .095)), 6.));
  res = opU(res, vec2(sdCylinder(c - vec3(0, .05, 0), .01, .1), 8.));
  res = opU(res, vec2(min(sdCapsule(q, vec3(.15, -.46, .15), vec3(.22, -.76, .25), .012), sdCone(q - vec3(.225, -.79, .255), .035, .05, .012)), 4.));
  res = opU(res, vec2(sdCone((q - vec3(0, 0, -.42)).xzy, .09, .14, .07), 6.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .9, r.y);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the black of space, the better to see the gold and the wings; the color
  // of the sky is a glow over the edge of Mars
  float high = length(uv - MARS.xy) - MARS.z;
  vec3 col = vec3(.004, .004, .012) + SKY_IN * exp(-max(high, 0.) / .17) + starDust(uv) * smoothstep(0., .35, high);
  // Mars below, in the thin dust of its air
  col = worldBelow(col, uv, MARS, mars, rotY(radians(118.)) * rotX(radians(-52.)), hex(0xe2905a) * .5, 0.);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .4, 0., vec3(0));
    if (hit.y == 1.) {
      // crinkled gold foil
      float e = .012;
      vec3 f = q * 7.;
      vec3 g = vec3(ridged(f + vec3(e * 7., 0, 0), 4), ridged(f + vec3(0, e * 7., 0), 4), ridged(f + vec3(0, 0, e * 7.), 4)) - ridged(f, 4);
      n = normalize(n - pose() * g / e * .018);
      m = Mat(hex(0xffc24a), .36, .6, vec3(0));
    }
    else if (hit.y == 2.) {
      // cells in a fine grid, each a shade of its own, a bare back
      vec3 w = wingSpace(q);
      w.x -= clamp(floor(w.x / PANEL + .5), -1., 1.) * PANEL;
      vec2 at = vec2((w.x + .245) / .49 * 8., (w.y + .31) / .62 * 12.), cell = abs(fract(at) - .5);
      float line = smoothstep(.4, .47, max(cell.x, cell.y));
      float face = step(.006, w.z) * step(abs(w.y), .3) * step(abs(w.x), .235);
      m = Mat(mix(hex(0x1a2f7a), hex(0x2f58c8), hash12(floor(at) + 3. * sign(q.x))), .12, .25, vec3(0));
      m.alb = mix(hex(0xaab0b8), mix(m.alb, hex(0x7d8cb4), line), face);
      if (face < .5) { m.rough = .4; m.metal = 1.; }
    }
    else if (hit.y == 3.) m = Mat(hex(0xdcdcd6), .45, 0., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xaab0b8), .35, 1., vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0x2a2f38), .25, 1., vec3(0));
    else if (hit.y == 7.) m = Mat(hex(0xe4e4df) * (.78 + .22 * step(.5, fract(q.y * 22.))), .35, .2, vec3(0));
    col = light(p, n, v, m);
    if (hit.y == 2.) col += hex(0x6f8dff) * .14 * pow(1. - sat(dot(n, v)), 2.);
    if (hit.y == 8.) {
      // the lens: dark glass with a violet sheen
      float fr = pow(1. - sat(dot(n, v)), 2.);
      col = hex(0x0a1226) + mix(hex(0x3f6fe0), hex(0x9a5ad0), fr) * (.2 + .6 * fr) + envMap(reflect(rd, n)) * .3;
    }
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
