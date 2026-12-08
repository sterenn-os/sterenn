// Shared helpers for the Sterenn OS wallpaper shaders.
// Palette (sRGB hex -> linear-ish floats are converted with srgb()). A
// wallpaper's own colours (NAME.palette.glsl, read before this file by
// render.js) take the place of these.
vec3 srgb(vec3 c) { return pow(c, vec3(2.2)); }
vec3 hex(int h) { return srgb(vec3(float((h >> 16) & 255), float((h >> 8) & 255), float(h & 255)) / 255.); }
#ifndef INK
#define INK hex(0x0a1030)
#endif
#ifndef ABYSS
#define ABYSS hex(0x13205c)
#endif
#ifndef DEEP
#define DEEP hex(0x1d47c4)
#endif
#ifndef BRAND
#define BRAND hex(0x4f8dff)
#endif
#ifndef SKY
#define SKY hex(0x8fb6ff)
#endif
#ifndef ICE
#define ICE hex(0xcfe0ff)
#endif
#ifndef HAZE
#define HAZE hex(0xeef3ff)
#endif
#ifndef VIOLET
#define VIOLET hex(0x7b6cff)
#endif
#ifndef ORCHID
#define ORCHID hex(0xb9a4ff)
#endif
#ifndef CYAN
#define CYAN hex(0x5fe3ff)
#endif
#ifndef WARM
#define WARM hex(0xffc6a3)
#endif

// hash12, hash13 ("Hash without Sine") are published under the MIT
// licence, aces is a published curve fit: branding/shader-notices.txt
float hash12(vec2 p) { vec3 p3 = fract(vec3(p.xyx) * .1031); p3 += dot(p3, p3.yzx + 33.33); return fract((p3.x + p3.y) * p3.z); }
float hash13(vec3 p3) { p3 = fract(p3 * .1031); p3 += dot(p3, p3.zyx + 31.32); return fract((p3.x + p3.y) * p3.z); }
float vnoise(vec3 p) {
  vec3 i = floor(p), f = fract(p); f = f * f * (3. - 2. * f);
  return mix(mix(mix(hash13(i), hash13(i + vec3(1, 0, 0)), f.x), mix(hash13(i + vec3(0, 1, 0)), hash13(i + vec3(1, 1, 0)), f.x), f.y),
             mix(mix(hash13(i + vec3(0, 0, 1)), hash13(i + vec3(1, 0, 1)), f.x), mix(hash13(i + vec3(0, 1, 1)), hash13(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}
float fbm(vec3 p, int oct) { float a = .5, s = 0.; for (int i = 0; i < 8; i++) { if (i >= oct) break; s += a * vnoise(p); p = p * 2.03 + vec3(1.7, 9.2, 3.1); a *= .5; } return s; }
float fbm2(vec2 p, int oct) { return fbm(vec3(p, 0.37), oct); }

// A sky of small stars as the eye sees it: a few bright ones and many faint
// ones, each a dot whose size and light follow its magnitude, some a little
// warm. One layer of cells per range of magnitudes; faint scales the number
// of the faintest stars.
vec3 nightSky(vec2 frag, float faint) {
  float u = iResolution.y / 1440.;
  vec3 sum = vec3(0.);
  for (int i = 0; i < 3; i++) {
    float cell = (i == 0 ? 170. : i == 1 ? 64. : 24.) * u;
    vec2 g = floor(frag / cell) + float(i) * 41.;
    if (hash12(g) > (i == 0 ? .14 : .11 * (i == 1 ? 1. : faint))) continue;
    float lo = i == 0 ? 3. : i == 1 ? 5. : 6.5, hi = i == 0 ? 5. : i == 1 ? 6.5 : 8.2;
    float mag = lo + log(1. + hash12(g + 1.9) * (pow(10., .5 * (hi - lo)) - 1.)) / log(10.) * 2.;
    float r = (.6 + 3. * pow((8.5 - mag) / 7., 1.6)) * u;
    vec2 c = (g - float(i) * 41. + .15 + .7 * vec2(hash12(g + 7.1), hash12(g + 3.3))) * cell;
    float d = length(frag - c);
    float dot_ = smoothstep(r + .75, r - .75, d) * min(1., r * r * 1.3) + .16 * exp(-d / (r * 1.5)) * smoothstep(5.5, 3., mag);
    vec3 tint = mix(vec3(.82, .9, 1.), vec3(1., .93, .84), smoothstep(.55, 1., hash12(g + 5.7)));
    sum += mix(vec3(.93, .96, 1.), tint, .4) * dot_ * mix(.25, .85, smoothstep(8.5, 4., mag));
  }
  return sum;
}

// Film-like finish: ACES tone map, grade (violet shadows, warm highlights),
// sRGB encode, blue-noise-ish dither and grain.
vec3 aces(vec3 x) { return clamp((x * (2.51 * x + .03)) / (x * (2.43 * x + .59) + .14), 0., 1.); }
vec4 finish(vec3 col, vec2 frag) {
  col = aces(col * 1.05);
  float l = dot(col, vec3(.2126, .7152, .0722));
  col = mix(col, col * vec3(.92, .9, 1.08), smoothstep(.35, 0., l) * .5);
  col = mix(col, col * vec3(1.04, 1.01, .97), smoothstep(.6, 1., l) * .4);
  col = pow(col, vec3(1. / 2.2));
  float n = hash12(frag) + hash12(frag + 17.3) - 1.;
  col += n * (1.6 / 255.) + (hash12(frag * 1.37 + 5.) - .5) * (3.2 / 255.);
  return vec4(col, 1.);
}

// Ridged fbm: thin bright filaments, for gas and energy wisps.
float ridged(vec3 p, int oct) {
  float a = .5, s = 0.;
  for (int i = 0; i < 8; i++) { if (i >= oct) break; float n = 1. - abs(2. * vnoise(p) - 1.); s += a * n * n; p = p * 2.07 + vec3(3.1, 1.7, 5.3); a *= .5; }
  return s;
}
// The night-blue field of the release wallpapers, lighter around glow (both
// in frame heights, y up, 0 at the centre). The arcs wallpaper gives it its
// own colours (echoes.palette.glsl).
#ifndef FIELD_LOW
#define FIELD_LOW hex(0x14234a)
#define FIELD_HIGH hex(0x1a2f63)
#define FIELD_GLOW hex(0x22407e)
#endif
vec3 nightField(vec2 p, vec2 glow) {
  vec3 col = mix(FIELD_LOW, FIELD_HIGH, smoothstep(-.6, .6, p.y + p.x * .3));
  return mix(col, FIELD_GLOW, exp(-dot(p - glow, p - glow) / .5) * .6);
}
mat2 rot(float a) { return mat2(cos(a), sin(a), -sin(a), cos(a)); }
// The sky of the painted wallpapers, in their palette's colours: never
// black, lighter at the top, slow clouds of colour. SKY_GAIN dims it.
#ifndef SKY_GAIN
#define SKY_GAIN 1.
#endif
vec3 skyBase(vec2 p) {
  float n = fbm2(p * .9 + 3., 4);
  vec3 c = mix(mix(DEEP, ABYSS, .45), mix(ABYSS, BRAND, .28), smoothstep(-.6, .6, p.y + (n - .5) * .5));
  return c * (.30 + .25 * n) * SKY_GAIN;
}
float sdSeg(vec2 p, vec2 a, vec2 b) { vec2 pa = p - a, ba = b - a; return length(pa - ba * clamp(dot(pa, ba) / dot(ba, ba), 0., 1.)); }
