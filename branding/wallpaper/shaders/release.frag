// A release wallpaper: the release's star on a sky chart, its constellation
// drawn with thin lines, circles around the star echoing the orbits of the
// arcs wallpaper, over the same night-blue field.
// Stars and lines: SHADER_DEFINES="$(python3 release.py --defines NAME)"; the
// first star is the release's.
float seg(vec2 p, vec3 a, vec3 b) {
  // a constellation line, stopping short of both stars
  vec2 ab = b.xy - a.xy;
  float l = length(ab), t = clamp(dot(p - a.xy, ab) / (l * l), 0., 1.);
  float d = length(p - a.xy - ab * t), s = t * l;
  float ga = a.z < 1.5 ? .022 : .016, gb = b.z < 1.5 ? .022 : .016;
  float w = 1.3 / 1440.;
  return smoothstep(w + .7 / 1440., w - .7 / 1440., d) * smoothstep(ga, ga + .006, s) * smoothstep(gb, gb + .006, l - s);
}
vec3 star(vec2 p, vec3 s, bool hero) {
  vec2 v = p - s.xy;
  float d = length(v);
  float size = mix(5.8, 2.2, clamp((s.z - 1.) / 3.5, 0., 1.)) / 1440.;
  vec3 c = HAZE * smoothstep(size + .8 / 1440., size - .8 / 1440., d) * 1.6;
  c += mix(BRAND, ICE, .5) * exp(-d / (size * 3.)) * .35;
  if (hero) {
    float rays = exp(-abs(v.x) / (.7 / 1440.)) * exp(-abs(v.y) / .024) + exp(-abs(v.y) / (.7 / 1440.)) * exp(-abs(v.x) / .024);
    c += HAZE * (rays * 1.1 + exp(-d / .004) * 1.2) + mix(BRAND, ICE, .4) * exp(-d / .04) * .2;
  }
  return c;
}
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float px = 1. / res.y;
  vec2 hero = ST[0].xy;
  vec3 col = nightField(p, hero);
  // flat stars, a different scatter for each release
  vec2 g = floor(frag / (res.y / 30.)), f = fract(frag / (res.y / 30.));
  bool keep = true;
#ifdef CLEAR
  vec2 cell = (g + .5) / 30. - vec2(.5 * res.x / res.y, .5);
  keep = any(lessThan(cell, CLEAR.xy - .5 / 30.)) || any(greaterThan(cell, CLEAR.zw + .5 / 30.));
#endif
  g += SEED;
  if (keep && hash12(g) < .42) {
    vec2 c = vec2(hash12(g + 7.1), hash12(g + 3.3)) * .7 + .15;
    float rad = mix(.7, 2.2, pow(hash12(g + 1.9), 3.)) * res.y / 1440.;
    float s = smoothstep(rad + .8, rad - .8, length(f - c) * res.y / 30.);
    col = mix(col, mix(SKY, HAZE, hash12(g + 4.)), s * mix(.25, .7, hash12(g + 5.)));
  }
  vec2 q = p - hero;
  float r = length(q);
  // circles around the star, as far apart on every release
  for (int i = 1; i <= 7; i++) {
    float ri = float(i) * .33;
    float w = mix(1.5, .9, float(i) / 7.) / 1440.;
    float line = smoothstep(w + px * .7, w - px * .7, abs(r - ri));
#ifdef CLEAR
    line *= smoothstep(0., .06, length(max(max(CLEAR.xy - p, p - CLEAR.zw), 0.)));
#endif
    float fade = .42 * pow(.78, float(i));
    vec3 lc = mix(CYAN, BRAND, clamp(.5 - q.y / ri * .5, 0., 1.));
    col = mix(col, lc, line * fade);
    col += lc * .04 * fade * exp(-abs(r - ri) / .01);
  }
  float lines = 0.;
  for (int i = 0; i < NL; i++) lines = max(lines, seg(p, ST[LN[i].x], ST[LN[i].y]));
  col = mix(col, mix(ICE, SKY, .3), lines * .7);
  for (int i = 0; i < NS; i++) col += star(p, ST[i], i == 0);
  fragColor = finish(col * 1.6, frag);
}
