// A comet: its bright head high on the right, two tails streaming towards
// the lower left, a straight blue ion tail and a wide, gently curved dust
// tail, across a deep blue sky.
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  vec3 col = skyBase(p);
  col += vec3(.85, .9, 1.) * stars(frag, .05, res.y / 60.) * .6;
  col += vec3(.9, .95, 1.) * stars(frag + 23., .02, res.y / 26.) * .9;
  vec2 head = vec2(.36, .2);
  vec2 dir = normalize(vec2(-1., -.5));            // away from the star
  vec2 nrm = vec2(-dir.y, dir.x);
  vec2 v = p - head;
  float along = dot(v, dir), across = dot(v, nrm);
  float t = max(along, 0.);
  float ahead = smoothstep(-.02, .01, along);
  // ion tail: straight, soft, made of fine streamers that fan out
  float iw = .006 + .06 * t;
  float streak = .3 + .9 * pow(ridged(vec3(across / iw * 2.2, t * 1.2, 3.), 4), 1.5);
  float ion = exp(-pow(across / iw, 2.)) * exp(-t / .6) * streak * ahead;
  col += mix(BRAND, CYAN, .35) * ion * .75;
  // dust tail: wider, curved, paler, its bright edge on the outside of the curve
  float bend = across + .22 * t * t;
  float dw = .008 + .13 * t;
  float prof = clamp(bend / dw, -1.5, 3.);
  float dust = exp(-pow((bend - .45 * dw) / (.75 * dw), 2.)) * exp(-t / .7) * ahead;
  dust *= (.65 + .35 * fbm2(vec2(t * 5., prof * 1.2), 4)) * (.6 + .6 * smoothstep(.0, 1.1, prof));
  col += mix(BRAND, mix(SKY, HAZE, .4), .6) * dust * .75;
  // coma and nucleus
  float rh = length(v);
  col += mix(BRAND, ICE, .5) * exp(-rh / .025) * .8 + HAZE * exp(-rh / .005) * 2.5;
  col += BRAND * exp(-rh / .12) * .12;
  fragColor = finish(col, frag);
}
