// A meteor crossing a clear night sky above dark hills, the glow of far
// towns behind them, the trail fading behind the head.
const float FOOT = -.74;   // height in the picture of the hills' foot
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // a night in the country: the warm glow of far towns low behind the hills
  float up = uv.y - FOOT;
  vec3 col = mix(hex(0x0b1430), hex(0x020408), smoothstep(.2, 1.6, up)) + starDust(uv) * smoothstep(.15, .5, up);
  col += hex(0xe0954a) * .5 * exp(-max(up, 0.) / .14);
  // the meteor, from the upper right down to the left
  vec2 head = vec2(-.2, .0);
  vec2 d = rot(radians(-30.)) * (uv - head);
  float s = d.x, w = d.y;
  // a thin bright line in a faint wider glow
  float tw = .010 + .032 * sat(s) * (1. - .55 * sat(s)), line = .004 + .009 * sat(s);
  float trail = exp(-w * w / (line * line)) * 1.5 + exp(-w * w / (tw * tw)) * .4 * (.7 + .6 * fbm(vec3(s * 14., w * 40., 2.), 4));
  trail *= smoothstep(-.01, .03, s) * pow(max(1. - s / 1.15, 0.), 1.5);
  vec3 tc = mix(hex(0xff5a1f), hex(0xffd27a), exp(-s * 3.5));
  tc = mix(tc, hex(0x9dffc0), exp(-s * 6.) * .7);
  tc = mix(tc, vec3(1.), exp(-s * 14.));
  col += tc * trail * 2.6;
  // sparks shed along the trail
  float sp = starfield(d * vec2(1., 2.2) + vec2(0., .5), 22., .55, 3.) * exp(-abs(w) / .05) * smoothstep(.05, .2, s) * smoothstep(1., .4, s);
  col += hex(0xffb35a) * sp * 1.5;
  float hr = length(uv - head);
  // the head: a point of light with short rays
  col += vec3(1., .96, .88) * (exp(-hr * hr / .0006) * 3.2 + glint(uv - head, .06) * .45) + hex(0xffc76a) * exp(-hr * hr / .005) * .7 + hex(0x7fe0ff) * exp(-hr / .04) * .2;
  // two rows of hills, the far one paler in the haze, the near one black
  for (int i = 0; i < 2; i++) {
    float k = float(i);
    float top = FOOT + .1 - .12 * k + (.26 - .04 * k) * ridge(uv.x * (1. - .3 * k) + 1.3 + 4. * k, 1.9 - .5 * k, 3. + k, 0.);
    col = mix(col, mix(hex(0x14213d), hex(0x03050b), k), smoothstep(.003, -.003, uv.y - top));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
