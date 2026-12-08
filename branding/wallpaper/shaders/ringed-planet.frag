// A giant amber planet rising from the lower right corner, its thin rings
// sweeping across the frame, under a quiet night-blue sky with a few stars.
const float TILT = .24;                          // sine of the rings' opening
float span(float x, float a, float b, float s) { return smoothstep(a - s, a + s, x) * smoothstep(b + s, b - s, x); }
// Ring matter along the radius, in planet radii: a faint inner ring, a wide
// dense one, a dark division, an outer ring with a thin gap, all of it finely
// grooved. fw is the width of a pixel there, to keep the grooves smooth.
float matter(float x, float fw) {
  float s = max(fw, .003), fine = 0., amp = .5, f = 26.;
  for (int i = 0; i < 6; i++) {
    fine += amp * (vnoise(vec3(x * f, float(i) * 7.3, 1.)) - .5) * smoothstep(.6, .15, fw * f);
    f *= 2.2; amp *= .66;
  }
  float d = span(x, 1.25, 1.42, s) * mix(.1, .26, smoothstep(1.25, 1.42, x))
          + span(x, 1.428, 1.74, s) * mix(.72, .95, smoothstep(1.43, 1.74, x))
          + span(x, 1.79, 1.98, s) * .6;
  d *= 1. - .85 * span(x, 1.928, 1.936, s);
  d *= 1. - .45 * smoothstep(.6, .72, vnoise(vec3(x * 70., 3., 2.))) * smoothstep(.02, .006, fw);
  return clamp(d * (1. + 2.1 * fine), 0., 1.);
}
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float ar = res.x / res.y, pr = .36, px = 1.2 / res.y / pr;
  vec3 col = skyBase(p);
  col += nightSky(frag + res.y * vec2(4.1, 3.3), 1.);
  vec2 c = vec2(.5 * ar - .36, -.3);            // planet centre, near the lower right corner
  // from here on in planet radii, x along the rings' long axis
  mat2 turn = rot(radians(16.));
  vec2 q = turn * (p - c) / pr;
  vec3 pole = vec3(0., sqrt(1. - TILT * TILT), TILT);
  vec3 ld = normalize(vec3(turn * vec2(-.8, .6), .7));   // light from the upper left
  // the rings, where the line of sight crosses their plane
  vec3 hit = vec3(q, -q.y * pole.y / pole.z);
  float er = length(hit);
  float m = matter(er, fwidth(er));
  float toward = dot(hit, ld);
  float shade = smoothstep(1.03, .97, sqrt(max(er * er - toward * toward, 0.))) * step(toward, 0.);
  vec3 rc = mix(RING_IN, RING_OUT, smoothstep(1.3, 1.98, er));   // colours: ringed-planet.palette.glsl
  rc *= (.3 + .5 * m) * (1. - .92 * shade);
  float ra = m * .82;
  // the planet: soft cloud bands along the rings, the rings' shadow below them
  float r = length(q);
  float body = smoothstep(1. + px, 1. - px, r);
  vec3 n = vec3(q, sqrt(max(0., 1. - r * r)));
  float lit = dot(n, ld);
  float day = smoothstep(-.25, .75, lit);
  float lat = dot(n, pole);
  float lon = atan(n.x, dot(n, vec3(0., -pole.z, pole.y)));
  float wave = lat + .025 * (fbm2(vec2(lon * 2.5, lat * 9.), 4) - .5);
  float bands = fbm2(vec2(wave * 11., 4.), 5) * .7 + .3 * fbm2(vec2(wave * 34., lon * .8), 4);
  vec3 pc = mix(PLANET_LOW, PLANET_HIGH, .2 + .75 * bands) * (.14 + .86 * day);
  float under = -lat / dot(ld, pole);              // way to the ring plane, towards the light
  float sr = length(n + max(under, 0.) * ld);
  pc *= 1. - .62 * matter(sr, fwidth(sr)) * step(0., under);
  pc += PLANET_RIM * pow(1. - n.z, 3.5) * (.12 + .5 * day);   // atmosphere rim
  // far half of the rings, the planet, then the near half over it
  float out_ = max(r - 1., 0.) * pr;
  float side = max(0., dot(normalize(q), normalize(ld.xy)));
  col += PLANET_AIR * .12 * exp(-out_ / .07) + mix(PLANET_AIR, PLANET_RIM, .3) * exp(-out_ / .005) * side * .14;
  if (hit.z <= 0.) col = mix(col, rc, ra);
  col = mix(col, pc, body);
  if (hit.z > 0.) col = mix(col, rc, ra);
  fragColor = finish(col, frag);
}
