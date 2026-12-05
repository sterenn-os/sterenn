// A satellite: gold foil body, two blue solar wings, a white dish.
const float S = .55;
const vec3 C = vec3(-.0688, -.0693, 0.);
mat3 pose() { return rotZ(radians(31.)) * rotX(radians(24.)) * rotY(radians(-34.)); }
const mat3 WING = mat3(1, 0, 0, 0, .906, .423, 0, -.423, .906);   // wings turned 25 degrees to the Sun
vec3 dishSpace(vec3 q) { return rotX(radians(-38.)) * rotZ(radians(14.)) * (q - vec3(0, .66, .1)); }
vec2 obj(vec3 q) {
  vec2 res = vec2(sdRoundBox(q, vec3(.37, .46, .37), .05), 1.);
  vec3 a = vec3(abs(q.x), q.yz);
  // wings: an arm, then two panels
  res = opU(res, vec2(sdCapsule(a, vec3(.3, 0, 0), vec3(.56, 0, 0), .03), 4.));
  vec3 w = WING * (a - vec3(1.16, 0, 0));
  float pan = min(sdRoundBox(w - vec3(-.31, 0, 0), vec3(.29, .33, .014), .01), sdRoundBox(w - vec3(.31, 0, 0), vec3(.29, .33, .014), .01));
  res = opU(res, vec2(pan, 2.));
  res = opU(res, vec2(sdCapsule(w, vec3(-.62, 0, -.02), vec3(.62, 0, -.02), .022), 4.));
  // dish on top, its mast and its feed
  vec3 d = dishSpace(q);
  float bowl = max(abs(length(d - vec3(0, .62, 0)) - .62) - .012, d.y - .2);
  res = opU(res, vec2(bowl, 3.));
  res = opU(res, vec2(sdCapsule(q, vec3(0, .44, .05), vec3(0, .64, .1), .05), 4.));
  res = opU(res, vec2(sdCapsule(d, vec3(0, 0, 0), vec3(0, .36, 0), .014), 4.));
  res = opU(res, vec2(sdSphere(d - vec3(0, .38, 0), .05), 5.));
  // camera on the front, antenna below
  res = opU(res, vec2(sdRoundCyl((q - vec3(.0, -.08, .40)).xzy, .06, .13, .02), 6.));
  res = opU(res, vec2(sdCapsule(q, vec3(.15, -.42, .15), vec3(.22, -.78, .25), .014), 4.));
  res = opU(res, vec2(sdSphere(q - vec3(.22, -.8, .25), .04), 5.));
  // thruster at the back
  res = opU(res, vec2(sdCone((q - vec3(0, 0, -.42)).xzy, .09, .14, .07), 6.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .9, r.y);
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
      vec3 a = vec3(abs(q.x), q.yz);
      vec3 w = WING * (a - vec3(1.16, 0, 0));
      vec2 cell = vec2(fract((abs(w.x) - .02) / .58 * 5.), fract((w.y + .33) / .66 * 4.));
      float line = max(smoothstep(.05, .02, min(cell.x, 1. - cell.x)), smoothstep(.04, .015, min(cell.y, 1. - cell.y)));
      float face = step(.008, abs(w.z)) * step(abs(w.y), .31);
      m = Mat(mix(hex(0x0f2468), hex(0x8f9db8), line * face), mix(.14, .4, line), 0., vec3(0));
      m.alb *= .8 + .4 * hash12(floor(vec2((abs(w.x) - .02) / .58 * 5., (w.y + .33) / .66 * 4.)) + 3. * sign(q.x));
      if (w.z < -.008) m = Mat(hex(0x8a8f98), .5, 1., vec3(0));
    }
    else if (hit.y == 3.) m = Mat(hex(0xd2d2cc), .45, 0., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xaab0b8), .35, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0xd8402f), .35, 0., vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0x2a2f38), .2, 1., vec3(0));
    col = light(p, n, v, m);
    if (hit.y == 2.) col += hex(0x4f8dff) * .12 * pow(1. - sat(dot(n, v)), 2.);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
