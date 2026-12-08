// A lander on the Moon: a faceted cabin on a stage wrapped in gold foil,
// four legs on their pads, a ladder down the front one, hills in hard
// light behind, the Earth (earth.jpg) up in the sky.
uniform sampler2D earth;
const float S = .80;
const vec3 C = vec3(.0371, .07, 0.);
mat3 pose() { return rotY(radians(-52.)); }
const vec3 PAD = vec3(.80, -.66, 0.);     // middle of a pad, its leg along x
const vec3 CABIN = vec3(0., .29, 0.);
const vec3 WINDOW = vec3(.7222, 0., .6917);   // where a slanted face of the cabin looks, the other mirrored in z
// The camera looks down a little, at the top of a wide rise.
const float PITCH = radians(12.);
const float RISE = 11.;
const float SOIL = C.y + S * (PAD.y - .014);
// Height in the picture of the far plain; where the Earth hangs, how large.
const float FAR = -.2;
const vec3 HOME = vec3(-.6, .5, .175);

float octa(vec3 p, vec3 b) { p.xz = abs(p.xz); return max(sdBox(p, b), (p.x + p.z - b.x * 1.45) * .7071); }
// A dish that opens along y: how deep, and the radius of its curve.
float dish(vec3 d, float deep, float curve) { return max(abs(length(d - vec3(0, curve, 0)) - curve) - .006, d.y - deep); }
// The leg along x: a main strut wrapped in foil, bare braces, a pad.
vec2 leg(vec3 a) {
  vec3 top = vec3(.43, -.01, 0), knee = vec3(.61, -.33, 0), b = vec3(a.x, a.y, abs(a.z));
  float bare = min(sdCapsule(a, knee, PAD + vec3(-.02, .04, 0), .022), sdCapsule(b, knee, vec3(.34, -.21, .21), .013));
  bare = min(bare, sdCapsule(b, top, vec3(.33, .02, .14), .016));
  float pad = max(sdRoundCyl(a - PAD, .022, .115, .014), -sdSphere(a - PAD - vec3(0, .2, 0), .2));
  return opU(vec2(min(sdCapsule(a, top, knee, .036), pad), 3.), vec2(bare, 4.));
}
vec2 obj(vec3 q) {
  // descent stage, its engine, its four legs
  vec2 res = vec2(octa(q - vec3(0, -.11, 0), vec3(.36, .13, .36)) - .012, 1.);
  res = opU(res, vec2(sdCone(q - vec3(0, -.36, 0), .11, .17, .07), 5.));
  res = opU(res, leg(abs(q.x) > abs(q.z) ? vec3(abs(q.x), q.y, q.z) : vec3(abs(q.z), q.y, q.x)));
  // ladder down the front leg, from a porch at the hatch
  vec3 up = vec3(.47, .03, 0), along = normalize(vec3(.19, -.34, 0)), m = vec3(q.x, q.y, abs(q.z));
  float rung = (floor(clamp(dot(q - up, along), 0., .38) / .055) + .5) * .055;
  float ladder = sdCapsule(m, up + vec3(0, 0, .062), up + along * .4 + vec3(0, 0, .062), .009);
  ladder = min(ladder, sdCapsule(m, up + along * rung, up + along * rung + vec3(0, 0, .062), .007));
  ladder = min(ladder, sdRoundBox(q - vec3(.4, .045, 0), vec3(.08, .008, .085), .004));
  res = opU(res, vec2(ladder, 4.));
  // cabin: a block cut in facets, a flat nose between two slanted faces,
  // a tank bulging on each side, the docking tunnel on top
  vec3 c = q - CABIN, f = vec3(c.x, c.y, abs(c.z));
  float cab = max(max(abs(c.x + .035) - .265, abs(c.y + .01) - .25), f.z - .3);
  cab = max(cab, dot(f.xz, WINDOW.xz) - .235);
  cab = max(cab, dot(f, normalize(vec3(.5, .62, .3))) - .29);
  cab = max(cab, dot(f.yz, vec2(.7071)) - .35);
  cab = max(cab, dot(vec2(c.x, -c.y), vec2(.7071)) - .31) - .01;
  cab = min(cab, sdEllipsoid(f - vec3(-.12, -.05, .28), vec3(.15, .16, .09)));
  cab = min(cab, sdRoundCyl(c - vec3(-.06, .25, 0), .04, .095, .012));
  res = opU(res, vec2(cab, 2.));
  // thrusters at the four upper corners, each on its arm
  vec3 e = vec3(abs(c.x + .04), c.y - .2, abs(c.z)) - vec3(.25, 0, .4);
  res = opU(res, vec2(min(sdRoundBox(e, vec3(.024), .008), sdCapsule(e, vec3(0), vec3(-.06, -.05, -.12), .012)), 4.));
  float jets = min(sdCone(vec3(e.x, abs(e.y) - .045, e.z), .02, .026, .011), sdCone(vec3(e.z, e.x - .045, e.y), .02, .011, .026));
  res = opU(res, vec2(min(jets, sdCone(vec3(e.x, e.z - .045, e.y), .02, .011, .026)), 5.));
  // on top: a small dish looking ahead, a larger one on a boom, an aerial
  res = opU(res, vec2(sdCapsule(c, vec3(.06, .22, .1), vec3(.1, .31, .1), .014), 4.));
  res = opU(res, vec2(dish(rotZ(radians(-62.)) * (c - vec3(.1, .32, .1)), .035, .1), 6.));
  res = opU(res, vec2(sdCapsule(c, vec3(-.14, .16, -.2), vec3(-.2, .47, -.3), .014), 4.));
  res = opU(res, vec2(dish(rotZ(radians(28.)) * rotX(radians(-30.)) * (c - vec3(-.2, .48, -.3)), .06, .17), 6.));
  res = opU(res, vec2(sdCapsule(c, vec3(-.24, .16, .16), vec3(-.3, .5, .2), .007), 4.));
  return res;
}
vec3 inLander(vec3 p) { return transpose(pose()) * (p - C) / S; }
// Height of the ground above the smooth rise: craters with raised rims,
// each (x, z, radius), then fine grain.
float crater(vec2 p, vec3 c) {
  float r = length(p - c.xy) / c.z;
  return c.z * (.14 * exp(-pow((r - 1.) / .22, 2.)) - .3 * smoothstep(1., .2, r));
}
float relief(vec3 p) {
  float h = crater(p.xz, vec3(-1.05, .55, .26)) + crater(p.xz, vec3(.95, 1.05, .17)) + crater(p.xz, vec3(.25, 1.25, .08));
  h += crater(p.xz, vec3(1.25, -.9, .34)) + crater(p.xz, vec3(-.55, -1.5, .3)) + crater(p.xz, vec3(-.3, .95, .05));
  h += crater(p.xz, vec3(.08, 1.05, .07)) + crater(p.xz, vec3(.78, 1.55, .11)) + crater(p.xz, vec3(-.95, 1.5, .09));
  h += .2 * smoothstep(1.2, 2.8, length(p.xz)) * (fbm(vec3(p.xz * .55, 3.), 3) - .45);
  return h + .008 * fbm(vec3(p.xz * 5., 1.), 4);
}
float rocks(vec3 p) {
  float d = min(rock(p, vec4(-.45, 1.1, .05, 1.), SOIL, RISE), rock(p, vec4(.62, .98, .03, 2.), SOIL, RISE));
  d = min(d, min(rock(p, vec4(1.3, .25, .06, 3.), SOIL, RISE), rock(p, vec4(-1.4, -.2, .07, 4.), SOIL, RISE)));
  return min(d, min(rock(p, vec4(-.1, 1.4, .04, 5.), SOIL, RISE), rock(p, vec4(1.05, .6, .022, 6.), SOIL, RISE)));
}
float soil(vec3 p) {
  float d = length(p - vec3(0, SOIL - RISE, 0)) - RISE;
  return d > .3 ? d : d - relief(p);
}
vec2 map(vec3 p) {
  vec3 q = inLander(p);
  float far = length(q - vec3(0, .05, 0)) - 1.2;
  vec2 r = far > .25 ? vec2(far, 1.) : obj(q);
  float s = soil(p);
  return opU(vec2(r.x * S * .85, r.y), vec2(min(s, s < .4 ? rocks(p) : s) * .75, 9.));
}
// Crinkled foil: the normal of q's surface, bent by small ridges.
vec3 foil(vec3 q, vec3 n, float amount) {
  float e = .004;
  vec3 f = q * 16.;
  vec3 g = vec3(ridged(f + vec3(e * 16., 0, 0), 4), ridged(f + vec3(0, e * 16., 0), 4), ridged(f + vec3(0, 0, e * 16.), 4)) - ridged(f, 4);
  return normalize(n - pose() * g / e * amount);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  mat3 cam = rotX(-PITCH);
  vec3 ro = cam * vec3(0, 0, 6.), rd = cam * normalize(vec3(uv, -6.));
  // the hard light of a low Sun, from the left
  LDIR = normalize(vec3(-.78, .25, .42));
  KEYC = vec3(1., .97, .92) * 2.3;
  // the black sky of the Moon; a veil of gas only far from the lander
  vec3 col = vec3(.004, .004, .012) + starDust(uv) + deepSky(uv, 1.) * .6 * smoothstep(.55, 1.15, length(uv - vec2(C.x, .3)));
  // the Earth: its lands and seas under clouds, a thin blue air, its night
  float er = length(uv - HOME.xy);
  col += hex(0x6fb4ff) * exp(-max(er - HOME.z, 0.) / .016) * .7 * sat(dot(normalize(uv - HOME.xy), LDIR.xy) + .7);
  if (er < HOME.z) {
    vec3 n = vec3(uv - HOME.xy, sqrt(HOME.z * HOME.z - er * er)) / HOME.z;
    vec3 q = rotY(radians(-58.)) * rotX(radians(-18.)) * rotZ(radians(22.)) * n;
    vec3 land = srgb(texture(earth, vec2(atan(q.x, q.z) / (2. * PI) + .5, asin(clamp(q.y, -1., 1.)) / PI + .5)).rgb) * 1.5;
    vec3 w = q + .3 * warp(q, 1.7);
    float cl = smoothstep(.55, .8, fbm(w * 4.6 + 4., 7) * .72 + ridged(w * 3.1 + 9., 5) * .34);
    float day = smoothstep(-.12, .35, dot(n, LDIR));
    vec3 home = mix(land, vec3(.95, .97, 1.), cl * .92) * day * 1.35;
    home = mix(home, hex(0x6fb4ff) * day * 1.2, pow(1. - n.z, 2.6) * .7);
    col = mix(col, home + hex(0x0a1430) * .05, smoothstep(HOME.z, HOME.z - 2.5 / iResolution.y, er));
  }
  // hills beyond the plain, lit from the side: nothing softens them here
  for (int i = 0; i < 2; i++) {
    float k = float(i), x = (uv.x + k * 5.3) * (.9 + k * .6);
    float top = FAR + .05 - .035 * k + (.17 - .05 * k) * fbm(vec3(x, 4. + k, 0.), 5);
    // each fold of a hill turns to the Sun or away from it
    float fold = fbm(vec3(x * 2.5 + (uv.y - top) * 6., (uv.y - top) * 14., k), 4);
    float lit = smoothstep(.3, .62, fold + .35 * (fbm(vec3(x - .12, 4. + k, 0.), 2) - fbm(vec3(x + .12, 4. + k, 0.), 2)) / .24 * .2);
    vec3 hill = hex(0xa3a19b) * (.04 + .7 * lit) * (.85 + .3 * fbm(vec3(uv * 40., k + 3.), 3));
    col = mix(col, hill, smoothstep(.003, -.003, uv.y - top));
  }
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = inLander(p), c = q - CABIN;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      // gold foil, amber on the slanted sides, a dark top
      float side = step(.5, abs(q.x) + abs(q.z)) * step(abs(abs(q.x) - abs(q.z)), .2) * step(q.y, .0);
      n = foil(q, n, .012);
      m = Mat(mix(hex(0xf2a93b), hex(0xb9651c), side), .34, .7, vec3(0));
      m.alb = mix(m.alb, hex(0x3a3324), step(.0, q.y) * step(.7, pose()[1].y * n.y + .0));
    }
    else if (hit.y == 2.) {
      // bare metal, each facet a shade of its own, seams across
      vec3 nq = transpose(pose()) * n, f = vec3(c.x, c.y, abs(c.z));
      float tone = hash13(floor(vec3(nq.x, nq.y, abs(nq.z)) * 2.6 + .5) + 7.);
      float band = hash12(vec2(floor(c.y / .125 + .1), 5.));
      m = Mat(mix(hex(0xa9afb7), hex(0xdadde2), .6 * tone + .4 * band), .4, .6, vec3(0));
      m.alb *= 1. - .3 * smoothstep(.008, .003, abs(fract(c.y / .125 + .1) - .5) * .125);
      // thin skin, never quite flat
      n = foil(q * .35, n, .0035);
      // a window in each slanted face, the hatch in the nose, the tunnel's lid
      float t = dot(f.xz, vec2(-WINDOW.z, WINDOW.x));
      float tri = max(max(c.y - .15, -.05 - t), -.03 + .95 * (t + .04) - c.y);
      float face = step(.97, dot(vec3(nq.x, nq.y, abs(nq.z)), WINDOW));
      float pane = smoothstep(.005, .0, tri) * face, frame = smoothstep(.02, .015, tri) * face;
      float hatch = max(f.z - .075, abs(c.y + .13) - .08), nose = step(.97, nq.x);
      float lid = smoothstep(.07, .065, length(c.xz + vec2(.06, 0.))) * step(.28, c.y);
      m.alb = mix(m.alb, hex(0x565b63), max(frame, smoothstep(.012, .008, abs(hatch)) * nose));
      m.alb = mix(m.alb, hex(0x7d838b), smoothstep(.0, -.004, hatch) * nose);
      m.alb = mix(m.alb, hex(0x0b1626), max(pane, lid)); m.metal *= 1. - max(pane, lid); m.rough = mix(m.rough, .05, pane);
    }
    else if (hit.y == 3.) { n = foil(q, n, .009); m = Mat(hex(0xf2a93b), .34, .7, vec3(0)); }
    else if (hit.y == 4.) m = Mat(hex(0xc9ccd2), .35, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x3c4048), .4, 1., vec3(0));
    else if (hit.y == 6.) m = Mat(hex(0xe2e1dc), .45, 0., vec3(0));
    else {
      float stone = step(rocks(p), soil(p));
      // dark ground, as the Moon's is: the gold legs stand out from it
      vec3 dust = hex(0x84827d) * .62 * (.5 + .7 * fbm(vec3(p.xz * 2.4, 0.), 5)) * (.8 + .4 * fbm(vec3(p.xz * 30., 2.), 3));
      // the engine swept the dust away under the lander
      dust *= 1. + .25 * smoothstep(.75, .1, length(q.xz));
      m = Mat(mix(dust, hex(0x5d5c5a) * (.7 + .6 * vnoise(p * 60.)), stone), .95, 0., vec3(0));
      // the edge light of the sky would pale the ground seen so low
      RIMC = mix(vec3(.75, .86, 1.), SKY_IN * 2.4 + .2, .55) * .25;
    }
    col = light(p, n, v, m);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
