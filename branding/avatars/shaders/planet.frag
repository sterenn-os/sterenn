// A ringed giant: bands of cloud, rings with their gaps, the shadows each
// casts on the other.
const float RP = .42, RIN = .53, ROUT = .95;
float ringAlpha(float rho) {
  float x = (rho - RIN) / (ROUT - RIN);
  if (x < 0. || x > 1.) return 0.;
  float a = mix(.22, .5, smoothstep(0., .22, x));               // inner, thin ring
  a = mix(a, .97, smoothstep(.2, .26, x));                      // bright, dense ring
  a *= 1. - .93 * smoothstep(.615, .63, x) * smoothstep(.69, .675, x);   // the wide gap
  a = mix(a, .72, smoothstep(.675, .7, x));                     // outer ring
  a *= 1. - .8 * smoothstep(.895, .9, x) * smoothstep(.918, .913, x);    // a narrow gap
  a *= .74 + .5 * vnoise(vec3(x * 46., 2., 5.)) * (.6 + .8 * vnoise(vec3(x * 150., 7., 1.)));
  return sat(a) * smoothstep(0., .012, x) * smoothstep(1., .985, x);
}
vec3 ringColor(float rho) {
  float x = (rho - RIN) / (ROUT - RIN);
  vec3 c = mix(hex(0x9a8468), hex(0xe9d9b8), smoothstep(.1, .45, x));
  c = mix(c, hex(0xcbb893), smoothstep(.62, .72, x));
  return c * (.85 + .3 * vnoise(vec3(x * 23., 4., 9.)));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  vec3 L = normalize(SUN + vec3(.0, .05, .1));
  // the planet's axis, tipped towards the viewer and to the right
  vec3 N = rotZ(radians(-20.)) * rotX(radians(-68.)) * vec3(0, 0, 1);
  float r = length(uv);
  float zs = r < RP ? sqrt(RP * RP - r * r) : -1e3;
  float zr = -(uv.x * N.x + uv.y * N.y) / N.z;
  vec3 P = vec3(uv, zr);
  float rho = length(P), ra = ringAlpha(rho);
  // rings behind the planet first, then the planet, then the rings in front
  vec3 rc = ringColor(rho);
  float b = dot(P, L), disc = b * b - (rho * rho - RP * RP);
  float inShadow = (disc > 0. && b < 0.) ? smoothstep(0., .0025, disc) : 0.;
  float fwd = .75 + .35 * abs(dot(N, L));
  vec3 ringLit = rc * fwd * 1.25 * (1. - .9 * inShadow) + rc * hex(0x3a57b0) * .25;
  if (zr <= zs || zs < -1e2) col = mix(col, ringLit, ra * (zs < -1e2 ? 1. : 0.));
  if (zs > -1e2) {
    vec3 n = vec3(uv, zs) / RP;
    float lat = asin(clamp(dot(n, N), -1., 1.));
    vec3 e1 = normalize(cross(N, vec3(0, 0, 1))), e2 = cross(N, e1);
    float lon = atan(dot(n, e1), dot(n, e2));
    vec3 q = vec3(cos(lat) * cos(lon), sin(lat), cos(lat) * sin(lon));
    float t = lat + .035 * (fbm(vec3(q.x * 3., lat * 9., q.z * 3.), 5) - .5) + .012 * (fbm(vec3(q.x * 9., lat * 30., q.z * 9.), 4) - .5);
    float band = vnoise(vec3(t * 9., 1.3, 0.)) * .6 + vnoise(vec3(t * 23., 4.1, 0.)) * .3 + vnoise(vec3(t * 55., 2.7, 0.)) * .1;
    vec3 pc = mix(hex(0xb98a4e), hex(0xf0dcae), smoothstep(.25, .7, band));
    pc = mix(pc, hex(0x8e6238), smoothstep(.34, .2, band) * .8);
    pc = mix(pc, hex(0xd9b98a), .25 * fbm(vec3(q.x * 6., lat * 40., q.z * 6.), 4));
    pc = mix(pc, hex(0x7f8a8c), smoothstep(1.05, 1.4, abs(lat)) * .6);
    float ndl = dot(n, L);
    float day = smoothstep(-.1, .75, ndl);
    // shadow of the rings on the planet
    float tt = -dot(n * RP, N) / dot(L, N);
    float sh = tt > 0. ? ringAlpha(length(n * RP + L * tt)) : 0.;
    vec3 lit = pc * (day * 1.35 * (1. - .78 * sh) + .02) * (.72 + .28 * n.z);
    lit += hex(0x3654b5) * .22 * (1. - day) * (.5 + .5 * pc);
    lit = mix(lit, hex(0xffe9c0) * day, pow(1. - n.z, 4.) * .35);
    float edge = smoothstep(RP, RP - 2.5 / iResolution.y, r);
    col = mix(col, lit, edge);
    if (zr > zs) col = mix(col, ringLit, ra);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
