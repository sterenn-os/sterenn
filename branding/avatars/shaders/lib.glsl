// Shared helpers of the avatar shaders: noise, shapes, the colored sky, the
// finish. render.js defines SKY_IN, SKY_OUT and SEED for each picture.
#define PI 3.14159265359
#define sat(x) clamp(x, 0., 1.)
vec3 srgb(vec3 c) { return pow(c, vec3(2.2)); }
vec3 hex(int h) { return srgb(vec3(float((h >> 16) & 255), float((h >> 8) & 255), float(h & 255)) / 255.); }
// The key light of every picture: from the upper left, a little in front.
const vec3 SUN = vec3(-.52, .56, .645);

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
// Colored sky behind the subject: SKY_IN around the middle, SKY_OUT towards
// the edge (both from avatars.json), with slow clouds of gas and a few stars.
// uv in -1..1.
vec3 backdrop(vec2 uv) {
  float n = fbm(vec3(uv * 1.3 + SEED, SEED), 5);
  float m = fbm(vec3(uv * 2.6 - SEED, SEED * 1.7), 5);
  float d = length(uv - vec2(-.12, .16));
  float v = smoothstep(1.25, .05, d + (n - .5) * .55);
  vec3 col = mix(SKY_OUT, SKY_IN, v);
  col *= .64 + .56 * m;
  float st = starfield(uv, 6., .16, SEED) + starfield(uv + 3.7, 13., .14, SEED + 5.) * .55;
  col += st * mix(vec3(1.), SKY_IN * 2.5 + .3, .3) * .8;
  return col;
}

vec3 aces(vec3 x) { return clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.); }
vec4 finish(vec3 col, vec2 frag) {
  col = aces(col * 1.02);
  col = pow(col, vec3(1. / 2.2));
  col += (hash12(frag) + hash12(frag + 17.3) - 1.) * (1.2 / 255.);
  return vec4(col, 1.);
}
