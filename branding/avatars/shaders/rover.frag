// A rover on Mars at the end of the day: six metal wheels on their rocker
// arms, a camera mast, an arm folded at the front, its tracks behind it in
// the dust, table lands far away, the small Sun low in its blue halo.
const float S = .96;
const vec3 C = vec3(-.0027, -.02, 0.);
mat3 pose() { return rotY(radians(-38.)); }
const float WHEEL = .155;                 // radius of a wheel
const vec3 AXLE = vec3(.45, -.34, .37);   // middle of the front wheel, near side
// The camera looks down a little, at the crest of a wide dune.
const float PITCH = radians(12.);
const float DUNE = 11.;
const float SOIL = C.y + S * (AXLE.y - WHEEL + .012);
// Height in the picture of the far plain, where the Sun is.
const float FAR = .06;
const vec2 SOL = vec2(-.66, .33);

// One wheel, its axis along z: a drum with chevron ribs, a plate, six
// spokes and a hub inside.
vec2 wheel(vec3 w) {
  float r = length(w.xy), a = atan(w.y, w.x);
  float rib = .5 + .5 * cos(a * 22. + abs(w.z) * 19.);
  float drum = max(abs(r - (WHEEL - .016)) - .011 - .005 * rib * rib, abs(w.z) - .075);
  float a6 = mod(a + PI / 6., PI / 3.) - PI / 6.;
  vec2 s = r * vec2(cos(a6), sin(a6));
  float plate = max(r - (WHEEL - .02), abs(w.z - .012) - .006);
  float spoke = max(max(abs(s.y) - .015, abs(s.x - .085) - .05), abs(w.z - .024) - .014);
  float hub = max(r - .044, abs(w.z - .03) - .034) - .006;
  return opU(vec2(drum * .7, 3.), vec2(min(min(plate, spoke), hub), 4.));
}
vec2 obj(vec3 q) {
  vec3 a = vec3(q.x, q.y, abs(q.z));
  // body, its dark belly, its deck and what is bolted on it
  vec2 res = vec2(sdRoundBox(q, vec3(.40, .085, .21), .025), 1.);
  res = opU(res, vec2(sdRoundBox(q - vec3(0, -.058, 0), vec3(.404, .03, .214), .02), 6.));
  res = opU(res, vec2(sdRoundBox(q - vec3(0, -.09, 0), vec3(.36, .02, .18), .01), 8.));
  res = opU(res, vec2(sdRoundBox(q - vec3(-.01, .095, 0), vec3(.42, .012, .235), .006), 2.));
  res = opU(res, vec2(sdRoundBox(q - vec3(.04, .125, -.07), vec3(.1, .02, .07), .008), 1.));
  res = opU(res, vec2(sdRoundBox(q - vec3(-.1, .118, .12), vec3(.06, .012, .05), .006), 8.));
  res = opU(res, vec2(sdRoundCyl(q - vec3(-.33, .18, .15), .075, .028, .01), 4.));
  // wheels, rocker and bogie arms, a post and an axle for each wheel
  vec3 pivot = vec3(.06, -.01, .25), bogie = vec3(-.22, -.12, .27);
  float arms = min(sdCapsule(a, pivot, vec3(AXLE.x, -.15, .27), .022), sdCapsule(a, pivot, bogie, .022));
  arms = min(arms, sdCapsule(a, bogie, vec3(0, -.17, .27), .02));
  arms = min(arms, sdCapsule(a, bogie, vec3(-AXLE.x, -.17, .27), .02));
  arms = min(arms, sdRoundCyl((a - pivot).xzy, .03, .04, .01));
  for (int i = -1; i <= 1; i++) {
    float x = float(i) * AXLE.x;
    res = opU(res, wheel(a - vec3(x, AXLE.y, AXLE.z)));
    arms = min(arms, sdCapsule(a, vec3(x, -.15, .27), vec3(x, AXLE.y, .27), .026));
    arms = min(arms, sdCapsule(a, vec3(x, AXLE.y, .27), vec3(x, AXLE.y, AXLE.z), .028));
  }
  res = opU(res, vec2(arms, 5.));
  // mast: a post, a head with one large lens and two small ones
  vec3 foot = vec3(.29, .10, .12);
  res = opU(res, vec2(sdRoundCyl(q - foot - vec3(0, .02, 0), .028, .046, .01), 5.));
  res = opU(res, vec2(sdCapsule(q, foot, foot + vec3(0, .46, 0), .022), 1.));
  res = opU(res, vec2(sdRoundCyl(q - foot - vec3(0, .46, 0), .02, .034, .008), 5.));
  vec3 h = q - foot - vec3(.03, .535, 0);
  res = opU(res, vec2(sdRoundBox(h, vec3(.075, .058, .105), .018), 1.));
  vec3 l = h - vec3(.075, .004, .048);
  res = opU(res, vec2(sdRoundCyl(l.yxz, .014, .042, .005), 8.));
  res = opU(res, vec2(sdRoundCyl((l - vec3(.006, 0, 0)).yxz, .012, .031, .005), 7.));
  vec3 e = vec3(h.x - .075, h.y - .012, abs(h.z + .05) - .024);
  res = opU(res, vec2(sdRoundCyl(e.yxz, .012, .019, .004), 8.));
  res = opU(res, vec2(sdRoundCyl((e - vec3(.005, 0, 0)).yxz, .01, .013, .004), 7.));
  // power source at the back: a finned cylinder, tilted up
  vec3 d = q - vec3(-.53, .14, 0);
  vec3 g = vec3(dot(d.xy, vec2(-.848, .53)), dot(d.xy, vec2(.53, .848)), d.z);
  float rg = length(g.yz), a8 = mod(atan(g.z, g.y) + PI / 8., PI / 4.) - PI / 8.;
  float fins = max(max(abs(rg * sin(a8)) - .005, rg - .105), abs(g.x) - .12);
  res = opU(res, vec2(min(sdRoundCyl(g.yxz, .15, .055, .02), fins), 1.));
  res = opU(res, vec2(sdCapsule(q, vec3(-.38, .04, 0), vec3(-.45, .1, 0), .03), 5.));
  // antenna: a gold hexagon on a post, turned to the sky
  vec3 post = vec3(-.2, .10, -.11);
  res = opU(res, vec2(sdCapsule(q, post, post + vec3(0, .17, 0), .014), 5.));
  vec3 k = rotZ(radians(24.)) * rotX(radians(-16.)) * (q - post - vec3(0, .2, 0));
  vec2 kk = abs(k.xz);
  res = opU(res, vec2(max(max(kk.x * .866 + kk.y * .5, kk.y) - .115, abs(k.y) - .011), 6.));
  // arm folded at the front: shoulder, elbow, a turret of tools
  vec3 sh = vec3(.42, -.01, -.07), el = vec3(.61, .16, -.11), wr = vec3(.60, -.07, .07);
  res = opU(res, vec2(sdRoundCyl(q - sh, .05, .04, .012), 5.));
  res = opU(res, vec2(sdCapsule(q, sh, el, .024), 1.));
  res = opU(res, vec2(sdSphere(q - el, .04), 5.));
  res = opU(res, vec2(sdCapsule(q, el, wr, .022), 1.));
  res = opU(res, vec2(sdRoundCyl(q - wr - vec3(0, -.04, 0), .034, .062, .012), 5.));
  res = opU(res, vec2(sdRoundBox(q - wr - vec3(.055, -.05, .0), vec3(.03, .034, .03), .008), 4.));
  res = opU(res, vec2(sdRoundBox(q - wr - vec3(-.02, -.055, .055), vec3(.028, .03, .026), .008), 6.));
  return res;
}
vec3 inRover(vec3 p) { return transpose(pose()) * (p - C) / S; }
// The ruts the wheels left: 1 inside, 0 outside.
float ruts(vec3 q) {
  return smoothstep(.095, .065, abs(abs(q.z) - AXLE.z)) * smoothstep(AXLE.x + .04, AXLE.x - .12, q.x);
}
float rocks(vec3 p) {
  float d = rock(p, vec4(.86, .52, .085, 1.), SOIL, DUNE);
  d = min(d, rock(p, vec4(-.86, .6, .05, 2.), SOIL, DUNE));
  d = min(d, rock(p, vec4(.2, .9, .04, 3.), SOIL, DUNE));
  d = min(d, rock(p, vec4(-.3, .74, .026, 4.), SOIL, DUNE));
  d = min(d, rock(p, vec4(1.15, -.5, .07, 5.), SOIL, DUNE));
  d = min(d, rock(p, vec4(-1.2, -.7, .09, 6.), SOIL, DUNE));
  d = min(d, rock(p, vec4(.6, 1.2, .06, 7.), SOIL, DUNE));
  d = min(d, rock(p, vec4(-.55, 1.05, .034, 8.), SOIL, DUNE));
  d = min(d, rock(p, vec4(1.3, .3, .03, 9.), SOIL, DUNE));
  return min(d, rock(p, vec4(-1.45, .15, .045, 10.), SOIL, DUNE));
}
float soil(vec3 p) {
  float d = length(p - vec3(0, SOIL - DUNE, 0)) - DUNE;
  if (d > .25) return d;
  vec3 q = inRover(p);
  d -= .22 * smoothstep(1., 2.6, length(p.xz)) * (fbm(vec3(p.xz * .55, 3.), 3) - .45);
  d -= .007 * fbm(vec3(p.xz * 5., 1.), 4);
  float tread = smoothstep(.2, .35, abs(fract(q.x / .0443 + abs(abs(q.z) - AXLE.z) * 3.) - .5));
  return d + .012 * ruts(q) * (.6 + .4 * tread);
}
vec2 map(vec3 p) {
  vec3 q = inRover(p);
  float far = length(q - vec3(0, .1, 0)) - 1.;
  vec2 r = far > .25 ? vec2(far, 1.) : obj(q);
  float s = soil(p);
  return opU(vec2(r.x * S * .85, r.y), vec2(min(s, s < .4 ? rocks(p) : s) * .75, 9.));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  mat3 cam = rotX(-PITCH);
  vec3 ro = cam * vec3(0, 0, 6.), rd = cam * normalize(vec3(uv, -6.));
  // the light of a low Sun, from the left
  LDIR = normalize(vec3(-.74, .30, .34));
  KEYC = vec3(1., .9, .76) * 2.4;
  // white light and a blue edge on the rover: it stands out from the dust
  RIMC = hex(0xb4d2ff) * 1.7;
  // dust in the air: the sky pales towards the horizon
  vec3 mid = vec3(0, SOIL - DUNE, 0) - ro;
  float above = length(mid - rd * dot(mid, rd)) - DUNE;
  vec3 haze = mix(SKY_IN, hex(0xf0a35c), .55) * .8;
  float up = uv.y - FAR;
  // the dust pales around the Sun only: elsewhere the sky keeps its full
  // orange, deeper than the rover
  float glow = exp(-length(uv - SOL) / .42);
  vec3 col = mix(haze * (.72 + .45 * glow), SKY_IN * .78, smoothstep(.0, .4, up));
  col = mix(col, SKY_OUT * .5, smoothstep(.3, 1.05, up));
  // thin streaks of dust high up, the first stars
  col += hex(0xffdcb0) * .16 * smoothstep(.5, .78, fbm(vec3(uv.x * 1.4 + 3., uv.y * 7., 3.), 5)) * smoothstep(.05, .4, up);
  col += starfield(uv, 9., .12, SEED) * smoothstep(.35, .8, up) * .5;
  // the Sun: small and white, in the blue glow it has in the dust of Mars
  float sd = length(uv - SOL);
  col = mix(col, hex(0x9fc8f7), exp(-sd / .2) * .8);
  col += vec3(1., .97, .93) * (exp(-sd * sd / .0012) * 5. + exp(-sd / .06) * .9 + glint(uv - SOL, .11) * .35);
  // table lands far away, paler the farther they are
  for (int i = 0; i < 3; i++) {
    float k = float(i), top = FAR + .09 - .04 * k + (.15 - .02 * k) * ridge(uv.x + k * 3.1, 1.1 + k * .8, 2. + k, .85);
    float face = fbm(vec3(uv.x * 30., uv.y * 9., k), 4);
    vec3 rockc = mix(hex(0x7a3a20), hex(0xb0603a), face) * (.55 + .5 * smoothstep(.0, -.08, uv.y - top));
    rockc = mix(rockc * .7, haze * (.6 + .4 * glow), .62 - .2 * k);
    col = mix(col, rockc, smoothstep(.004, -.004, uv.y - top));
  }
  col = mix(col, haze * (.7 + .4 * glow), (.25 + .3 * glow) * exp(-max(above, 0.) / .16));
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 9.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    vec3 q = inRover(p);
    vec3 dust = hex(0xb86a3c);
    Mat m = Mat(hex(0xe2dfd6), .45, 0., vec3(0));
    if (hit.y == 1.) {
      // seams of the body's panels
      float seam = smoothstep(.006, .002, abs(abs(q.x) - .2)) * step(abs(q.y), .08);
      m.alb *= 1. - .3 * seam;
      // a dark radiator on each side
      float panel = step(abs(q.x + .0), .15) * step(abs(q.y - .03), .035) * step(.2, abs(q.z)) * step(abs(q.y), .08);
      m.alb = mix(m.alb, hex(0x2a2e36) * (.8 + .4 * step(.5, fract(q.x * 40.))), panel);
    }
    else if (hit.y == 2.) {
      vec2 cell = abs(fract(q.xz / vec2(.14, .118) + .5) - .5);
      m = Mat(hex(0x565b63) * (1. - .35 * smoothstep(.47, .49, max(cell.x, cell.y))), .5, .4, vec3(0));
    }
    else if (hit.y == 3.) m = Mat(hex(0x8d9198), .5, .6, vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xb9bec6), .32, 1., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x4a4e56), .45, .5, vec3(0));
    else if (hit.y == 6.) {
      float e = .004;
      vec3 f = q * 22.;
      vec3 g = vec3(ridged(f + vec3(e * 22., 0, 0), 3), ridged(f + vec3(0, e * 22., 0), 3), ridged(f + vec3(0, 0, e * 22.), 3)) - ridged(f, 3);
      n = normalize(n - pose() * g / e * .006 * step(q.y, .0));
      m = Mat(hex(0xd9a441), .3, 1., vec3(0));
    }
    else if (hit.y == 7.) m = Mat(hex(0x0a1626), .05, 0., vec3(0));
    else if (hit.y == 8.) m = Mat(hex(0x17191d), .5, 0., vec3(0));
    if (hit.y < 9.) {
      // dust thrown up by the wheels, thicker low down
      float dusty = (.03 + .34 * smoothstep(-.12, -.5, q.y)) * (.5 + fbm(q * 9., 3));
      if (hit.y != 7.) { m.alb = mix(m.alb, dust, sat(dusty)); m.rough = mix(m.rough, .8, sat(dusty)); m.metal *= 1. - sat(dusty); }
    }
    else {
      float stone = step(rocks(p), soil(p));
      vec3 sand = mix(hex(0xb5633a), hex(0x8a4526), fbm(vec3(p.xz * 2.2, 0.), 5));
      sand *= .85 + .3 * fbm(vec3(p.xz * 26., 2.), 3);
      sand = mix(sand, hex(0x74381f), .55 * ruts(q));
      vec3 rk = mix(hex(0x4a3a36), dust, smoothstep(.55, .95, n.y) * .45) * (.75 + .5 * vnoise(p * 60.));
      m = Mat(mix(sand, rk, stone), .95, 0., vec3(0));
    }
    // the ground in warmer, weaker sunlight than the rover, and only a little
    // of the edge light: the rover stands out from it
    if (hit.y == 9.) { RIMC = hex(0xffd2a0) * .45; KEYC = vec3(1., .74, .5) * 1.45; }
    col = light(p, n, v, m);
    // the far ground fades into the dust of the air
    if (hit.y == 9.) col = mix(col * .7, haze * (.55 + .4 * glow), .5 * smoothstep(.5, 3.2, -p.z));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
