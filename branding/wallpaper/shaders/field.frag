// The night-blue field of the line wallpapers (concept.py draws their lines
// over it): the field of the arcs wallpaper, lighter around GLOW (frame
// heights, y up, 0 at the centre). Its stars come from night_sky.py.
#ifndef GLOW
#define GLOW vec2(.15, -.02)
#endif
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  fragColor = finish(nightField(p, GLOW) * 1.6, frag);
}
