// A meteor burning up above the Earth at night: the blue line of the air
// along the horizon, the trail fading behind the head.
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the Earth below: a wide curve, dark sea and clouds lit by the Moon
  vec2 c = vec2(.1, -2.62); float RE = 2.2;
  float h = length(uv - c) - RE;
  // a clear night: the color of the sky low over the Earth, black high up
  vec3 col = mix(SKY_IN * 1.15, SKY_OUT * .12, smoothstep(-.05, .9, h)) + starDust(uv) * smoothstep(-.05, .45, h);
  if (h < 0.) {
    vec3 q = vec3((uv - c) * 2.3, 1.);
    float cl = smoothstep(.42, .7, fbm(q * 1.7 + .3 * warp(q, 1.5), 6));
    vec3 e = mix(hex(0x0c1f4a), hex(0x52608f), cl * .8) * (.5 + .7 * smoothstep(-.5, 0., h));
    // lights of towns on the dark land
    e += hex(0xffc36a) * starfield(q.xy, 30., .5, 4.) * smoothstep(.45, .7, fbm(q * 3. + 2., 4)) * (1. - cl) * .9;
    col = e;
  }
  col += hex(0x5fb4ff) * (exp(-abs(h) / .012) * 1.3 + exp(-max(h, 0.) / .07) * .5 * step(0., h) + exp(h / .05) * .25 * step(h, 0.));
  // the thin green line of the air glowing high above it
  col += hex(0x7dff9a) * exp(-pow((h - .055) / .009, 2.)) * .42;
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
  fragColor = finish(col, gl_FragCoord.xy);
}
