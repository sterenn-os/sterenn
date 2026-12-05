// A blue ice giant and its two moons, each on the thin line of its orbit.
const float RP = .38;
vec3 N;
// One moon and its orbit: radius of the orbit, where the moon is on it, its size and color.
void moon(inout vec3 col, vec2 uv, float zs, vec3 L, float orb, float ang, float mr, vec3 mc, float seed) {
  float zr = -(uv.x * N.x + uv.y * N.y) / N.z;
  vec3 P = vec3(uv, zr);
  float rho = length(P);
  bool front = zr > zs;
  float line = smoothstep(.007, .003, abs(rho - orb));
  if (front) col = mix(col, hex(0xd8ecff), line * .5);
  vec3 e1 = normalize(cross(N, vec3(0, 0, 1))), e2 = cross(N, e1);
  vec3 c = (e1 * cos(ang) + e2 * sin(ang)) * orb;
  vec2 d = uv - c.xy;
  float r = length(d);
  if (r < mr && c.z + sqrt(mr * mr - r * r) > zs) {
    vec3 n = vec3(d, sqrt(mr * mr - r * r)) / mr;
    float nz = fbm(n * 4. + seed, 5);
    float day = smoothstep(-.1, .6, dot(n, L));
    vec3 lit = mc * (.7 + .6 * nz) * (day * 1.4 + .03) + hex(0x2a4a9a) * .12 * (1. - day);
    col = mix(col, lit, smoothstep(mr, mr - 2.5 / iResolution.y, r));
  }
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 L = normalize(SUN + vec3(0., .05, .15));
  N = rotZ(radians(16.)) * rotX(radians(-64.)) * vec3(0, 0, 1);
  float r = length(uv);
  float zs = r < RP ? sqrt(RP * RP - r * r) : -1e3;
  // what lies behind the planet first
  moon(col, uv, -1e3, L, .62, 2.5, .068, hex(0xb9b2a6), 1.);
  moon(col, uv, -1e3, L, .9, -.9, .09, hex(0xd9a066), 5.);
  if (zs > -1e2) {
    vec3 n = vec3(uv, zs) / RP;
    float lat = asin(clamp(dot(n, N), -1., 1.));
    vec3 e1 = normalize(cross(N, vec3(0, 0, 1))), e2 = cross(N, e1);
    float lon = atan(dot(n, e1), dot(n, e2));
    vec3 q = vec3(cos(lat) * cos(lon), sin(lat), cos(lat) * sin(lon));
    float t = lat + .03 * (fbm(vec3(q.x * 3., lat * 8., q.z * 3.), 5) - .5);
    float band = vnoise(vec3(t * 6., 2.3, 0.)) * .8 + vnoise(vec3(t * 17., 5.1, 0.)) * .2;
    vec3 pc = mix(hex(0x1c5fbd), hex(0x5fbfe6), smoothstep(.2, .8, band));
    // a few thin white clouds, drawn out along the winds
    float cloud = smoothstep(.66, .8, fbm(vec3(q.x * 2.2, lat * 46., q.z * 2.2), 5));
    pc = mix(pc, hex(0xe6f7ff), cloud * .6 * smoothstep(.3, .6, vnoise(vec3(lat * 9., 7., 0.))));
    // one dark storm
    pc = mix(pc, hex(0x123f8a), smoothstep(.2, .1, length(vec2((lon - .3) * .5, lat + .32))));
    pc = mix(pc, hex(0xe6f7ff), .8 * smoothstep(.05, .02, length(vec2((lon - .36) * .25, lat + .445))));
    float day = smoothstep(-.1, .75, dot(n, L));
    vec3 lit = pc * (day * 1.4 + .02) * (.72 + .28 * n.z);
    lit += hex(0x2a4ab0) * .2 * (1. - day);
    lit = mix(lit, hex(0xcff4ff) * day, pow(1. - n.z, 3.5) * .5);
    col = mix(col, lit, smoothstep(RP, RP - 2.5 / iResolution.y, r));
    // then what passes in front
    moon(col, uv, zs, L, .62, 2.5, .068, hex(0xb9b2a6), 1.);
    moon(col, uv, zs, L, .9, -.9, .09, hex(0xd9a066), 5.);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
