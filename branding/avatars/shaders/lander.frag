// A lander on the Moon: gold descent stage on four legs, gray cabin, dish.
const float S = .74;
const vec3 C = vec3(-.0146, .06, 0.);
const vec3 HILL = vec3(0., -3.365, 0.);
mat3 pose() { return rotX(radians(10.)) * rotY(radians(32.)); }
float octa(vec3 p, vec3 b) { p.xz = abs(p.xz); float d = max(sdBox(p, b), (p.x + p.z - b.x * 1.45) * .7071); return d; }
vec2 obj(vec3 q) {
  // descent stage
  vec2 res = vec2(octa(q - vec3(0, -.1, 0), vec3(.36, .14, .36)) - .015, 1.);
  // cabin: a faceted block and a round drum
  vec3 c = q - vec3(0, .27, .02);
  float cab = max(sdRoundBox(c, vec3(.25, .2, .2), .03), dot(abs(c.xy), normalize(vec2(1., .8))) - .27);
  res = opU(res, vec2(cab, 2.));
  // four legs with pads, braced
  vec3 a = vec3(abs(q.x), q.y, abs(q.z));
  res = opU(res, vec2(sdCapsule(a, vec3(.3, -.02, .3), vec3(.58, -.52, .58), .024), 3.));
  res = opU(res, vec2(sdCapsule(a, vec3(.26, -.22, .26), vec3(.47, -.33, .47), .016), 3.));
  res = opU(res, vec2(sdRoundCyl(a - vec3(.58, -.55, .58), .02, .1, .015), 4.));
  // engine bell below, dish and antenna above
  res = opU(res, vec2(sdCone(q - vec3(0, -.33, 0), .1, .15, .07), 5.));
  vec3 d = rotZ(radians(-35.)) * rotX(radians(-25.)) * (q - vec3(.3, .62, .0));
  res = opU(res, vec2(max(abs(length(d - vec3(0, .3, 0)) - .3) - .008, d.y - .1), 6.));
  res = opU(res, vec2(sdCapsule(q, vec3(.22, .45, 0), vec3(.3, .62, 0), .014), 3.));
  res = opU(res, vec2(sdCapsule(q, vec3(-.18, .45, -.05), vec3(-.22, .8, -.05), .008), 3.));
  return res;
}
float ground(vec3 p) {
  vec3 g = p - HILL;
  return length(g) - 3. - .02 * fbm(g * 3., 4) + .012 * smoothstep(.3, .0, abs(vnoise(g * 5.) - .5));
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return opU(vec2(r.x * S * .85, r.y), vec2(ground(p) * .8, 9.));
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
    if (hit.y == 1.) {
      float e = .012;
      vec3 f = q * 9.;
      vec3 g = vec3(ridged(f + vec3(e * 9., 0, 0), 4), ridged(f + vec3(0, e * 9., 0), 4), ridged(f + vec3(0, 0, e * 9.), 4)) - ridged(f, 4);
      n = normalize(n - pose() * g / e * .016);
      m = Mat(hex(0xffc24a), .36, .6, vec3(0));
    }
    else if (hit.y == 2.) {
      vec3 c = q - vec3(0, .27, .02);
      m = Mat(hex(0xb4bac2), .4, .7, vec3(0));
      // two dark windows on the front, a hatch below
      float front = step(.17, c.z);
      float win = smoothstep(.008, .0, max(abs(abs(c.x) - .11) - .05, abs(c.y - .07 - (abs(c.x) - .11) * .7) - .03)) * front;
      m.alb = mix(m.alb, hex(0x0f1826), win); m.metal = mix(m.metal, 0., win); m.rough = mix(m.rough, .08, win);
      m.alb *= 1. - .25 * smoothstep(.01, .003, abs(c.y - .02)) * (1. - win);
    }
    else if (hit.y == 3.) m = Mat(hex(0xd8c27a), .4, .8, vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xd9b85a), .45, .7, vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x4a4f57), .4, 1., vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0xd8d8d2), .45, 0., vec3(0));
    else if (hit.y == 9.) {
      vec3 g = p - HILL;
      m = Mat(hex(0x8a8882) * (.5 + .6 * fbm(g * 5., 5)) * (.8 + .4 * fbm(g * 40., 3)), .95, 0., vec3(0));
    }
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
