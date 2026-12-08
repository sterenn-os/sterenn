// A black hole: light bent around it shows the far side of its glowing disc
// above and below the shadow. Lengths in radii of the hole.
const float RIN = 2.6, ROUT = 8.6;
vec4 disc(vec3 c, vec3 v) {
  float r = length(c.xz);
  if (r < RIN || r > ROUT) return vec4(0);
  float x = (r - RIN) / (ROUT - RIN), a = atan(c.z, c.x);
  // streaks wound up by the rotation
  float sw = a + 5.5 / sqrt(r);
  float n = fbm(vec3(cos(sw) * r * .9, sin(sw) * r * .9, r * 1.6), 6);
  float n2 = fbm(vec3(cos(sw * 2.) * 3., sin(sw * 2.) * 3., r * 4.5), 4);
  float dens = smoothstep(0., .05, x) * pow(1. - x, 1.1) * (.25 + 1.9 * n * n) * (.6 + .8 * n2);
  vec3 col = mix(hex(0xc22a12), hex(0xff8a2a), smoothstep(.75, .25, x));
  col = mix(col, hex(0xffe9b0), smoothstep(.35, .0, x));
  // the side turning towards us is brighter
  vec3 vel = normalize(vec3(-c.z, 0, c.x));
  float dop = pow(1. + .55 * dot(vel, -normalize(v)), 3.);
  return vec4(col * (.55 + 1.5 * pow(1. - x, 3.)) * (.55 + .9 * n) * dop, sat(dens * 2.2));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // camera 34 radii away, a little above the disc, tipped to the left
  mat3 M = rotZ(radians(14.)) * rotX(radians(-9.));
  vec3 p = M * vec3(0, 0, 34.), v = M * normalize(vec3(uv * .30, -1.));
  vec3 h = cross(p, v); float h2 = dot(h, h);
  vec3 acc = vec3(0); float tr = 1.; bool fell = false;
  for (int i = 0; i < 420; i++) {
    float r2 = dot(p, p);
    if (r2 < 1.) { fell = true; break; }
    if (r2 > 2500. && dot(p, v) > 0.) break;
    float dt = clamp(.045 * r2 / (1. + .03 * r2), .02, .9);
    v += -1.5 * h2 * p / pow(r2, 2.5) * dt;
    vec3 pn = p + v * dt;
    if (p.y * pn.y < 0.) {
      vec4 d = disc(mix(p, pn, p.y / (p.y - pn.y)), v);
      acc += d.rgb * d.a * tr; tr *= 1. - d.a;
    }
    p = pn;
  }
  HOLD = vec3(0., 0., .8); TONE = -.3;
  vec3 bg = backdrop(uv);
  // the shadow, and a soft glow of the hot gas around it
  float rr = length(uv);
  bg *= smoothstep(.2, .62, rr);
  if (fell) bg = vec3(0);
  vec3 col = bg * tr + acc;
  col += hex(0xff7a2a) * exp(-pow(rr / .55, 2.)) * .07 * (fell ? 0. : 1.);
  fragColor = finish(col, gl_FragCoord.xy);
}
