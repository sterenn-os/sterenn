// A launcher climbing out of the clouds to the upper right at dawn: a white
// core under its fairing, two boosters, three flames that light the clouds.
const float S = .58;
const vec3 C = vec3(-.0245, -.0416, 0.);
mat3 pose() { return rotZ(radians(-38.)) * rotX(radians(12.)) * rotY(radians(-24.)); }
const float CORE = .13;       // radius of the core
const float SIDE = .215;      // how far the boosters stand from its axis
const float EXIT = -1.02;     // height of the nozzles' mouths
const float HORIZON = -.5;    // height in the picture of the horizon
vec2 obj(vec3 q) {
  vec3 a = vec3(abs(q.x), q.y, q.z);
  // core, the wider fairing on top with its rounded nose
  float body = sdRoundCyl(q - vec3(0, -.1, 0), .76, CORE, .01);
  body = min(body, sdCone(q - vec3(0, .685, 0), .025, CORE, .155));
  body = min(body, sdRoundCyl(q - vec3(0, .82, 0), .11, .155, .01));
  body = min(body, max(sdEllipsoid(q - vec3(0, .93, 0), vec3(.155, .44, .155)), .93 - q.y));
  // boosters: a pointed nose, a skirt
  vec3 b = a - vec3(SIDE, 0, 0);
  body = min(body, sdRoundCyl(b - vec3(0, -.36, 0), .5, .075, .008));
  body = min(body, sdCone(b - vec3(0, .26, 0), .12, .075, .012));
  body = min(body, sdCone(b - vec3(0, -.88, 0), .03, .085, .075));
  vec2 res = vec2(body, 1.);
  // a duct for the cables down the core, struts to the boosters
  res = opU(res, vec2(sdRoundBox(q - vec3(0, -.1, CORE), vec3(.014, .6, .012), .005), 3.));
  res = opU(res, vec2(min(sdCapsule(a, vec3(.1, -.7, 0), vec3(.16, -.74, 0), .014), sdCapsule(a, vec3(.1, .02, 0), vec3(.16, .06, 0), .014)), 3.));
  // engines: a dark skirt under the core, three bells, one under each booster
  float bells = sdCone(b - vec3(0, -.96, 0), .06, .07, .035);
  for (int i = 0; i < 3; i++) {
    float t = float(i) * 2.0944 + .5;
    bells = min(bells, sdCone(q - vec3(cos(t) * .065, -.95, sin(t) * .065), .07, .058, .03));
  }
  res = opU(res, vec2(min(bells, sdRoundCyl(q - vec3(0, -.87, 0), .02, CORE - .01, .006)), 2.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .9, r.y);
}
// Light of the flames at q (rocket space): rgb and density. Each is narrow
// and white at the nozzle, then wider, orange and thin.
vec4 flame(vec3 q) {
  float y = EXIT - q.y;
  if (y < -.03 || y > 1.6) return vec4(0);
  float t = y / 1.6;
  vec3 w = q + .07 * warp(q * vec3(1.6, .6, 1.6) + vec3(0, 3., 0), 3.5) * (.2 + 2. * t);
  float r = min(length(w.xz), length(vec2(abs(w.x) - SIDE, w.z)));
  float wd = mix(.06, .2, smoothstep(0., .5, t)) * (1. - t * .6);
  float d = exp(-pow(r / wd, 2.)) * smoothstep(-.02, .04, t) * (1. - smoothstep(.45, 1., t));
  float core = exp(-pow(r / (wd * .4), 2.)) * (1. - smoothstep(.05, .5, t));
  vec3 c = mix(hex(0xff5a1f), hex(0xffc34a), sat(d * 1.3 - t * .7));
  return vec4(mix(c, vec3(1., .97, .88), sat(core)) * (1.5 + 4.5 * core), d);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // first light: pale gold along the horizon, the sky still dark overhead,
  // over clouds that the flames light from above
  float up = uv.y - HORIZON;
  vec3 haze = hex(0xffd2a6);
  vec3 col = mix(mix(haze, SKY_IN, smoothstep(.0, .4, up)), SKY_OUT * .3, smoothstep(.3, 1.35, up));
  col += starDust(uv) * smoothstep(.7, 1.3, up) * .7;
  vec3 fire = hex(0xff9a3c) * exp(-length((uv - vec2(-.62, -.74)) * vec2(1., 1.6)) / .3);
  col = cloudSea(col, uv, HORIZON, hex(0x0c2848), haze, 0.) * (1. + 2.2 * fire * step(up, 0.)) + fire * .25 * step(up, 0.);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  float tmax = hit.y > 0. ? hit.x : 9.;
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(hex(0xe6e5df), .3, 0., vec3(0));
    if (hit.y == 1.) {
      vec3 dark = hex(0x23272e);
      float turn = atan(q.z, q.x) / (2. * PI), booster = step(length(vec2(abs(q.x) - SIDE, q.z)), .09) * step(q.y, .42);
      if (booster < .5) {
        // core: black quarters under the fairing, rings where the stages join
        float quarter = step(.5, fract(turn * 4. + .12)) * step(abs(q.y - .5), .05);
        m.alb = mix(m.alb, dark, quarter);
        m.alb = mix(m.alb, dark, step(abs(q.y - .26), .012) + step(abs(q.y + .5), .008) + step(q.y, -.78));
        m.alb *= 1. - .22 * smoothstep(.006, .002, abs(q.y - .71)) - .15 * smoothstep(.004, .001, abs(q.z)) * step(.73, q.y) * step(0., q.x);
      }
      else {
        // boosters: dark noses, a band, dark skirts
        m.alb = mix(m.alb, dark, step(.3, q.y) + step(abs(q.y + .1), .02) + step(q.y, -.8));
      }
      m.rough = mix(.3, .45, step(.5, dot(m.alb, vec3(1.)) < .5 ? 1. : 0.));
    }
    else if (hit.y == 2.) m = Mat(hex(0x565b63), .32, 1., vec3(0));
    else if (hit.y == 3.) m = Mat(hex(0xb9bec6), .4, .8, vec3(0));
    col = light(p, n, v, m);
    // the flames light the tail
    vec3 fl = normalize(pose() * vec3(0, EXIT - .5, 0) * S + C - p);
    col += m.alb * hex(0xff8a3a) * sat(dot(n, fl)) * 1.4 * smoothstep(-.3, -1., q.y);
  }
  // flames: light gathered along the ray, up to the rocket if it is in front
  vec3 acc = vec3(0); float tr = 1.;
  for (int i = 0; i < 90; i++) {
    float t = 4.4 + float(i) * .035 + hash12(gl_FragCoord.xy) * .035;
    if (t > tmax) break;
    vec4 f = flame(transpose(pose()) * (ro + rd * t - C) / S);
    float a = sat(f.a * .5);
    acc += f.rgb * a * tr; tr *= 1. - a;
  }
  col = col * tr + acc;
  fragColor = finish(col, gl_FragCoord.xy);
}
