// A flying saucer over a valley at night: polished metal hull in panels,
// glass dome, a ring of lights in a dark band, its beam down to the firs
// in the mist.
const float S = .68;
const vec3 C = vec3(.0127, .22, 0.);
mat3 pose() { return rotZ(radians(-11.)) * rotX(radians(17.)); }
vec2 obj(vec3 q) {
  // hull: a wide lens, a thick rim, a belly
  float top = sdEllipsoid(q - vec3(0, -.02, 0), vec3(1., .2, 1.));
  float hull = smin(top, sdTorus(q - vec3(0, -.03, 0), .93, .06), .08);
  hull = smin(hull, sdEllipsoid(q - vec3(0, -.14, 0), vec3(.62, .2, .62)), .08);
  hull = smin(hull, sdRoundCyl(q - vec3(0, .1, 0), .05, .5, .04), .05);
  vec2 res = vec2(hull, 1.);
  res = opU(res, vec2(sdTorus(q - vec3(0, -.03, 0), .95, .05), 6.));
  // dome and its collar
  res = opU(res, vec2(max(sdSphere(q - vec3(0, .08, 0), .40), -(q.y - .1)), 2.));
  res = opU(res, vec2(sdTorus(q - vec3(0, .13, 0), .40, .045), 3.));
  // lights under the rim
  float a = atan(q.z, q.x), n = 14.;
  float sa = (floor(a / (2. * PI) * n) + .5) / n * 2. * PI;
  vec3 lp = vec3(cos(sa), 0, sin(sa)) * .985 + vec3(0, -.03, 0);
  res = opU(res, vec2(sdSphere(q - lp, .046), 4.));
  // emitter below
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.33, 0), .03, .26, .02), 5.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .85, r.y);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // a misty night: the haze pales the sky and veils the stars
  vec3 col = mix(hex(0x4a5c66), hex(0x0e1820), smoothstep(-.6, 1.1, uv.y)) + fewStars(uv) * .45 * smoothstep(-.1, .8, uv.y);
  // ridges of firs one behind the other, mist between them, the nearest
  // ones in the light of the beam
  vec2 pool = vec2(-.17, -.86);
  vec3 mist = hex(0x7f9aa0) * .55;
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float hill = -.55 - .13 * k + .32 * fbm(vec3(uv.x * (.8 + .3 * k) + k * 4., 3., 0.), 4), top = hill + firs(uv.x + k * .37, 36. - 9. * k);
    vec3 wood = mix(hex(0x0c3222), hex(0x03130c), k * .5);
    wood += hex(0x9dffd0) * exp(-length((uv - pool) * vec2(1., 1.8)) / .3) * .55 * k;
    col = mix(col, wood, smoothstep(.002, -.002, uv.y - top));
    col = mix(col, mist + hex(0x9dffd0) * exp(-length((uv - pool) * vec2(1., 2.)) / .35) * .4, smoothstep(hill + .01, hill - .17, uv.y) * (.55 - .1 * k));
  }
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  float tmax = hit.y > 0. ? hit.x : 9.;
  // the beam: a cone of light under the saucer, behind and in front of nothing else
  vec3 beam = vec3(0);
  for (int i = 0; i < 70; i++) {
    float t = 4.6 + float(i) * .04 + hash12(gl_FragCoord.xy) * .04;
    if (t > tmax) break;
    vec3 q = transpose(pose()) * (ro + rd * t - C) / S;
    float y = -q.y - .34;
    if (y < 0. || y > 1.9) continue;
    float w = .24 + y * .42, r = length(q.xz);
    float d = smoothstep(w, w * .55, r) * exp(-y * 1.25) * (.8 + .4 * fbm(vec3(q.xz * 6., y * 3.), 3));
    beam += hex(0x9dffd0) * d * .05;
  }
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    float r = length(q.xz);
    Mat m = Mat(vec3(.8), .4, 0., vec3(0));
    if (hit.y == 1.) {
      // polished metal in panels: seams in rings and spokes, each panel
      // a little duller or brighter than its neighbours
      float turn = atan(q.z, q.x) / (2. * PI) * 16., ring = r < .56 ? 0. : (r < .82 ? 1. : 2.);
      float seam = smoothstep(.012, .004, abs(r - .56)) + smoothstep(.012, .004, abs(r - .82));
      seam += smoothstep(.014, .004, abs(fract(turn + ring * .5) - .5) * r * .39) * step(.56, r);
      float panel = hash12(vec2(floor(turn + ring * .5), ring));
      float brush = vnoise(vec3(r * 140., atan(q.z, q.x) * 3., 1.));
      m = Mat(hex(0xd3dae2) * (.86 + .14 * brush) * (.9 + .1 * panel) * (1. - .55 * sat(seam)), .2 + .16 * panel, 1., vec3(0));
      if (q.y < -.1) m.emit = hex(0x9dffd0) * .25 * smoothstep(.6, .2, r);
    }
    else if (hit.y == 2.) m = Mat(hex(0x0d4a46), .05, 0., hex(0x39e0b0) * .10);
    else if (hit.y == 3.) m = Mat(hex(0x8c96a3), .3, 1., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xfff2b0), .3, 0., hex(0xffd75a) * 2.6);
    else if (hit.y == 5.) m = Mat(hex(0xd8fff0), .3, 0., hex(0x9dffd0) * 2.2);
    else if (hit.y == 6.) m = Mat(hex(0x20262e), .35, .6, vec3(0));
    col = light(p, n, v, m);
    if (hit.y == 2.) {
      float fr = pow(1. - sat(dot(n, v)), 3.);
      col += envMap(reflect(rd, n)) * (.3 + .7 * fr);
      col += vec3(1., .98, .94) * smoothstep(.93, .97, dot(n, normalize(SUN + vec3(0, .35, .2)))) * .7;
    }
  }
  // halo of each light on the near side of the rim
  for (int i = 0; i < 14; i++) {
    float a = (float(i) + .5) / 14. * 2. * PI;
    vec3 lp = pose() * (vec3(cos(a), 0, sin(a)) * .985 + vec3(0, -.03, 0)) * S + C;
    if (lp.z < C.z + .1) continue;
    vec3 d = lp - ro;
    float off = length(d - rd * dot(d, rd));
    col += hex(0xffd75a) * .22 * exp(-off * off / .0022);
  }
  col += beam;
  fragColor = finish(col, gl_FragCoord.xy);
}
