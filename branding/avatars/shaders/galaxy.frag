// A spiral galaxy seen at an angle: warm core, blue arms, lanes of dust,
// pink clouds where stars are born.
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv) * .9;
  vec2 g = rot(radians(24.)) * uv;
  g.y /= cos(radians(56.));
  g /= .86;
  vec3 w = vec3(g * 2.2, 0.);
  vec2 gw = g + .08 * (vec2(fbm(w + 3., 5), fbm(w + 11., 5)) - .5);
  float rw = length(gw), tw = atan(gw.y, gw.x);
  // two arms winding out of a short bar
  float ph = tw - 2.9 * log(rw + .06);
  float arm = pow(.5 + .5 * cos(2. * ph), 3.2);
  float arm2 = pow(.5 + .5 * cos(2. * ph + 1.5), 4.) * .25;
  float fine = fbm(vec3(gw * 9., 2.), 6), knots = fbm(vec3(gw * 24., 5.), 5);
  float disc = exp(-rw * 2.7) * smoothstep(1.02, .6, rw);
  float light_ = disc * (.10 + 1.9 * (arm + arm2) * (.7 + .6 * fine));
  // dust on the inner edge of the arms
  float dust = pow(.5 + .5 * cos(2. * ph + .85), 3.) * smoothstep(.06, .2, rw) * smoothstep(1., .5, rw);
  dust *= .35 + 1.3 * ridged(vec3(gw * 7., 9.), 5);
  vec3 armc = mix(hex(0xffe6c0), hex(0x9cc3ff), smoothstep(.12, .5, rw));
  vec3 gal = armc * light_ * 4.8 + hex(0x9cc3ff) * exp(-rw * 3.4) * smoothstep(1.05, .5, rw) * .22;
  gal *= 1. - .78 * sat(dust);
  // star-forming clouds and bright young stars along the arms
  gal += hex(0xff6fa0) * pow(sat(knots * 2.1 - .93), 2.) * arm * disc * 34. * smoothstep(.12, .3, rw);
  gal += vec3(.8, .9, 1.) * starfield(g, 26., .5, 3.) * (arm + .1) * disc * 5.;
  // the core: round, warm, not flattened as much as the disc
  vec2 b = rot(radians(24.)) * uv; b.y /= .72;
  float bulge = exp(-dot(b, b) / .012) * 2.6 + exp(-dot(b, b) / .0016) * 3.;
  gal += hex(0xffd9a0) * bulge + hex(0xffc98a) * exp(-rw * rw / .05) * .35;
  col += gal;
  fragColor = finish(col, gl_FragCoord.xy);
}
