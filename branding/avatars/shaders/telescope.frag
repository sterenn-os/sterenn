// A telescope on its tripod, pointed at the sky.
const float S = .84;
const vec3 C = vec3(.0664, .0439, 0.);
mat3 pose() { return rotX(radians(8.)) * rotY(radians(-30.)); }
const vec3 HEAD = vec3(0, .12, 0);
vec3 tubeSpace(vec3 q) { return rotZ(radians(-52.)) * (q - HEAD - vec3(0, .1, 0)); }   // the tube lies along y here
vec2 obj(vec3 q) {
  vec3 t = tubeSpace(q);
  // tube, wider dew shield at the front, focuser and eyepiece at the back
  vec2 res = vec2(sdRoundCyl(t - vec3(0, .1, 0), .62, .105, .012), 1.);
  res = opU(res, vec2(max(sdRoundCyl(t - vec3(0, .76, 0), .14, .13, .012), -sdCylinder(t - vec3(0, .86, 0), .1, .11)), 2.));
  res = opU(res, vec2(sdCylinder(t - vec3(0, .74, 0), .01, .106), 3.));
  res = opU(res, vec2(sdRoundCyl(t - vec3(0, -.6, 0), .09, .06, .01), 2.));
  res = opU(res, vec2(sdRoundCyl((t - vec3(-.07, -.68, 0)).yxz, .08, .035, .008), 2.));
  res = opU(res, vec2(sdTorus(t - vec3(0, .25, 0), .103, .014), 4.));
  res = opU(res, vec2(sdTorus(t - vec3(0, -.2, 0), .103, .014), 4.));
  // finder on top
  res = opU(res, vec2(sdRoundCyl(t - vec3(-.15, .0, 0), .2, .03, .008), 2.));
  res = opU(res, vec2(sdCapsule(t, vec3(-.1, .1, 0), vec3(-.14, .1, 0), .012), 4.));
  res = opU(res, vec2(sdCapsule(t, vec3(-.1, -.12, 0), vec3(-.14, -.12, 0), .012), 4.));
  // mount, three legs, a tray between them
  res = opU(res, vec2(sdRoundBox(q - HEAD - vec3(0, -.02, 0), vec3(.07, .1, .07), .02), 5.));
  float legs = 1e3;
  for (int i = 0; i < 3; i++) {
    float a = float(i) * 2.0944 + .6;
    vec3 f = vec3(cos(a) * .5, -.86, sin(a) * .5);
    legs = min(legs, sdCapsule(q, HEAD - vec3(0, .12, 0), f, .03));
    legs = min(legs, sdCapsule(q, vec3(0, -.38, 0), vec3(cos(a) * .24, -.38, sin(a) * .24), .012));
  }
  res = opU(res, vec2(legs, 6.));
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
    if (hit.y == 1.) m = Mat(hex(0xe2e0d8), .25, 0., vec3(0));
    else if (hit.y == 2.) m = Mat(hex(0x1c222c), .35, .2, vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xd9a441), .3, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x2a303a), .4, .4, vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0xb9bec6), .35, 1., vec3(0));
    col = light(p, n, v, m);
    if (hit.y == 3.) {
      // the lens: coated glass, mirroring the sky in blue and violet
      float fr = pow(1. - sat(dot(n, v)), 2.);
      vec3 r = reflect(rd, n);
      col = hex(0x0c1c3a) + mix(hex(0x3f6fe0), hex(0x9a5ad0), fr) * (.25 + .6 * fr) + envMap(r) * .25;
    }
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
