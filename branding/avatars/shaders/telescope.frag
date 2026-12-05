// A telescope on its mount and wooden tripod, its lens turned to the sky.
const float S = .80;
const vec3 C = vec3(.0645, .0517, 0.);
mat3 pose() { return rotX(radians(8.)) * rotY(radians(38.)); }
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
