// A comet low over the mountains after sunset: its green head, a narrow blue
// tail of gas, a wider curved tail of dust, the last light on the snow.
const float FOOT = -.6;
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // what is left of the day: orange along the mountains, a teal band, the
  // night coming from above
  float up = uv.y - FOOT;
  vec3 col = mix(hex(0xf0904a), hex(0x2f7f8f), smoothstep(.02, .42, up));
  col = mix(col, hex(0x0c2238), smoothstep(.35, 1.1, up));
  col = mix(col, hex(0x03070f), smoothstep(1., 1.8, up));
  col += starDust(uv) * smoothstep(.45, 1.1, up);
  vec2 head = vec2(-.38, -.2);
  vec2 d = rot(radians(-43.)) * (uv - head);     // x along the tails, away from the Sun
  float s = d.x, w = d.y;
  // gas tail: straight, thin, blue, in fine streamers
  float gw = .012 + .06 * max(s, 0.);
  float gas = exp(-w * w / (gw * gw)) * smoothstep(-.02, .08, s) * exp(-max(s, 0.) * 1.15);
  gas *= .35 + 1.1 * fbm(vec3(w / gw * 2.6, s * 1.6, 1.), 5) + .5 * fbm(vec3(s * 9., w * 30., 1.), 4);
  // dust tail: wider, curving away, pale gold, in bands
  float bend = w + .26 * s * s;
  float dw = .026 + .17 * max(s, 0.);
  float dust = exp(-bend * bend / (dw * dw)) * smoothstep(-.03, .1, s) * exp(-max(s, 0.) * 1.8);
  dust *= .5 + .9 * fbm(vec3(s * 5., bend * 14. / (dw * 6.), 4.), 5);
  col = mix(col, col * .55, sat(gas + dust));
  col += hex(0x6fc6ff) * gas * 2.1 + hex(0xfff0cc) * dust * 1.35;
  // head: a small hard core in a round green glow
  float hr = length(uv - head);
  col += hex(0x8dffc4) * exp(-hr * hr / .0065) * .9 + vec3(1.) * exp(-hr * hr / .0008) * 3. + hex(0x5dffb0) * exp(-hr / .075) * .3;
  col += vec3(.9, 1., .95) * glint(uv - head, .05) * .5;
  // three ranges of mountains, each paler in the haze than the one before
  // it, a little snow left in the light near their tops
  for (int i = 0; i < 3; i++) {
    float k = float(i), x = uv.x * (.6 + .3 * k) + 3. + k * 7.;
    float top = FOOT + .06 - .13 * k + (.34 - .05 * k) * peaks(x, 2. + k) + .012 * (fbm(vec3(x * 17., k, 5.), 5) - .5);
    float below = top - uv.y;
    float lean = x + below * 1.1 + .1 * (fbm(vec3(x * 9., below * 12., k), 5) - .5);
    // each flank turns to the last light or away from it, in ribs and gullies
    float rib = fbm(vec3(lean * 34., below * 10., k + 2.), 5) - .5;
    float lit = smoothstep(-.05, .05, peaks(lean + .012, 2. + k) - peaks(lean - .012, 2. + k) + rib * .07);
    float snow = smoothstep(.36, .64, fbm(vec3(x * 8. + below * 6., below * 22., k), 6) + .35 * smoothstep(.2, .0, below) + rib * .18);
    vec3 rock = hex(0x0a1420) * (.5 + fbm(vec3(x * 26., below * 40., k), 5)) * (1.25 - .45 * k);
    rock = mix(rock, mix(hex(0x2a4466) * .45, hex(0xd0d6de) * .38, lit) * (.82 + .36 * fbm(vec3(x * 60., below * 70., k), 4)), snow * .85);
    rock = mix(rock, SKY_IN * .9 + hex(0xffb070) * .12, (.5 - .21 * k) * exp(-below / .22));
    col = mix(col, rock, smoothstep(.003, -.003, -below));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
