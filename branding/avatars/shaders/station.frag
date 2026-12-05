// A space station: a long truss, eight solar wings, modules in a cross,
// white radiators.
const float S = .56;
const vec3 C = vec3(.0098, .0688, 0.);
mat3 pose() { return rotZ(radians(-22.)) * rotX(radians(38.)) * rotY(radians(-28.)); }
vec2 obj(vec3 q) {
  // truss
  vec2 res = vec2(sdRoundBox(q, vec3(1.42, .04, .04), .01), 1.);
  // solar wings: two pairs at each end, on both sides of the truss
  vec3 a = vec3(abs(q.x), q.y, abs(q.z));
  float wings = min(sdRoundBox(a - vec3(1.3, 0, .52), vec3(.1, .008, .4), .004), sdRoundBox(a - vec3(1.02, 0, .52), vec3(.1, .008, .4), .004));
  res = opU(res, vec2(wings, 2.));
  res = opU(res, vec2(min(sdCapsule(a, vec3(1.3, 0, 0), vec3(1.3, 0, .9), .012), sdCapsule(a, vec3(1.02, 0, 0), vec3(1.02, 0, .9), .012)), 1.));
  // modules: one along the truss' middle, one across, a node between them
  float mods = sdRoundCyl(q.xzy - vec3(0, .12, -.14).xzy, .5, .1, .03);
  mods = min(mods, sdRoundCyl((q - vec3(0, -.14, .12)).yxz, .34, .09, .03));
  mods = min(mods, sdSphere(q - vec3(0, -.14, .34), .12));
  mods = min(mods, sdRoundCyl(q - vec3(0, -.34, .34), .2, .08, .03));
  res = opU(res, vec2(mods, 3.));
  // radiators: white panels behind the modules
  float rad = min(sdRoundBox(a - vec3(.42, -.02, .0) - vec3(0, 0, 0), vec3(.07, .006, .0), .0), 1e3);
  rad = min(sdRoundBox(vec3(abs(q.x) - .45, q.y - .02, q.z + .36), vec3(.08, .006, .3), .004), 1e3);
  res = opU(res, vec2(rad, 4.));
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
    if (hit.y == 1.) m = Mat(hex(0xaab0b8) * (.75 + .25 * step(.5, fract(q.x * 9.))), .4, 1., vec3(0));
    else if (hit.y == 2.) {
      vec3 a = vec3(abs(q.x), q.y, abs(q.z));
      vec2 cell = fract(vec2(a.x * 10., (a.z - .12) / .8 * 9.));
      float line = max(smoothstep(.1, .04, min(cell.x, 1. - cell.x)), smoothstep(.08, .03, min(cell.y, 1. - cell.y)));
      m = Mat(mix(hex(0xc7892a), hex(0x4a3410), line), .22, .6, vec3(0));
      if (n.y * 1. < 0. && (transpose(pose()) * n).y < 0.) m = Mat(hex(0x8f7f62), .5, .5, vec3(0));
    }
    else if (hit.y == 3.) {
      m = Mat(hex(0xb4b4b0), .42, .25, vec3(0));
      // rings where the modules join, a darker band on each
      float along = q.y > .0 ? q.x : (abs(q.x) < .1 && q.z > .2 ? q.y : q.z);
      m.alb *= 1. - .5 * smoothstep(.03, .012, abs(fract(along * 4.) - .5));
      m.alb = mix(m.alb, hex(0x7f8894), smoothstep(.06, .04, abs(fract(along * 2. + .25) - .5)) * .5);
    }
    else if (hit.y == 4.) m = Mat(hex(0xe6e6e1), .4, 0., vec3(0));
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
