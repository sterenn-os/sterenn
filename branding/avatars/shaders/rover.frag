// A rover on a red planet: six wheels, a camera on its mast, a solar deck.
const float S = .82;
const vec3 C = vec3(.0019, .05, 0.);
const vec3 HILL = vec3(0., -3.345, 0.);
mat3 pose() { return rotX(radians(11.)) * rotY(radians(-36.)); }
vec2 obj(vec3 q) {
  // body and its solar deck
  vec2 res = vec2(sdRoundBox(q - vec3(0, -.08, 0), vec3(.42, .09, .26), .03), 1.);
  res = opU(res, vec2(sdRoundBox(q - vec3(-.03, .035, 0), vec3(.46, .012, .31), .008), 2.));
  // six wheels, three a side, and the arms that carry them
  vec3 a = vec3(q.x, q.y, abs(q.z));
  float wh = 1e3, hub = 1e3;
  for (int i = -1; i <= 1; i++) {
    vec3 w = a - vec3(float(i) * .38, -.33, .36);
    wh = min(wh, sdRoundCyl(w.xzy, .055, .14, .03));
    hub = min(hub, sdRoundCyl(w.xzy, .062, .06, .01));
    res = opU(res, vec2(sdCapsule(a, vec3(float(i) * .19, -.12, .3), vec3(float(i) * .38, -.33, .3), .022), 5.));
  }
  res = opU(res, vec2(wh, 3.));
  res = opU(res, vec2(hub, 4.));
  // mast and camera head
  res = opU(res, vec2(sdCapsule(q, vec3(.3, .03, .12), vec3(.3, .46, .12), .022), 5.));
  res = opU(res, vec2(sdRoundBox(q - vec3(.32, .5, .12), vec3(.085, .05, .1), .02), 6.));
  vec3 e = vec3(q.x - .41, q.y - .5, abs(q.z - .12) - .045);
  res = opU(res, vec2(sdRoundCyl(e.yxz, .012, .032, .005), 7.));
  // dish at the back, antenna
  vec3 d = rotZ(radians(25.)) * (q - vec3(-.3, .2, -.1));
  res = opU(res, vec2(max(abs(length(d - vec3(0, .22, 0)) - .22) - .008, d.y - .09), 8.));
  res = opU(res, vec2(sdCapsule(q, vec3(-.3, .04, -.1), vec3(-.3, .2, -.1), .016), 5.));
  res = opU(res, vec2(sdCapsule(q, vec3(-.36, .04, .18), vec3(-.4, .38, .18), .008), 5.));
  return res;
}
float ground(vec3 p) {
  vec3 g = p - HILL;
  return length(g) - 3. - .03 * fbm(g * 2.5, 4) - .012 * smoothstep(.62, .75, vnoise(g * 9.));
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return opU(vec2(r.x * S * .85, r.y), vec2(ground(p) * .75, 9.));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 ro = vec3(0, .12, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) m = Mat(hex(0xdcdad2), .4, 0., vec3(0));
    else if (hit.y == 2.) {
      vec2 cell = fract(vec2(q.x + .03, q.z) / vec2(.92, .62) * vec2(7., 4.) + .5);
      float line = max(smoothstep(.06, .02, min(cell.x, 1. - cell.x)), smoothstep(.06, .02, min(cell.y, 1. - cell.y)));
      m = Mat(mix(hex(0x12296e), hex(0x8f9db8), line * step(0., n.y * 1. + .0) * step(.03, q.y)), .16, 0., vec3(0));
    }
    else if (hit.y == 3.) {
      vec3 a = vec3(q.x, q.y, abs(q.z));
      float i = clamp(floor(q.x / .38 + .5), -1., 1.);
      vec2 w = a.xy - vec2(i * .38, -.33);
      float tread = step(.5, fract(atan(w.y, w.x) / (2. * PI) * 14.));
      m = Mat(hex(0x3a3d44) * (.7 + .5 * tread * smoothstep(.1, .13, length(w))), .7, .3, vec3(0));
    }
    else if (hit.y == 4.) m = Mat(hex(0xb4bac2), .35, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x9aa1ab), .4, 1., vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0xdcdad2), .4, 0., vec3(0));
    else if (hit.y == 7.) m = Mat(hex(0x0c1220), .06, 0., vec3(0));
    else if (hit.y == 8.) m = Mat(hex(0xd8d8d2), .45, 0., vec3(0));
    else if (hit.y == 9.) {
      vec3 g = p - HILL;
      m = Mat(mix(hex(0xa8502a), hex(0x6f3118), fbm(g * 4., 5)) * (.8 + .4 * fbm(g * 30., 3)), .95, 0., vec3(0));
    }
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
