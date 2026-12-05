// A radio telescope on dry ground: a great white dish on its tower, its
// receiver held on four struts, a counterweight behind.
const float S = .78;
const vec3 C = vec3(.1737, .0000, 0.);
mat3 pose() { return rotY(radians(-14.)); }
// The camera looks down a little, at the top of a wide rise.
const float PITCH = radians(12.);
const float RISE = 11.;
const float SOIL = C.y - S * .79;
const vec3 PIVOT = vec3(0, .08, 0);
vec3 dishSpace(vec3 q) { return rotZ(radians(-30.)) * rotX(radians(-34.)) * (q - PIVOT); }   // the dish opens along y here
vec2 obj(vec3 q) {
  vec3 d = dishSpace(q);
  float r = length(d.xz);
  // bowl: a shallow cap of a sphere, a rim, ribs behind
  float bowl = max(abs(length(d - vec3(0, 1.02, 0)) - .95) - .012, d.y - .42);
  vec2 res = vec2(bowl, 1.);
  res = opU(res, vec2(sdTorus(d - vec3(0, .42, 0), .752, .02), 2.));
  float a = atan(d.z, d.x);
  float across = abs(fract(a / (2. * PI) * 12.) - .5) * 2. * PI / 12. * r;
  res = opU(res, vec2(max(max(abs(length(d - vec3(0, 1.02, 0)) - .985) - .022, across - .011), max(r - .73, d.y - .4)), 2.));
  // feed held by four struts
  for (int i = 0; i < 4; i++) {
    float b = float(i) * 1.5708 + .78;
    res = opU(res, vec2(sdCapsule(d, vec3(cos(b) * .6, .3, sin(b) * .6), vec3(0, .82, 0), .01), 2.));
  }
  res = opU(res, vec2(sdRoundCyl(d - vec3(0, .82, 0), .05, .06, .015), 3.));
  res = opU(res, vec2(min(sdTorus(d - vec3(0, .1, 0), .42, .016), sdRoundBox(d - vec3(0, -.2, 0), vec3(.16, .08, .1), .02)), 2.));
  res = opU(res, vec2(sdCapsule(d, vec3(0, .02, 0), vec3(0, -.2, 0), .03), 2.));
  // mount: a yoke, a tower, a base
  res = opU(res, vec2(sdRoundBox(q - PIVOT - vec3(0, -.06, 0), vec3(.14, .1, .14), .03), 4.));
  res = opU(res, vec2(sdCone(q - vec3(0, -.4, 0), .34, .2, .11), 4.));
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.76, 0), .04, .3, .02), 5.));
  return res;
}
float rocks(vec3 p) {
  float d = min(rock(p, vec4(-.75, .7, .06, 1.), SOIL, RISE), rock(p, vec4(-.2, 1.1, .035, 2.), SOIL, RISE));
  d = min(d, min(rock(p, vec4(.95, .9, .05, 3.), SOIL, RISE), rock(p, vec4(-1.2, .1, .08, 4.), SOIL, RISE)));
  return min(d, min(rock(p, vec4(.35, 1.35, .045, 5.), SOIL, RISE), rock(p, vec4(-.55, -.9, .1, 6.), SOIL, RISE)));
}
float soil(vec3 p) {
  float d = length(p - vec3(0, SOIL - RISE, 0)) - RISE;
  if (d > .3) return d;
  d -= .22 * smoothstep(1., 2.6, length(p.xz - C.xz)) * (fbm(vec3(p.xz * .55, 3.), 3) - .45);
  return d - .01 * fbm(vec3(p.xz * 4., 1.), 4);
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  float g = soil(p);
  return opU(vec2(r.x * S * .85, r.y), vec2(min(g, g < .4 ? rocks(p) : g) * .75, 9.));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  mat3 cam = rotX(-PITCH);
  vec3 ro = cam * vec3(0, 0, 6.), rd = cam * normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      vec3 d = dishSpace(q);
      float r = length(d.xz), a = atan(d.z, d.x);
      // panels of the dish
      float seam = max(smoothstep(.012, .004, abs(fract(r * 5.) - .5) * .2), smoothstep(.02, .006, abs(fract(a / (2. * PI) * 24.) - .5) * r));
      m = Mat(hex(0xdfddd5) * (1. - .22 * seam), .45, 0., vec3(0));
    }
    else if (hit.y == 2.) m = Mat(hex(0xc4c8cd), .4, .6, vec3(0));
    else if (hit.y == 3.) m = Mat(hex(0x9aa0a8), .35, .8, vec3(0));
    else if (hit.y == 4.) {
      // tower: a door at its foot
      float door = step(abs(q.x), .045) * step(q.y, -.6) * step(0., q.z);
      m = Mat(mix(hex(0xd6d4cc), hex(0x2a3038), door), .5, 0., vec3(0));
    }
    else if (hit.y == 5.) m = Mat(hex(0x8d8f92), .7, 0., vec3(0));
    else if (hit.y == 9.) {
      // dry earth, paler where it is bare, a slab of concrete under the tower
      float stone = step(rocks(p), soil(p)), slab = smoothstep(.02, .0, length(q.xz) - .5);
      vec3 earth = mix(hex(0x7a6248), hex(0x4f3f2e), fbm(vec3(p.xz * 2.2, 0.), 5)) * (.8 + .4 * fbm(vec3(p.xz * 28., 2.), 3));
      earth = mix(earth, hex(0xa9a59c) * (.85 + .3 * fbm(vec3(p.xz * 9., 4.), 3)), slab);
      m = Mat(mix(earth, hex(0x5a5048) * (.7 + .6 * vnoise(p * 60.)), stone), .95, 0., vec3(0));
    }
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
