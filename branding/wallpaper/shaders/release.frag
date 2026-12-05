// A release wallpaper: the release's star on a sky chart, its constellation
// drawn with hair-thin lines, circles around the star echoing the orbits of
// the arcs wallpaper, over the same night-blue field. release.py lays the
// other stars of that sky over it (night_sky.py).
// Stars, their colours and lines: SHADER_DEFINES="$(python3 release.py --defines NAME)"; the
// first star is the release's.
// How bright a star of the figure is drawn, 0 to 1, and its radius
float shine(float mag) { return clamp((5.2 - mag) / 3.3, 0., 1.); }
float radius(float mag) { return mix(1.9, 5.4, pow(shine(mag), 1.2)) / 1440.; }
float seg(vec2 p, vec3 a, vec3 b) {
  // a constellation line, stopping short of both stars
  vec2 ab = b.xy - a.xy;
  float l = length(ab), t = clamp(dot(p - a.xy, ab) / (l * l), 0., 1.);
  float d = length(p - a.xy - ab * t), s = t * l;
  float ga = radius(a.z) * 1.9 + .0075, gb = radius(b.z) * 1.9 + .0075;
  float w = .62 / 1440.;
  return smoothstep(w + .7 / 1440., w - .7 / 1440., d) * smoothstep(ga, ga + .004, s) * smoothstep(gb, gb + .004, l - s);
}
vec3 star(vec2 p, vec3 s, vec3 tint, bool hero) {
  vec2 v = p - s.xy;
  float d = length(v), size = radius(s.z);
  // a white heart, then a breath of the star's own colour, wider when brighter
  vec3 c = mix(HAZE, tint, .12) * smoothstep(size + .8 / 1440., size - .8 / 1440., d) * 1.6;
  c += mix(mix(BRAND, ICE, .6), tint, .55) * (exp(-d / (size * 1.5)) * .55 + exp(-d / (size * 6.)) * (.05 + .11 * shine(s.z)));
  if (hero) {
    // four rays, thin as a hair, long and fading
    vec2 a = abs(v);
    float thin = .55 / 1440.;
    float rays = exp(-a.x / thin) * (exp(-a.y / .020) * .9 + exp(-a.y / .042) * .3) * smoothstep(.22, .06, a.y)
               + exp(-a.y / thin) * (exp(-a.x / .020) * .9 + exp(-a.x / .042) * .3) * smoothstep(.22, .06, a.x);
    float soft = exp(-a.x / (thin * 5.)) * exp(-a.y / .03) + exp(-a.y / (thin * 5.)) * exp(-a.x / .03);
    c += HAZE * (rays * 1.25 + soft * .1 + exp(-d / .0032) * 1.5);
    c += mix(BRAND, ICE, .45) * (exp(-d / .022) * .3 + exp(-d / .11) * .05);
  }
  return c;
}
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float px = 1. / res.y;
  vec2 hero = ST[0].xy;
  vec3 col = nightField(p, hero);
  vec2 q = p - hero;
  float r = length(q);
  // circles around the star, as far apart on every release
  for (int i = 1; i <= 7; i++) {
    float ri = float(i) * .33;
    float w = mix(1.15, .7, float(i) / 7.) / 1440.;
    float line = smoothstep(w + px * .7, w - px * .7, abs(r - ri));
#ifdef CLEAR
    // none behind the name
    line *= smoothstep(0., .06, length(max(max(CLEAR.xy - p, p - CLEAR.zw), 0.)));
#endif
    float fade = .40 * pow(.78, float(i));
    vec3 lc = mix(CYAN, BRAND, clamp(.5 - q.y / ri * .5, 0., 1.));
    col = mix(col, lc, line * fade);
    col += lc * .05 * fade * exp(-abs(r - ri) / .01);
  }
  float lines = 0.;
  for (int i = 0; i < NL; i++) lines = max(lines, seg(p, ST[LN[i].x], ST[LN[i].y]));
  col = mix(col, mix(ICE, SKY, .25), lines * .62);
  for (int i = 0; i < NS; i++) col += star(p, ST[i], TINT[i], i == 0);
  fragColor = finish(col * 1.6, frag);
}
