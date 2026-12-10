// Shared helpers of the release wallpaper's shader (release.frag): its
// palette (sRGB hex, made linear-ish by srgb()), its finish, its field.
vec3 srgb(vec3 c) { return pow(c, vec3(2.2)); }
vec3 hex(int h) { return srgb(vec3(float((h >> 16) & 255), float((h >> 8) & 255), float(h & 255)) / 255.); }
#define BRAND hex(0x4f8dff)
#define SKY hex(0x8fb6ff)
#define ICE hex(0xcfe0ff)
#define HAZE hex(0xeef3ff)
#define CYAN hex(0x5fe3ff)

// hash12 ("Hash without Sine") is published under the MIT
// licence, aces is a published curve fit: branding/shader-notices.txt
float hash12(vec2 p) { vec3 p3 = fract(vec3(p.xyx) * .1031); p3 += dot(p3, p3.yzx + 33.33); return fract((p3.x + p3.y) * p3.z); }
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

// The night-blue field of the release wallpapers, lighter around glow (both
// in frame heights, y up, 0 at the centre).
#define FIELD_LOW hex(0x14234a)
#define FIELD_HIGH hex(0x1a2f63)
#define FIELD_GLOW hex(0x22407e)
vec3 nightField(vec2 p, vec2 glow) {
  vec3 col = mix(FIELD_LOW, FIELD_HIGH, smoothstep(-.6, .6, p.y + p.x * .3));
  return mix(col, FIELD_GLOW, exp(-dot(p - glow, p - glow) / .5) * .6);
}
