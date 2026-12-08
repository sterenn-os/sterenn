// Background for the logo mark: orbits around the planet of the logo, in
// fainter and fainter rings, a few small planets ride on them, over a
// slate-blue field (echoes.palette.glsl). logo_mark.py lays the mark over it.
// LOGO = centre of the logo, R = the base of the orbits' spacing (frame
// heights); set them with SHADER_DEFINES="$(python3 logo_mark.py --defines)".
#ifndef LOGO
#define LOGO vec2(-.4135, -.0208)
#define R .0720
#endif
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float px = 1. / res.y;
  vec3 col = nightField(p, LOGO);
  vec2 q = p - LOGO;
  float r = length(q);
  // orbits around the planet
  for (int i = 1; i <= 7; i++) {
    float fi = float(i);
    float ri = R * (1. + fi * .9 + fi * fi * .18);
    // as thin as the circles of the release wallpapers
    float w = mix(1.25, .75, fi / 7.) / 1440.;
    float line = smoothstep(w + px * .7, w - px * .7, abs(r - ri));
    float fade = .52 * pow(.78, fi);
    vec3 lc = mix(CYAN, BRAND, clamp(.5 - q.y / ri * .5, 0., 1.));
    col = mix(col, lc, line * fade);
    col += lc * .05 * fade * exp(-abs(r - ri) / .01);
    // a small planet on some echoes
    if (i == 2 || i == 4 || i == 6) {
      float pa = radians(fi == 2. ? 128. : fi == 4. ? -100. : 160.);
      vec2 pp = vec2(cos(pa), sin(pa)) * ri;
      float d = length(q - pp), pr = .006 + .002 * fi / 6.;
      col = mix(col, mix(SKY, HAZE, .6), smoothstep(pr + px * .7, pr - px * .7, d) * .92);
      col += mix(BRAND, ICE, .4) * (.1 * exp(-d / .02) + .25 * exp(-d / (pr * 1.6)));
    }
  }
  fragColor = finish(col * 1.6, frag);
}
