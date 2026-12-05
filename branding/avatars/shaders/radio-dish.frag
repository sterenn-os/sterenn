// A radio telescope: a great white dish on its mount, listening to the sky.
const float S = .78;
const vec3 C = vec3(.1816, 0., 0.);
const vec3 HILL = vec3(0., -3.6, 0.);
mat3 pose() { return rotX(radians(6.)) * rotY(radians(-14.)); }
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
  float sa = (floor(a / (2. * PI) * 12.) + .5) / 12. * 2. * PI;
  vec3 rib = vec3(cos(sa), 0, sin(sa));
  res = opU(res, vec2(sdCapsule(d, vec3(0, .02, 0), rib * .7 + vec3(0, .36, 0), .014), 2.));
  // feed held by four struts
  for (int i = 0; i < 4; i++) {
    float b = float(i) * 1.5708 + .78;
    res = opU(res, vec2(sdCapsule(d, vec3(cos(b) * .6, .3, sin(b) * .6), vec3(0, .82, 0), .01), 2.));
  }
  res = opU(res, vec2(sdRoundCyl(d - vec3(0, .82, 0), .05, .06, .015), 3.));
  // mount: a yoke, a tower, a base
  res = opU(res, vec2(sdRoundBox(q - PIVOT - vec3(0, -.06, 0), vec3(.14, .1, .14), .03), 4.));
  res = opU(res, vec2(sdCone(q - vec3(0, -.4, 0), .34, .2, .11), 4.));
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.76, 0), .04, .3, .02), 5.));
  return res;
}
float ground(vec3 p) { vec3 g = p - HILL; return length(g) - 3. - .02 * fbm(g * 3., 4); }
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return opU(vec2(r.x * S * .85, r.y), vec2(ground(p) * .8, 9.));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 ro = vec3(0, .1, 6.), rd = normalize(vec3(uv, -6.));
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
    else if (hit.y == 3.) m = Mat(hex(0xd8402f), .4, 0., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xcfcdc5), .5, 0., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x8d8f92), .7, 0., vec3(0));
    else if (hit.y == 9.) {
      vec3 g = p - HILL;
      m = Mat(mix(hex(0x4a3a2a), hex(0x2a2018), fbm(g * 4., 5)) * (.8 + .4 * fbm(g * 30., 3)), .95, 0., vec3(0));
    }
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
