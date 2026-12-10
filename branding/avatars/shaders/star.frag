// The Sun as the Solar Dynamics Observatory sees it in extreme ultraviolet
// (sun.jpg, NASA): its mottled gas, its bright regions and a great
// prominence, in the colors of fire.
uniform sampler2D sun;
const float R = .60;
const float DISC = .8403;   // radius of the Sun in sun.jpg, in half-widths
// from the dark lanes to the brightest regions
vec3 fire(float heat) {
  vec3 c = mix(hex(0x8f1f08), hex(0xe2560c), smoothstep(.08, .25, heat));
  c = mix(c, hex(0xffa51e), smoothstep(.24, .42, heat));
  return mix(c, hex(0xfff0c0), smoothstep(.45, .9, heat));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  float r = length(uv), out_ = max(r - R, 0.);
  // its light hides the stars around it
  vec3 col = vec3(.004, .004, .012) + starDust(uv) * smoothstep(.8, 1.15, r) * .6;
  // the corona: a glow around the disc, drawn out in long streamers
  vec3 pol = vec3(uv / max(r, 1e-4), 0.);
  float rays = pow(fbm(pol * 1.7 + vec3(0, 0, out_ * .5 + 2.), 4), 2.) * (.75 + .5 * fbm(pol * 9. + vec3(0, 0, out_), 3));
  col += hex(0xff7a1a) * exp(-out_ / (.04 + .5 * rays)) * .6 + hex(0xffd06a) * exp(-out_ / .03) * .55;
  vec2 t = uv / R * DISC;
  float heat = dot(texture(sun, t * .5 + .5).rgb, vec3(1. / 3.)) * step(max(abs(t.x), abs(t.y)), .995);
  // the disc is whole, what leaps off its limb is as thick as it is bright
  float body = max(smoothstep(R * 1.005, R * .985, r), smoothstep(.03, .2, heat));
  // a little darker and redder towards the limb, as a ball of gas is
  float mu = sqrt(max(1. - r * r / (R * R), 0.));
  col = mix(col, fire(heat) * mix(vec3(.8, .66, .6), vec3(1.), pow(mu, .6)) * 1.5, body);
  fragColor = finish(col, gl_FragCoord.xy);
}
