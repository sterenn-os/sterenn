// A comet: bright head, a narrow blue tail of gas, a wider curved tail of dust.
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec2 head = vec2(-.36, -.34);
  vec2 d = rot(radians(-43.)) * (uv - head);     // x along the tails, away from the Sun
  float s = d.x, w = d.y;
  // gas tail: straight, thin, blue, with knots
  float gw = .022 + .085 * max(s, 0.);
  float gas = exp(-w * w / (gw * gw)) * smoothstep(-.02, .08, s) * exp(-max(s, 0.) * 1.25);
  gas *= .65 + .7 * fbm(vec3(s * 9., w * 30., 1.), 5);
  // dust tail: wider, curving away, pale gold
  float bend = w + .26 * s * s;
  float dw = .035 + .24 * max(s, 0.);
  float dust = exp(-bend * bend / (dw * dw)) * smoothstep(-.03, .1, s) * exp(-max(s, 0.) * 1.9);
  dust *= .6 + .8 * fbm(vec3(s * 5., bend * 14. / (dw * 6.), 4.), 5);
  col = mix(col, col * .55, sat(gas + dust));
  col += hex(0x6fc6ff) * gas * 2.2 + hex(0xfff0cc) * dust * 1.7;
  // head: a small hard core in a round glow
  float hr = length(uv - head);
  col += hex(0xbfeaff) * exp(-hr * hr / .016) * 1.1 + vec3(1.) * exp(-hr * hr / .0022) * 2.6 + hex(0x7fd8ff) * exp(-hr / .11) * .4;
  fragColor = finish(col, gl_FragCoord.xy);
}
