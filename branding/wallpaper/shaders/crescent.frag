// A crescent: a large night-blue planet seen almost against its star, only
// a thin lit edge on its left, opening to the right, with a small moon in
// the opening, over a calm deep blue sky.
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float px = 1. / res.y;
  vec3 col = skyBase(p);
  col += vec3(.85, .9, 1.) * stars(frag, .045, res.y / 60.) * .55;
  vec3 ld = normalize(vec3(-.62, .16, -.78));     // the star: left, a little up, behind
  // the planet
  vec2 c = vec2(-.12, -.01);
  float pr = .26;
  vec2 q = p - c;
  float r = length(q);
  float body = smoothstep(pr + px, pr - px, r);
  float out_ = max(r - pr, 0.);
  vec3 n = vec3(q / pr, sqrt(max(0., 1. - dot(q, q) / (pr * pr))));
  float lit = dot(n, ld);
  float day = smoothstep(-.03, .16, lit);
  float term = exp(-abs(lit) / .08);              // soft terminator
  vec2 uv = vec2(atan(n.x, n.z) * 1.4, asin(clamp(n.y, -1., 1.)) * 2.4);
  float cloud = fbm2(uv * 3. + 7., 5);
  vec3 night = mix(ABYSS, DEEP, .3 + .35 * cloud) * (.36 + .22 * smoothstep(-.7, .05, lit));
  vec3 dayc = mix(DEEP, mix(BRAND, SKY, .6), .35 + .6 * cloud) * 1.1;
  vec3 pc = mix(night, dayc * 1.25, day) + BRAND * term * .18;
  // the atmosphere, backlit: a thin ring all round, bright on the lit side
  float side = pow(max(0., dot(normalize(q), normalize(ld.xy))), 1.5);
  float rim = exp(-out_ / .012) * (.12 + 1.1 * side) + exp(-out_ / .06) * (.05 + .3 * side);
  col += mix(BRAND, CYAN, .3) * rim * (1. - body);
  col += mix(VIOLET, BRAND, .5) * exp(-out_ / .3) * .1 * (1. - body);
  pc += mix(BRAND, ICE, .4) * pow(1. - n.z, 4.) * (.2 + 1.4 * side);
  col = mix(col, pc, body);
  // the moon, in the opening of the crescent, lit by the same star
  vec2 mc = c + vec2(pr * 1.42, pr * .12);
  float mr = .03;
  vec2 mq = p - mc;
  float mrr = length(mq);
  float mbody = smoothstep(mr + px, mr - px, mrr);
  vec3 mn = vec3(mq / mr, sqrt(max(0., 1. - dot(mq, mq) / (mr * mr))));
  float mlit = smoothstep(-.05, .2, dot(mn, normalize(ld + vec3(0., 0., .35))));
  vec3 mcol = mix(mix(ABYSS, DEEP, .3) * .5, mix(SKY, HAZE, .5) * 1.3, mlit) * (.85 + .15 * fbm2(mq * 120., 3));
  col += BRAND * .12 * exp(-max(mrr - mr, 0.) / .02) * (1. - mbody);
  col = mix(col, mcol, mbody);
  fragColor = finish(col, frag);
}
