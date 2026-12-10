// A visitor from elsewhere, head and shoulders: large dark eyes, no mouth,
// at home under the amber sky of his world, a ringed giant behind him.
const float S = .54;
const float FAR = -.5;   // height in the picture of the horizon
const vec3 C = vec3(-.0181, .12, 0.);
mat3 pose() { return rotX(radians(3.)) * rotY(radians(-16.)) * rotZ(radians(-2.)); }
vec3 eyeSpace(vec3 a) { return rotZ(radians(-30.)) * rotY(radians(24.)) * (a - vec3(.39, -.06, .585)); }
vec2 obj(vec3 q) {
  vec3 a = vec3(abs(q.x), q.yz);
  // head: a wide skull narrowing to a small chin
  float head = sdEllipsoid(q - vec3(0, .26, -.08), vec3(.98, .88, .9));
  head = smin(head, sdEllipsoid(q - vec3(0, -.42, .14), vec3(.44, .6, .5)), .5);
  // eye sockets pressed in, the eyes almost flush with the skin
  float eye = sdEllipsoid(eyeSpace(a), vec3(.40, .235, .16));
  head = smax(head, -(eye - .03), .08);
  // neck, shoulders in a dark suit
  float neck = sdCapsule(q, vec3(0, -.9, -.06), vec3(0, -1.5, -.12), .27);
  head = smin(head, neck, .16);
  vec2 res = vec2(head, 1.);
  res = opU(res, vec2(eye, 2.));
  float body = sdEllipsoid(q - vec3(0, -2.5, -.15), vec3(1.3, 1.15, .82));
  body = smin(body, sdCapsule(a, vec3(.5, -1.72, -.12), vec3(1.35, -2.05, -.15), .36), .35);
  body = smin(body, sdCapsule(a, vec3(1.4, -2.1, -.15), vec3(1.6, -3.2, -.1), .32), .2);
  res = opU(res, vec2(body, 3.));
  res = opU(res, vec2(sdTorus(q - vec3(0, -1.4, -.1), .38, .1), 4.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .8, r.y);
}
// The ringed giant of his sky, in pale teal bands, lit from the left.
const vec3 GIANT = vec3(.6, .56, .25);   // its middle and its radius
vec3 giant(vec3 col, vec2 uv) {
  vec2 g = uv - GIANT.xy, p = rot(radians(-24.)) * g;
  float r = length(g), ring = length(p * vec2(1., 1. / .2)) / GIANT.z;
  float rings = smoothstep(1.3, 1.34, ring) * smoothstep(2.1, 2.04, ring) * (.6 + .4 * vnoise(vec3(ring * 30., 1., 2.))) * (1. - .8 * smoothstep(1.66, 1.69, ring) * smoothstep(1.76, 1.73, ring));
  vec3 rc = hex(0xe6d6b8) * .9;
  // the rings behind the planet, the planet, then the rings in front
  if (p.y > 0.) col = mix(col, rc, rings * .8);
  if (r < GIANT.z) {
    vec3 n = vec3(g, sqrt(GIANT.z * GIANT.z - r * r)) / GIANT.z;
    vec3 t = rotZ(radians(-24.)) * n;
    float bands = .5 + .5 * sin(t.y * 11. + 3.5 * fbm(vec3(t.x * 2.5, t.y * 7., 1.), 6));
    vec3 c = mix(hex(0x86b4bc), hex(0xd2e2da), bands * .45 + .2 * fbm(vec3(t.x * 6., t.y * 20., 3.), 4));
    float day = smoothstep(-.25, .7, dot(n, normalize(vec3(-.72, .3, .62))));
    vec3 lit = c * (day * 1.15 + .04) + hex(0xf2a35a) * .12 * (1. - day);
    // seen through the amber air, a little veiled
    col = mix(col, mix(lit, col, .18), smoothstep(GIANT.z, GIANT.z - 2.5 / iResolution.y, r));
  }
  if (p.y <= 0.) col = mix(col, rc, rings * .9);
  return col;
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the key light more from the side, the amber of his sky on the other
  LDIR = normalize(vec3(-.74, .45, .5));
  KEYC = vec3(1., .95, .88) * 1.8;
  RIMC = hex(0xffb877) * 1.3;
  // at home on a world of his own: an amber sky turning violet overhead, a
  // ringed giant rising behind him, a small moon, table lands far away
  float up = uv.y - FAR;
  vec3 col = mix(hex(0xf0a862), hex(0x8e5a7e), smoothstep(.02, .8, up));
  col = mix(col, hex(0x231a46), smoothstep(.7, 1.55, up));
  col += starDust(uv) * smoothstep(1., 1.5, up) * .5;
  col = giant(col, uv);
  vec2 m = uv - vec2(-.66, .6);
  float mr = .055, md = length(m);
  if (md < mr) {
    vec3 n = vec3(m, sqrt(mr * mr - md * md)) / mr;
    vec3 lit = hex(0xe8dcc8) * (.55 + .5 * fbm(n * 4. + 2., 4)) * smoothstep(-.1, .4, dot(n, normalize(vec3(-.6, .2, .7))));
    col = mix(col, lit * 1.3, smoothstep(mr, mr - 2.5 / iResolution.y, md));
  }
  float top = FAR + .03 + .17 * ridge(uv.x * .9 + 2., 1.4, 4., 1.);
  col = mix(col, mix(hex(0x6a3448), hex(0x2a1830), smoothstep(.0, .12, top - uv.y)), smoothstep(.003, -.003, uv.y - top));
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y == 2. || (hit.y == 1. && (transpose(pose()) * (ro + rd * hit.x - C) / S).y > -.8))
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .4, 0., vec3(0));
    if (hit.y == 1.) {
      float mot = fbm(q * 3., 5), fine = fbm(q * 40., 4);
      vec3 skin = mix(hex(0x4f8f47), hex(0x8cc061), smoothstep(-.8, .8, q.y) * .75 + mot * .25);
      skin = mix(skin, hex(0x4a8a44), smoothstep(.2, .0, length(eyeSpace(vec3(abs(q.x), q.yz)) * vec3(1., 1.5, 1.)) - .42) * .4);
      skin *= .95 + .1 * fine;
      // darker flecks over the crown, veins at the temples, creases round the neck
      skin = mix(skin, hex(0x3d7a3c), smoothstep(.56, .72, fbm(q * 13. + 3., 4)) * smoothstep(-.3, .6, q.y) * .22);
      skin = mix(skin, hex(0x4f9a6a), smoothstep(.8, .93, ridged(q * 3.2 + 5., 4)) * smoothstep(.45, .8, abs(q.x)) * .35);
      skin *= 1. - .22 * smoothstep(.3, .0, abs(fract(q.y * 7. + .3 * fbm(q * 4., 3)) - .5)) * smoothstep(-.95, -1.1, q.y);
      // pores and fine folds catch the light
      const float e = .012;
      vec3 f = vec3(46., 30., 46.);
      vec3 g = vec3(fbm((q + vec3(e, 0, 0)) * f, 4), fbm((q + vec3(0, e, 0)) * f, 4), fbm((q + vec3(0, 0, e)) * f, 4)) - fbm(q * f, 4);
      n = normalize(n - pose() * g / e * .0028);
      // nostrils: two small slits
      vec3 a = vec3(abs(q.x), q.yz);
      skin *= 1. - .55 * smoothstep(.035, .015, length((a.xy - vec2(.06, -.47)) * vec2(1.6, 1.))) * step(0., q.z);
      m = Mat(skin, .36, 0., vec3(0));
    }
    else if (hit.y == 2.) m = Mat(hex(0x04050a), .03, 0., vec3(0));
    else if (hit.y == 3.) m = Mat(hex(0x23314f) * (.9 + .2 * fbm(q * 7., 4)) + hex(0x4fd0c0) * smoothstep(.03, .015, abs(q.x)) * .5, .5, 0., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xc9ced4), .3, 1., vec3(0));
    col = light(p, n, v, m);
    if (hit.y == 1.) {
      // light glowing through the skin at the edges
      float back = pow(1. - sat(dot(n, v)), 2.5);
      col += hex(0xcfe86a) * .22 * back * (.4 + .6 * sat(dot(n, LDIR) + .5));
    }
    if (hit.y == 2.) {
      vec3 r = reflect(rd, n);
      float fr = pow(1. - sat(dot(n, v)), 3.);
      vec3 L = LDIR;
      col = vec3(.004, .005, .012) + hex(0x7a4a8a) * .5 * fr + hex(0x7fc0ff) * .16 * smoothstep(-.1, -.7, r.y);
      col += vec3(1., .98, .95) * (smoothstep(.95, .985, dot(r, L)) * 2.4 + pow(sat(dot(r, normalize(vec3(.6, .5, .6)))), 60.) * .6);
      // the sky and its stars, mirrored
      col += SKY_IN * .22 * smoothstep(-.2, .8, r.y) + starfield(r.xy * 1.6, 9., .3, 4.) * .5;
    }
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
