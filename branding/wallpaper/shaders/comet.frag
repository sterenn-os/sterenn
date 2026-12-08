// A comet: its bright head high on the right, two tails streaming towards
// the lower left, a straight blue ion tail and a wide, gently curved dust
// tail, across a glacier-blue sky.
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  vec3 col = skyBase(p);
  col += nightSky(frag + res.y * vec2(1.3, .7), 1.);
  vec2 head = vec2(.36, .2);
  vec2 dir = normalize(vec2(-1., -.5));            // away from the star
  vec2 nrm = vec2(-dir.y, dir.x);
  vec2 v = p - head;
  float along = dot(v, dir), across = dot(v, nrm);
  float t = max(along, 0.);
  float ahead = smoothstep(-.02, .01, along);
  // ion tail: straight, soft, made of fine streamers that fan out
  float iw = .006 + .06 * t;
  float streak = .25 + 1.05 * pow(ridged(vec3(across / iw * 2.2, t * 1.2, 3.), 6), 1.8);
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
  float rh = length(v), hood = length(vec2(along * (along > 0. ? .5 : 1.25), across));
  col += mix(BRAND, ICE, .5) * exp(-hood / .017) * .8 + HAZE * exp(-rh / .0032) * 3.;
  col += BRAND * exp(-rh / .11) * .1;
  fragColor = finish(col, frag);
}
