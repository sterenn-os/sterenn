// Shared helpers of the avatar shaders: noise, shapes, far landscapes, the
// skies, the finish. render.js defines SKY_IN, SKY_OUT and SEED for each picture.
#define PI 3.14159265359
#define sat(x) clamp(x, 0., 1.)
vec3 srgb(vec3 c) { return pow(c, vec3(2.2)); }
vec3 hex(int h) { return srgb(vec3(float((h >> 16) & 255), float((h >> 8) & 255), float(h & 255)) / 255.); }
// The key light, unless a picture sets its own: from the upper left, a
// little in front.
const vec3 SUN = vec3(-.52, .56, .645);

// hash12, hash13, hash33 ("Hash without Sine"), the distance functions and
// smin are published under the MIT licence, aces is a published curve fit:
// branding/shader-notices.txt
float hash12(vec2 p) { vec3 p3 = fract(vec3(p.xyx) * .1031); p3 += dot(p3, p3.yzx + 33.33); return fract((p3.x + p3.y) * p3.z); }
float hash13(vec3 p3) { p3 = fract(p3 * .1031); p3 += dot(p3, p3.zyx + 31.32); return fract((p3.x + p3.y) * p3.z); }
vec3 hash33(vec3 p3) { p3 = fract(p3 * vec3(.1031, .1030, .0973)); p3 += dot(p3, p3.yxz + 33.33); return fract((p3.xxy + p3.yxx) * p3.zyx); }
float vnoise(vec3 p) {
  vec3 i = floor(p), f = fract(p); f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(mix(hash13(i), hash13(i + vec3(1, 0, 0)), f.x), mix(hash13(i + vec3(0, 1, 0)), hash13(i + vec3(1, 1, 0)), f.x), f.y),
             mix(mix(hash13(i + vec3(0, 0, 1)), hash13(i + vec3(1, 0, 1)), f.x), mix(hash13(i + vec3(0, 1, 1)), hash13(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}
const mat3 OCT = mat3(0., 1.6, 1.2, -1.6, .72, -.96, -1.2, -.96, 1.28);
float fbm(vec3 p, int oct) { float a = .5, s = 0.; for (int i = 0; i < 9; i++) { if (i >= oct) break; s += a * vnoise(p); p = OCT * p + vec3(1.7, 9.2, 3.1); a *= .5; } return s; }
float ridged(vec3 p, int oct) {
  float a = .5, s = 0.;
  for (int i = 0; i < 9; i++) { if (i >= oct) break; float n = 1. - abs(2. * vnoise(p) - 1.); s += a * n * n; p = OCT * p + vec3(3.1, 1.7, 5.3); a *= .5; }
  return s;
}
vec3 warp(vec3 p, float f) { return vec3(fbm(p * f + 1.3, 4), fbm(p * f + 7.9, 4), fbm(p * f + 13.7, 4)) - .5; }
mat2 rot(float a) { float c = cos(a), s = sin(a); return mat2(c, s, -s, c); }
mat3 rotX(float a) { float c = cos(a), s = sin(a); return mat3(1, 0, 0, 0, c, s, 0, -s, c); }
mat3 rotY(float a) { float c = cos(a), s = sin(a); return mat3(c, 0, -s, 0, 1, 0, s, 0, c); }
mat3 rotZ(float a) { float c = cos(a), s = sin(a); return mat3(c, s, 0, -s, c, 0, 0, 0, 1); }

// Signed distances
float sdSphere(vec3 p, float r) { return length(p) - r; }
float sdBox(vec3 p, vec3 b) { vec3 q = abs(p) - b; return length(max(q, 0.)) + min(max(q.x, max(q.y, q.z)), 0.); }
float sdRoundBox(vec3 p, vec3 b, float r) { return sdBox(p, b - r) - r; }
float sdCapsule(vec3 p, vec3 a, vec3 b, float r) { vec3 pa = p - a, ba = b - a; return length(pa - ba * sat(dot(pa, ba) / dot(ba, ba))) - r; }
float sdCylinder(vec3 p, float h, float r) { vec2 d = abs(vec2(length(p.xz), p.y)) - vec2(r, h); return min(max(d.x, d.y), 0.) + length(max(d, 0.)); }
float sdRoundCyl(vec3 p, float h, float r, float e) { return sdCylinder(p, h - e, r - e) - e; }
float sdTorus(vec3 p, float R, float r) { return length(vec2(length(p.xz) - R, p.y)) - r; }
float sdEllipsoid(vec3 p, vec3 r) { float k0 = length(p / r), k1 = length(p / (r * r)); return k0 * (k0 - 1.) / k1; }
float sdCone(vec3 p, float h, float r1, float r2) {
  vec2 q = vec2(length(p.xz), p.y), k1 = vec2(r2, h), k2 = vec2(r2 - r1, 2. * h);
  vec2 ca = vec2(q.x - min(q.x, (q.y < 0.) ? r1 : r2), abs(q.y) - h);
  vec2 cb = q - k1 + k2 * sat(dot(k1 - q, k2) / dot(k2, k2));
  float s = (cb.x < 0. && ca.y < 0.) ? -1. : 1.;
  return s * sqrt(min(dot(ca, ca), dot(cb, cb)));
}
float smin(float a, float b, float k) { float h = max(k - abs(a - b), 0.) / k; return min(a, b) - h * h * k * .25; }
float smax(float a, float b, float k) { return -smin(-a, -b, k); }
vec2 opU(vec2 a, vec2 b) { return a.x < b.x ? a : b; }

// A rock lying on ground that curves away from its top (at height top, with
// that radius): r is where (x, z), how large, then a number of its own.
float rock(vec3 p, vec4 r, float top, float radius) {
  float y = top - dot(r.xy, r.xy) / (2. * radius) + r.z * .28;
  vec3 q = rotX(r.w * 1.3) * rotY(r.w) * (p - vec3(r.x, y, r.y));
  return sdRoundBox(q, r.z * vec3(1., .62, .8), r.z * .3) - r.z * .3 * (vnoise(q / r.z * 2.2 + r.w) - .5);
}

// Far hills in a row along the horizon: how high they stand at x. mesa is
// how flat their tops are, from rounded hills (0) to table lands (1).
float ridge(float x, float freq, float seed, float mesa) {
  float soft = fbm(vec3(x * freq, seed, 0.), 5);
  float table = smoothstep(.42, .58, vnoise(vec3(x * freq * .8, seed, 3.))) * .8 + .2 * soft;
  return mix(soft, table, mesa);
}
// A range of sharp peaks along the horizon: how high it stands at x.
float peaks(float x, float seed) {
  float best = 0.;
  for (int j = 0; j < 3; j++) {
    float f = 1. + .9 * float(j), u = x * f + seed + 3.7 * float(j);
    for (int k = -1; k <= 1; k++) {
      float c = floor(u) + float(k);
      vec3 h = hash33(vec3(c, seed, float(j)));
      best = max(best, ((.45 + .55 * h.x) - abs(u - c - .2 - .6 * h.y) * (1.1 + .7 * h.z)) / f);
    }
  }
  return best + .05 * (fbm(vec3(x * 7., seed, 1.), 4) - .5);
}
// Firs along a far ridge: how much higher their tips stand at x, n trees
// to the picture's half height, each with its own height and width, their
// branches in tiers.
float firs(float x, float n) {
  float best = 0.;
  for (int j = 0; j < 2; j++) {
    float u = x * n + float(j) * .5, i = floor(u);
    float tall = 1.1 + 1.5 * hash12(vec2(i, 9. + float(j))), wide = .3 + .2 * hash12(vec2(i, 4. + float(j)));
    float t = 1. - abs(fract(u) - .5 + .2 * (hash12(vec2(i, 2. + float(j))) - .5)) / wide;
    best = max(best, tall * (t + .11 * (fract(t * 5.) - .5)) * step(0., t));
  }
  return best / n;
}
// Curtains of an aurora above y = foot: green rays turning violet as they rise.
vec3 aurora(vec2 uv, float foot) {
  vec3 col = vec3(0);
  for (int i = 0; i < 3; i++) {
    float k = float(i);
    float edge = foot + .2 * k + .13 * sin(uv.x * (2.3 + k) + k * 2.1 + SEED) + .12 * (fbm(vec3(uv.x * 2.5, k, SEED), 4) - .5);
    float h = uv.y - edge;
    float rays = .35 + .9 * fbm(vec3(uv.x * 24. + k * 9. + 2. * fbm(vec3(uv.x * 3., h, k), 2), h * 1.1, k), 3);
    float band = smoothstep(-.015, .03, h) * exp(-max(h, 0.) / (.22 + .1 * k));
    col += mix(hex(0x6dff5a), hex(0xb44cff), smoothstep(.1, .5, h)) * band * rays * (.85 - .22 * k);
  }
  return col;
}
// Small stars of the backdrop: p in picture heights, returns light.
float starfield(vec2 p, float scale, float density, float seed) {
  vec2 g = floor(p * scale), f = fract(p * scale);
  float h = hash12(g + seed);
  if (h > density) return 0.;
  vec2 c = vec2(hash12(g + seed + 7.1), hash12(g + seed + 3.3)) * .7 + .15;
  float m = pow(hash12(g + seed + 1.9), 4.);
  float r = length(f - c) / scale;
  float s = .0028 + .0034 * m;
  return (.35 + 1.4 * m) * exp(-r * r / (s * s));
}
// The Milky Way across the sky, through `at`, turned by `angle`: its glow,
// its dark lanes, its dust of stars.
vec3 milkyWay(vec2 uv, vec2 at, float angle) {
  vec2 p = rot(angle) * (uv - at);
  float across = p.y / (.2 + .05 * sin(p.x * 3.));
  float band = exp(-across * across);
  float dust = fbm(vec3(p * vec2(3., 9.) + 5., 1.), 6);
  float lanes = smoothstep(.42, .68, fbm(vec3(p * vec2(4., 12.) + 11., 2.), 6)) * exp(-pow(p.y / .1, 2.));
  vec3 col = (hex(0xffe9cf) * .5 + hex(0x9fb8ff) * .3) * band * (.2 + 1.2 * dust) * (1. - .85 * lanes);
  col += hex(0xffd9a8) * exp(-dot(p, p * vec2(1., 6.)) / .08) * .3 * (1. - .7 * lanes);
  return col + (starfield(uv, 40., .5, 3.) * .5 + starfield(uv + .7, 70., .6, 5.) * .35) * band;
}
// A world seen from close above it, lit by the key light: `globe` is the
// middle and the radius of its disc in the picture, `ground` its surface at
// a point of the sphere (which `turn` chooses), `air` the color of its sky.
// Clouds drift over it when cloudy is set.
vec3 worldBelow(vec3 col, vec2 uv, vec3 globe, sampler2D ground, mat3 turn, vec3 air, float cloudy) {
  vec2 e = uv - globe.xy;
  float er = length(e);
  vec3 L = normalize(SUN);
  col += air * exp(-max(er - globe.z, 0.) / .022) * sat(dot(e / er, L.xy) * .8 + .75) * .95;
  if (er >= globe.z) return col;
  vec3 n = vec3(e, sqrt(globe.z * globe.z - er * er)) / globe.z, q = turn * n;
  vec3 land = srgb(texture(ground, vec2(atan(q.x, q.z) / (2. * PI) + .5, asin(clamp(q.y, -1., 1.)) / PI + .5)).rgb);
  vec3 w = q * 5. + .5 * warp(q * 5., 1.3);
  float cl = cloudy * smoothstep(.5, .8, fbm(w * 3.1 + 4., 8) * .7 + ridged(w * 1.7 + 9., 6) * .4 - .12 * fbm(w * 14., 4));
  float day = smoothstep(-.2, .45, dot(n, L));
  vec3 lit = mix(land * 1.5, vec3(.95, .97, 1.), cl * .92) * (day * 1.3 + .01);
  lit = mix(lit, air * (day * 1.25 + .02), pow(1. - n.z, 3.) * mix(.45, .8, cloudy));
  return mix(col, lit, smoothstep(globe.z, globe.z - 2.5 / iResolution.y, er));
}
// A dust of fine stars, for a sky without a nebula.
vec3 starDust(vec2 uv) {
  return (starfield(uv, 7., .16, SEED) + starfield(uv + 3.7, 14., .2, SEED + 5.) * .6 + starfield(uv - 1.9, 29., .28, SEED + 9.) * .22) * vec3(.95, .96, 1.);
}
// Fewer and fainter stars, as a camera set for a bright subject sees them.
vec3 fewStars(vec2 uv) {
  return (starfield(uv, 7., .09, SEED) * .8 + starfield(uv + 3.7, 14., .13, SEED + 5.) * .5 + starfield(uv - 1.9, 29., .22, SEED + 9.) * .2) * vec3(.95, .96, 1.);
}
// The black of space.
vec3 space(vec2 uv) { return vec3(.004, .004, .012) + fewStars(uv); }
// A clear night seen from the ground: black overhead, a little blue left
// above the horizon at y = foot.
vec3 nightSky(vec2 uv, float foot) {
  float up = uv.y - foot;
  return mix(hex(0x1a2c52), hex(0x04070f), smoothstep(-.1, 1.25, up)) + starDust(uv) * smoothstep(0., .4, up);
}
// Where the subject stands in the picture (its middle, its radius): a sky
// that knows it keeps calm there, so that on a small picture the subject is
// what the eye finds first. Without it the sky is the same everywhere.
vec3 HOLD = vec3(0., 0., -1.);
float held(vec2 uv) { vec2 d = uv - HOLD.xy; return HOLD.z > 0. ? exp(-dot(d, d) / (HOLD.z * HOLD.z)) : 0.; }
// A sea of clouds under the line y = horizon, seen from above: tops in the
// light, blue shade, gaps down to what lies `below`, `haze` far away. The
// clouds part by `part` where the subject is held.
vec3 cloudSea(vec3 col, vec2 uv, float horizon, vec3 below, vec3 haze, float part) {
  float h = horizon - uv.y;
  if (h <= 0.) return col;
  vec2 g = vec2(uv.x, 1.) / (h + .07);
  vec3 w = vec3(g.x * .5, g.y * .8, SEED);
  w += .45 * warp(w, .7);
  float cover = fbm(w, 7), toward = fbm(w + vec3(-.14, .1, 0.), 5);
  float shade = sat(.55 + (cover - toward) * 5.);
  cover -= part * held(uv);
  vec3 cloud = mix(hex(0x6f8fc4), vec3(1., .98, .94), shade) * 1.12;
  vec3 res = mix(below * (.75 + .6 * fbm(vec3(g * 3., 2.), 4)), cloud, smoothstep(.43, .6, cover));
  return mix(res, haze, exp(-h / .06));
}
// A color turned around the gray axis: a neighbor hue.
vec3 hue(vec3 c, float a) { const vec3 k = vec3(.57735); return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1. - cos(a)); }
// A bright star and its rays, p from its middle.
float glint(vec2 p, float size) {
  float r = length(p);
  float rays = exp(-abs(p.x) / (size * .05)) * exp(-abs(p.y) / (size * 1.5)) + exp(-abs(p.y) / (size * .05)) * exp(-abs(p.x) / (size * 1.5));
  return exp(-r * r / (size * size * .012)) * 2.5 + exp(-r / (size * .3)) * .4 + rays * .8;
}
// Colored sky behind the subject, a nebula: SKY_IN around the middle,
// SKY_OUT towards the edge (both from avatars.json), gas in bright folds and
// a second hue, lanes of dust, stars of every size. uv in -1..1; amount is
// how much of the nebula shows.
vec3 deepSky(vec2 uv, float amount) {
  float near = held(uv);
  amount *= 1. - .8 * near;
  float n = fbm(vec3(uv * 1.3 + SEED, SEED), 5);
  float d = length(uv - vec2(-.12, .16));
  float v = smoothstep(1.3, .0, d + (n - .5) * .6);
  vec3 col = mix(SKY_OUT * .5, SKY_IN * 1.05, v * v);
  vec3 w = vec3(uv * 1.5 + SEED * .37, SEED * .11);
  w += .6 * warp(w, 1.2);
  float gas = fbm(w * 1.3, 6), fold = ridged(w * 1.15 + 4., 6);
  vec3 pale = mix(SKY_IN, vec3(1.), .4), other = max(hue(SKY_IN, fract(SEED * .37) > .5 ? .55 : -.55), 0.);
  col = mix(col, other * 1.15, smoothstep(.42, .74, fbm(w * 1.7 + 9., 5)) * .5 * amount);
  col += pale * (pow(fold, 2.5) * smoothstep(.3, .7, gas) * 1.1 + pow(smoothstep(.45, .85, gas), 2.) * .35) * (.35 + .65 * v) * amount;
  col *= 1. - .6 * smoothstep(.47, .72, fbm(w * 2.1 + 17., 6)) * smoothstep(.75, .35, gas) * amount;
  // stars: dust of faint ones, thicker where the gas is, a few bright ones
  float st = starfield(uv, 6., .16, SEED) + starfield(uv + 3.7, 13., .2, SEED + 5.) * .6 + starfield(uv - 1.9, 29., .3, SEED + 9.) * .3 * (.4 + gas);
  col += st * mix(vec3(1.), pale * 1.6, .35) * .9 * (1. - .6 * near);
  for (int i = 0; i < 5; i++) {
    vec3 h = hash33(vec3(float(i) * 7.3 + 1., SEED, 3.1));
    vec2 at = (h.xy * 2. - 1.) * .92;
    col += mix(vec3(1., .93, .82), vec3(.8, .9, 1.), h.z) * glint(uv - at, .035 + .045 * h.z * h.z) * .6 * (1. - held(at));
  }
  return col;
}

vec3 aces(vec3 x) { return clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.); }
vec4 finish(vec3 col, vec2 frag) {
  col = aces(col * 1.02);
  col = pow(col, vec3(1. / 2.2));
  col += (hash12(frag) + hash12(frag + 17.3) - 1.) * (1.2 / 255.);
  return vec4(col, 1.);
}
