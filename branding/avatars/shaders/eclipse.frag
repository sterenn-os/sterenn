// A total eclipse of the Sun: the black Moon, the pearly corona in long
// streamers, pink flames at the edge.
const float R = .42;
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  float r = length(uv), a = atan(uv.y, uv.x);
  float out_ = max(r - R, 0.);
  // streamers: longer along a tilted axis, fine rays everywhere
  float ax = a - radians(24.);
  float lobes = .55 + .45 * pow(abs(cos(ax)), 1.6);
  vec3 pol = vec3(cos(a), sin(a), 0.);
  float rays = .55 + .9 * fbm(pol * 5. + vec3(0, 0, out_ * 1.2), 6) * (.6 + .8 * vnoise(pol * 19. + vec3(0, 0, out_ * 2.)));
  float corona = exp(-out_ / (.02 + .095 * lobes * rays)) * 1.0 + exp(-out_ / .014) * 1.6;
  col += mix(hex(0xdfe9ff), hex(0xfff6e6), exp(-out_ / .08)) * corona * step(R, r);
  // flames at the limb
  float fl = smoothstep(.6, .8, vnoise(pol * 6. + 3.)) * exp(-out_ / .016);
  col = mix(col, hex(0xff3f6e) * 1.6, sat(fl * 1.4) * step(R, r));
  if (r < R + .003) {
    vec3 n = vec3(uv, sqrt(max(R * R - r * r, 0.))) / R;
    // the Moon's night side, just visible in the light of the Earth
    vec3 moon = hex(0x2a3350) * (.10 + .16 * fbm(n * 5., 5)) * (.5 + .5 * n.z);
    col = mix(col, moon, smoothstep(R + .003, R - .003, r));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
