// The night-blue field of the line wallpapers (concept.py draws their lines
// over it): the field and flat stars of the arcs wallpaper, lighter around
// GLOW (frame heights, y up, 0 at the centre). NO_STARS leaves the stars out.
#ifndef GLOW
#define GLOW vec2(.15, -.02)
#endif
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  vec3 col = nightField(p, GLOW);
#ifndef NO_STARS
  // flat stars
  vec2 g = floor(frag / (res.y / 26.)), f = fract(frag / (res.y / 26.));
  if (hash12(g) < .40) {
    vec2 c = vec2(hash12(g + 7.1), hash12(g + 3.3)) * .7 + .15;
    float rad = mix(.8, 2.6, pow(hash12(g + 1.9), 3.)) * res.y / 1440.;
    float s = smoothstep(rad + .8, rad - .8, length(f - c) * res.y / 26.);
    col = mix(col, mix(SKY, HAZE, hash12(g + 4.)), s * mix(.3, .8, hash12(g + 5.)));
  }
#endif
  fragColor = finish(col * 1.6, frag);
}
