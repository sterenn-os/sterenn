// A rocket climbing to the upper right on its flame.
const float S = .50;
const vec3 C = vec3(.0751, .0736, 0.);
mat3 pose() { return rotZ(radians(-38.)) * rotX(radians(14.)) * rotY(radians(-28.)); }
const float R0 = .31;
float fin(vec3 q) {
  vec3 f = vec3(q.x - .50, q.y + .98 + (q.x - .28) * 1.05, q.z);
  float th = .042 - .03 * smoothstep(.3, .75, q.x);
  float d = sdRoundBox(f, vec3(.25, .27, th), .02);
  return max(d, -(q.x - .2)) * .8;
}
vec2 obj(vec3 q) {
  // body: cylinder, pointed nose, narrower tail
  float body = sdCylinder(q - vec3(0, -.25, 0), .78, R0);
  float nose = max(sdEllipsoid(q - vec3(0, .5, 0), vec3(R0, 1.28, R0)), -(q.y - .5));
  body = min(body, nose);
  body = min(body, sdCone(q - vec3(0, -1.13, 0), .1, .24, R0));
  vec2 res = vec2(body, 1.);
  // nozzle
  float noz = max(sdCone(q - vec3(0, -1.36, 0), .13, .23, .14), -sdCone(q - vec3(0, -1.38, 0), .14, .20, .10));
  res = opU(res, vec2(noz, 2.));
  // three fins
  float f = 1e3;
  for (int i = 0; i < 3; i++) { vec3 a = q; a.xz = rot(float(i) * 2.0944 + .5) * a.xz; f = min(f, fin(a)); }
  res = opU(res, vec2(f, 3.));
  // window: a ring and its glass, facing the front
  vec3 w = q - vec3(0, .32, 0);
  float ring = length(vec2(length(w.xy) - .135, w.z - R0 + .012)) - .03;
  res = opU(res, vec2(ring, 4.));
  // raised bands
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, -.62, 0), .035, R0 + .012, .01), 5.));
  res = opU(res, vec2(sdRoundCyl(q - vec3(0, .5, 0), .02, R0 + .008, .008), 5.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .9, r.y);
}
// Light of the flame at q (rocket space): rgb and density.
vec4 flame(vec3 q) {
  float y = -q.y - 1.42;                   // distance below the nozzle
  if (y < -.05 || y > 2.3) return vec4(0);
  float t = y / 2.3;
  vec3 w = q + .09 * warp(q * vec3(1, .5, 1) + vec3(0, 3., 0), 4.) * (.3 + 2. * t);
  float r = length(w.xz);
  float wd = mix(.13, .26, smoothstep(0., .25, t)) * (1. - t * .85) + .01;
  float d = exp(-pow(r / wd, 2.)) * smoothstep(-.02, .06, t) * (1. - smoothstep(.55, 1., t));
  float core = exp(-pow(r / (wd * .42), 2.)) * (1. - smoothstep(.1, .7, t));
  vec3 c = mix(hex(0xff5a1f), hex(0xffc34a), sat(d * 1.2 - t * .6));
  c = mix(c, vec3(1., .97, .85), sat(core));
  return vec4(c * (1.6 + 4. * core), d);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  float tmax = hit.y > 0. ? hit.x : 9.;
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    vec3 red = hex(0xd43a2a);
    Mat m = Mat(hex(0xdddcd6), .25, 0., vec3(0));
    if (hit.y == 1.) {
      m.alb = mix(m.alb, red, smoothstep(.5, .52, q.y));
      m.alb = mix(m.alb, hex(0x23324a), smoothstep(.02, .0, abs(q.y + .95) - .06));
      // glass of the window
      vec3 w = q - vec3(0, .32, 0);
      float g = smoothstep(.135, .12, length(w.xy)) * step(0., w.z);
      m.alb = mix(m.alb, hex(0x0d2a52), g); m.rough = mix(m.rough, .06, g);
      // panel lines
      m.alb *= 1. - .25 * smoothstep(.012, .004, abs(q.y + .2)) * (1. - g);
    }
    else if (hit.y == 2.) m = Mat(hex(0x4a4f57), .35, 1., vec3(0));
    else if (hit.y == 3.) m = Mat(red, .3, 0., vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xc9ced4), .25, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(red, .3, 0., vec3(0));
    col = light(p, n, v, m);
    // the flame lights the tail
    vec3 fl = normalize(pose() * vec3(0, -1.9, 0) * S + C - p);
    col += m.alb * hex(0xff8a3a) * sat(dot(n, fl)) * 1.6 * smoothstep(-.2, -1.5, q.y);
  }
  // flame: light gathered along the ray, up to the rocket if it is in front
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
