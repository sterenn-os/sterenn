// The Sun: grains of hot gas, a few spots, arches of fire at the limb.
const float R = .60;
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  float r = length(uv), a = atan(uv.y, uv.x);
  // corona and arches outside the disc
  float out_ = max(r - R, 0.);
  vec3 pol = vec3(cos(a), sin(a), 0.);
  float wisp = ridged(pol * 2.6 + vec3(0, 0, out_ * 3.), 5);
  float arch = ridged(pol * 5. + vec3(3., 1., out_ * 9.), 4);
  col += hex(0xff8a2a) * exp(-out_ / .085) * (.25 + .9 * wisp) * .75;
  col += hex(0xffd06a) * exp(-out_ / .03) * .8;
  col += hex(0xff5a2a) * smoothstep(.62, .95, arch) * exp(-out_ / .07) * 1.6 * step(R, r);
  if (r < R + .004) {
    vec3 n = vec3(uv, sqrt(max(R * R - r * r, 0.))) / R;
    vec3 q = rotY(.5) * rotX(-.3) * n;
    // grains: small bright cells with darker lanes
    float g = fbm(q * 34., 4), g2 = fbm(q * 9. + .7 * warp(q, 5.), 5), big = fbm(q * 3., 4);
    float t = .55 + .5 * (g - .5) + .7 * (g2 - .5);
    // spots: a few dark cores with a lighter fringe
    float sp = smoothstep(.735, .775, fbm(q * 2.3 + 11., 3) + .22 * smoothstep(.5, .1, abs(q.y)) - .08);
    float core = smoothstep(.785, .81, fbm(q * 2.3 + 11., 3) + .22 * smoothstep(.5, .1, abs(q.y)) - .08);
    vec3 hot = mix(hex(0xe8641a), hex(0xffc23a), smoothstep(.25, .7, t));
    hot = mix(hot, hex(0xfff3c4), smoothstep(.68, .95, t + (big - .5) * .5));
    // none at the limb, where a spot would notch the edge
    float inside = smoothstep(.3, .55, n.z);
    hot = mix(hot, hex(0xa83a10), sp * .7 * inside);
    hot = mix(hot, hex(0x4a1606), core * inside);
    // darker, redder towards the limb
    float mu = n.z;
    hot *= mix(vec3(.55, .32, .2), vec3(1.), pow(mu, .55)) * 1.55;
    hot += hex(0xffd88a) * smoothstep(.7, .95, ridged(q * 6. + 4., 4)) * (1. - mu) * .7;
    col = mix(col, hot, smoothstep(R + .004, R - .004, r));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
