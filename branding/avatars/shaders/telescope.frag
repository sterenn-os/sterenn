// A telescope on its mount and wooden tripod, its lens turned to the sky,
// set up on a hill on a clear night, the Milky Way rising beside it.
const float S = .80;
const vec3 C = vec3(.0655, .0634, 0.);
mat3 pose() { return rotY(radians(38.)); }
// The camera looks down a little, at the top of a wide rise.
const float PITCH = radians(12.);
const float RISE = 11.;
const float SOIL = C.y - S * .935;
// Height in the picture of the horizon.
const float HORIZON = -.27;
const vec3 HEAD = vec3(0, .16, 0);
// The mount's cross axis: the counterweight hangs along it, the tube rides
// on its other end.
const vec3 CROSS = vec3(-.301, -.382, .874);
vec3 tubeSpace(vec3 q) { return rotZ(radians(-52.)) * (q - HEAD + CROSS * .15); }   // the tube lies along y here, its top towards x
vec2 obj(vec3 q) {
  vec3 t = tubeSpace(q);
  // tube, a wider dew shield at the front with the lens deep inside
  vec2 res = vec2(sdRoundCyl(t, .66, .1, .012), 1.);
  float shield = max(sdRoundCyl(t - vec3(0, .76, 0), .15, .125, .012), -sdCylinder(t - vec3(0, .86, 0), .16, .108));
  res = opU(res, vec2(shield, t.y > .88 || length(t.xz) < .112 ? 2. : 1.));
  res = opU(res, vec2(sdCylinder(t - vec3(0, .85, 0), .01, .11), 3.));
  res = opU(res, vec2(min(sdTorus(t - vec3(0, .6, 0), .1, .016), sdTorus(t - vec3(0, -.62, 0), .096, .014)), 4.));
  // two rings hold the tube on the mount
  res = opU(res, vec2(min(sdRoundCyl(t - vec3(0, .2, 0), .028, .112, .008), sdRoundCyl(t - vec3(0, -.1, 0), .028, .112, .008)), 2.));
  // focuser with its two knobs, a bend, the eyepiece standing on it
  float back = sdRoundCyl(t - vec3(0, -.72, 0), .09, .055, .01);
  back = min(back, sdRoundCyl((t - vec3(0, -.7, 0)).xzy, .1, .022, .008));
  back = min(back, sdRoundBox(t - vec3(.02, -.85, 0), vec3(.055, .05, .05), .015));
  back = min(back, sdRoundCyl((t - vec3(.16, -.85, 0)).yxz, .09, .034, .008));
  res = opU(res, vec2(back, 2.));
  res = opU(res, vec2(sdRoundCyl((t - vec3(.1, -.85, 0)).yxz, .025, .04, .006), 7.));
  // finder on top, on two small feet
  res = opU(res, vec2(sdRoundCyl(t - vec3(.17, .02, 0), .19, .03, .008), 1.));
  res = opU(res, vec2(min(sdRoundCyl(t - vec3(.17, .22, 0), .03, .036, .006), sdRoundCyl(t - vec3(.17, -.17, 0), .02, .033, .006)), 2.));
  res = opU(res, vec2(min(sdCapsule(t, vec3(.1, .12, 0), vec3(.15, .12, 0), .014), sdCapsule(t, vec3(.1, -.08, 0), vec3(.15, -.08, 0), .014)), 2.));
  // mount: a head on the tripod's hub, the cross axis, its counterweight
  float mount = min(sdRoundCyl(q - vec3(0, -.03, 0), .06, .085, .02), sdCapsule(q, vec3(0, .0, 0), HEAD, .06));
  mount = min(mount, sdCapsule(q, HEAD - CROSS * .13, HEAD + CROSS * .1, .05));
  res = opU(res, vec2(mount, 5.));
  res = opU(res, vec2(sdCapsule(q, HEAD, HEAD + CROSS * .52, .016), 7.));
  vec3 w = q - HEAD - CROSS * .38;
  float along = dot(w, CROSS);
  res = opU(res, vec2(max(length(w - CROSS * along) - .085, abs(along) - .05) - .012, 5.));
  // tripod: three wooden legs, a brass shoe on each, a tray between them
  float legs = 1e3, shoes = 1e3, tray = sdRoundCyl(q - vec3(0, -.46, 0), .008, .13, .004);
  for (int i = 0; i < 3; i++) {
    float a = float(i) * 2.0944 + .9;
    vec3 f = vec3(cos(a) * .5, -.9, sin(a) * .5), top = vec3(cos(a) * .05, -.06, sin(a) * .05);
    legs = min(legs, sdCapsule(q, top, f, .03));
    shoes = min(shoes, sdCapsule(q, mix(top, f, .9), f, .034));
    shoes = min(shoes, sdCapsule(q, mix(top, f, .0), mix(top, f, .07), .036));
    tray = min(tray, sdCapsule(q, vec3(0, -.46, 0), mix(top, f, .47), .01));
  }
  res = opU(res, vec2(legs, 6.));
  res = opU(res, vec2(shoes, 4.));
  res = opU(res, vec2(tray, 2.));
  return res;
}
float rocks(vec3 p) {
  float d = min(rock(p, vec4(-.78, .5, .07, 1.), SOIL, RISE), rock(p, vec4(.9, .2, .05, 2.), SOIL, RISE));
  d = min(d, min(rock(p, vec4(-.35, 1.2, .04, 3.), SOIL, RISE), rock(p, vec4(.62, 1.0, .09, 4.), SOIL, RISE)));
  return min(d, min(rock(p, vec4(-1.15, -.5, .11, 5.), SOIL, RISE), rock(p, vec4(.3, 1.5, .035, 6.), SOIL, RISE)));
}
float soil(vec3 p) {
  float d = length(p - vec3(0, SOIL - RISE, 0)) - RISE;
  if (d > .3) return d;
  d -= .2 * smoothstep(.9, 2.6, length(p.xz - C.xz)) * (fbm(vec3(p.xz * .6, 5.), 3) - .45);
  return d - .012 * fbm(vec3(p.xz * 5., 1.), 4);
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  float g = soil(p);
  return opU(vec2(r.x * S * .85, r.y), vec2(min(g, g < .4 ? rocks(p) : g) * .75, 9.));
}
// The sky and the low hills far away.
vec3 far(vec2 uv) {
  float up = uv.y - HORIZON;
  vec3 col = mix(hex(0x1c2c52), hex(0x03050c), smoothstep(-.05, 1.2, up)) + starDust(uv) * smoothstep(0., .3, up);
  // the Milky Way rising on the right
  col += milkyWay(uv, vec2(.5, .3), radians(-62.)) * .4 * smoothstep(0., .35, up);
  // low hills on the horizon
  float hill = HORIZON + .01 + .07 * ridge(uv.x * 1.3 + 5., 1.6, 7., .2);
  return mix(col, hex(0x0b1120), smoothstep(.002, -.002, uv.y - hill));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // moonlight from the upper left, on the telescope more than on the hill,
  // the blue of the night on its edges
  KEYC = vec3(.8, .88, 1.) * 1.6;
  RIMC = hex(0x8fb0ff) * 1.1;
  vec3 col = far(uv);
  mat3 cam = rotX(-PITCH);
  vec3 ro = cam * vec3(0, 0, 6.), rd = cam * normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) m = Mat(hex(0xe6e4dc), .2, 0., vec3(0));
    else if (hit.y == 2.) m = Mat(hex(0x1a1f28), .35, .2, vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xd9a441), .28, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x2f3742), .4, .5, vec3(0));
    else if (hit.y == 6.) {
      // wood: its grain runs down the leg
      float grain = fbm(vec3(q.xz * 60., q.y * 5.), 4);
      m = Mat(mix(hex(0x9a5f2c), hex(0x5e3414), grain), .5, 0., vec3(0));
    }
    else if (hit.y == 7.) m = Mat(hex(0xc9ced4), .22, 1., vec3(0));
    else if (hit.y == 9.) {
      // a hilltop: bare earth and stones, short grass wherever it took
      float stone = step(rocks(p), soil(p));
      vec3 grit = mix(hex(0x6a5a47), hex(0x3d3329), fbm(vec3(p.xz * 2.4, 0.), 5)) * (.75 + .5 * fbm(vec3(p.xz * 30., 2.), 3));
      float grass = smoothstep(.4, .54, fbm(vec3(p.xz * 1.5, 9.), 4) + .12 * fbm(vec3(p.xz * 12., 4.), 3));
      grit = mix(grit, mix(hex(0x1f3018), hex(0x3a4c2a), fbm(vec3(p.xz * vec2(70., 45.), 7.), 3)), grass * .92);
      m = Mat(mix(grit, hex(0x6a665e) * (.7 + .6 * vnoise(p * 60.)), stone) * .42, .95, 0., vec3(0));
    }
    if (hit.y == 9.) { RIMC *= .12; KEYC *= .45; }
    col = light(p, n, v, m);
    if (hit.y == 3.) {
      // the lens: coated glass, mirroring the sky in blue and violet
      float fr = pow(1. - sat(dot(n, v)), 2.);
      vec3 r = reflect(rd, n);
      vec3 t = tubeSpace(q);
      float sheen = smoothstep(.2, -.1, t.x + t.z * .6) * .5;
      col = hex(0x0c1c3a) + mix(hex(0x3f6fe0), hex(0x9a5ad0), sat(fr + sheen)) * (.3 + .6 * fr + sheen) + envMap(r) * .3;
    }
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
