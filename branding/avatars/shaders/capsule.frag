// A crew capsule coming home under its ring-sail parachute, high above a
// sea of clouds: a white hull scorched by the way down, hatch and windows,
// a charred heat shield.
const float S = .80;
const vec3 C = vec3(.0554, .0200, 0.);
mat3 pose() { return rotZ(radians(8.)) * rotX(radians(-12.)) * rotY(radians(24.)); }
const vec3 TOP = vec3(0, .50, 0), HOOK = vec3(0, -.22, 0), POD = vec3(0, -.70, 0);
const float SAIL = .68;
// where the hatch faces, around the hull
const float HATCH = 1.85;
// Height in the picture of the horizon, where the Sun is.
const float HORIZON = -.36;
const vec2 SOL = vec2(-.7, .52);
vec2 obj(vec3 q) {
  // canopy: a shell swollen between its seams, open below, with a vent at
  // the crown and two rings of slots
  vec3 c = q - TOP;
  float a = atan(c.z, c.x);
  float puff = 1. + .045 * abs(sin(a * 8.)) * smoothstep(.45, -.05, c.y);
  vec3 cq = vec3(c.x / puff, c.y, c.z / puff);
  float shell = abs(sdEllipsoid(cq, vec3(SAIL, .46, SAIL))) - .007;
  shell = max(shell, -(c.y + .02 + .035 * abs(sin(a * 8.))));
  shell = max(shell, -(length(c.xz) - .07));
  shell = max(shell, -(abs(c.y - .385) - .009));
  shell = max(shell, -(abs(c.y - .30) - .008));
  vec2 res = vec2(shell * .7, 1.);
  // lines from the seams down to where they meet, then one riser
  float sa = (floor(a / (2. * PI) * 16.) + .5) / 16. * 2. * PI;
  vec3 rimp = TOP + vec3(cos(sa) * SAIL, -.03, sin(sa) * SAIL);
  res = opU(res, vec2(sdCapsule(q, rimp, HOOK, .0032), 2.));
  res = opU(res, vec2(sdCapsule(q, HOOK, POD + vec3(0, .33, 0), .011), 2.));
  res = opU(res, vec2(sdTorus(q - HOOK, .02, .009), 5.));
  // hull: a blunt cone under a short tunnel, on a rounded heat shield
  vec3 p = q - POD;
  float hull = sdCone(p, .22, .40, .14) - .012;
  hull = min(hull, sdRoundCyl(p - vec3(0, .27, 0), .05, .125, .012));
  res = opU(res, vec2(hull, 3.));
  res = opU(res, vec2(sdTorus(p - vec3(0, .325, 0), .09, .012), 5.));
  res = opU(res, vec2(smin(sdEllipsoid(p - vec3(0, -.235, 0), vec3(.415, .1, .415)), sdTorus(p - vec3(0, -.235, 0), .40, .022), .02), 4.));
  return res;
}
vec2 map(vec3 p) {
  vec2 r = obj(transpose(pose()) * (p - C) / S);
  return vec2(r.x * S * .85, r.y);
}
float box2(vec2 p, vec2 b, float r) { vec2 d = abs(p) - b + r; return length(max(d, 0.)) + min(max(d.x, d.y), 0.) - r; }
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the sky from up here: dark above, pale at the horizon, the Sun on the left
  float up = uv.y - HORIZON, sd = length(uv - SOL);
  vec3 haze = mix(SKY_IN, vec3(1.), .6);
  vec3 col = mix(mix(haze, SKY_IN, smoothstep(.0, .3, up)), SKY_OUT * .4, smoothstep(.25, 1.25, up));
  col += starfield(uv, 9., .14, SEED) * smoothstep(.55, 1.1, up) * .6;
  col += vec3(1., .97, .9) * (glint(uv - SOL, .2) * .7 + exp(-sd / .3) * .4);
  // the clouds part under the capsule: its white hull stands against the sea
  HOLD = vec3(.12, -.6, .42);
  col = cloudSea(col, uv, HORIZON, hex(0x0d3566), haze, .5);
  vec3 ro = vec3(0, 0, 6.), rd = normalize(vec3(uv, -6.));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = transpose(pose()) * (p - C) / S;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      vec3 c = q - TOP;
      float turn = atan(c.z, c.x) / (2. * PI);
      float gore = step(.5, fract(turn * 8.));
      vec3 cloth = mix(hex(0xece8df), hex(0xe2521a), gore);
      cloth = mix(cloth, hex(0xe2521a), step(.39, c.y));
      // tape sewn over each seam, the weave of the cloth
      cloth *= 1. - .22 * smoothstep(.012, .004, abs(fract(turn * 16.) - .5) * length(c.xz) * .39);
      cloth *= .93 + .1 * vnoise(vec3(turn * 900., c.y * 140., 2.));
      // seen from inside, the canopy is in its own shade but lets the day through
      bool inside = dot(n, c / vec3(SAIL, .46, SAIL)) < 0.;
      if (dot(n, v) < 0.) n = -n;
      m = Mat(cloth * (inside ? .5 : 1.), .85, 0., inside ? cloth * .2 : vec3(0));
    }
    else if (hit.y == 2.) m = Mat(hex(0xdcd8cc), .6, 0., vec3(0));
    else if (hit.y == 3.) {
      vec3 pp = q - POD;
      float a = atan(pp.z, pp.x), rad = length(pp.xz);
      // along the hull from the hatch, and up it
      vec2 s = vec2((mod(a - HATCH + PI, 2. * PI) - PI) * rad, pp.y);
      float seams = max(smoothstep(.006, .002, abs(fract(a / (2. * PI) * 12.) - .5) * rad * .52), smoothstep(.006, .002, abs(pp.y - .13)));
      // soot swept up the hull from the heat shield
      float soot = smoothstep(.34, .62, fbm(vec3(a * 9., pp.y * 2.2, 3.), 5) + smoothstep(.22, -.25, pp.y) * .3);
      vec3 paint = mix(hex(0xe9e8e4), hex(0x5c4f45), soot * .85) * (1. - .35 * seams);
      m = Mat(paint, .42, 0., vec3(0));
      // the tunnel on top is bare metal
      if (pp.y > .225) m = Mat(hex(0xaeb4bb), .35, .8, vec3(0));
      float door = box2(s - vec2(0, -.025), vec2(.085, .12), .04);
      m.alb *= 1. - .6 * smoothstep(.008, .003, abs(door));
      // windows: one in the hatch, one on each side of it
      float glass = min(length(s - vec2(0, .03)) - .024, box2(vec2(abs(s.x) - .2, s.y - .05), vec2(.03, .034), .014));
      m.alb = mix(m.alb, hex(0x5d6168), smoothstep(.013, .008, glass));
      if (glass < .0) m = Mat(hex(0x0c1626), .06, 0., vec3(0));
      // thruster ports, in pairs
      float port = length(vec2(abs(abs(s.x) - .36) - .028, s.y + .1)) - .017;
      m.alb = mix(m.alb, hex(0x1c1a19), smoothstep(.004, -.002, port));
    }
    else if (hit.y == 4.) m = Mat(mix(hex(0x2e211b), hex(0x6b4a36), fbm(q * 26., 4)) * (.7 + .5 * vnoise(q * 90.)), .9, 0., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0xb9bec4), .35, .85, vec3(0));
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
