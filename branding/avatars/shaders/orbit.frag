// A blue giant under its storms (giant.jpg, NASA's map of Neptune) and two
// moons, each on the thin line of its orbit.
uniform sampler2D giant;
const float RP = .46;
vec3 N;
// One moon and its orbit: radius of the orbit, where the moon is on it, its size and color.
void moon(inout vec3 col, vec2 uv, float zs, vec3 L, float orb, float ang, float mr, vec3 mc, float seed) {
  float zr = -(uv.x * N.x + uv.y * N.y) / N.z;
  vec3 P = vec3(uv, zr);
  float rho = length(P);
  bool front = zr > zs;
  float near = smoothstep(-orb, orb, zr);
  float line = smoothstep(.0035 + .003 * near, .0015, abs(rho - orb));
  if (front) col = mix(col, hex(0xe6f2ff), line * mix(.22, .7, near));
  vec3 e1 = normalize(cross(N, vec3(0, 0, 1))), e2 = cross(N, e1);
  vec3 c = (e1 * cos(ang) + e2 * sin(ang)) * orb;
  vec2 d = uv - c.xy;
  float r = length(d);
  if (r < mr && c.z + sqrt(mr * mr - r * r) > zs) {
    vec3 n = vec3(d, sqrt(mr * mr - r * r)) / mr;
    vec3 m = rotY(seed) * n;
    float nz = fbm(m * 3. + seed, 5), pock = smoothstep(.6, .72, vnoise(m * 9. + seed)) + smoothstep(.66, .74, vnoise(m * 21. + seed));
    float day = smoothstep(-.05, .35, dot(n, L)) * (.55 + .45 * sat(dot(n, L)));
    vec3 lit = mc * (.45 + .9 * smoothstep(.3, .7, nz)) * (1. - .28 * sat(pock)) * (day * 1.5 + .02) + hex(0x2a4a9a) * .08 * (1. - day);
    col = mix(col, lit, smoothstep(mr, mr - 2.5 / iResolution.y, r));
  }
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  HOLD = vec3(0., 0., .78); TONE = -.45;
  vec3 col = deepSky(uv, .6) * .85;
  vec3 L = normalize(vec3(-.78, .5, .37));
  N = rotZ(radians(16.)) * rotX(radians(-64.)) * vec3(0, 0, 1);
  float r = length(uv);
  float zs = r < RP ? sqrt(RP * RP - r * r) : -1e3;
  // what lies behind the planet first
  moon(col, uv, -1e3, L, .64, 2.5, .074, hex(0xb9b2a6), 1.);
  moon(col, uv, -1e3, L, .92, -.9, .096, hex(0xd9a066), 5.);
  if (zs > -1e2) {
    vec3 n = vec3(uv, zs) / RP;
    float lat = asin(clamp(dot(n, N), -1., 1.));
    vec3 e1 = normalize(cross(N, vec3(0, 0, 1))), e2 = cross(N, e1);
    float lon = atan(dot(n, e1), dot(n, e2));
    vec2 at = vec2(lon / (2. * PI) + .5, lat / PI + .5);
    // the storms stay faint, as through the giant's haze
    vec3 pc = srgb(mix(textureLod(giant, at, 3.5).rgb, texture(giant, at).rgb, .45));
    // deeper and bluer than the map, which is pale
    pc = pow(pc, vec3(1.25)) * vec3(.62, 1.02, 1.75) * 1.5;
    float day = smoothstep(-.12, .7, dot(n, L));
    vec3 lit = pc * (day * 1.7 + .012) * (.68 + .32 * n.z);
    lit += hex(0x2a4ab0) * .16 * (1. - day);
    // the haze of its air, bright along the lit edge
    lit = mix(lit, hex(0xcff4ff) * day * 1.5, pow(1. - n.z, 3.2) * .65);
    col = mix(col, lit, smoothstep(RP, RP - 2.5 / iResolution.y, r));
    // then what passes in front
    moon(col, uv, zs, L, .64, 2.5, .074, hex(0xb9b2a6), 1.);
    moon(col, uv, zs, L, .92, -.9, .096, hex(0xd9a066), 5.);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
