// The Earth seen from above Europe and Africa: Natural Earth land, clouds,
// a thin blue atmosphere.
uniform sampler2D land;
const float R = .70;
float clouds(vec3 q) {
  float lat = asin(q.y);
  vec3 w = q + .30 * warp(q, 1.7) + .10 * warp(q, 5.1);
  float c = fbm(w * 4.6 + 4., 8) * .72 + ridged(w * 3.1 + 9., 5) * .34;
  float cover = .60 + .07 * cos(lat * 6.) + .04 * cos(lat * 2.);
  return smoothstep(cover, cover + .24, c);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  float r = length(uv);
  vec3 L = normalize(SUN);
  // glow of the air just outside the disc, on the lit side
  vec3 nl = vec3(uv / max(r, 1e-4), 0.);
  float dayl = sat(dot(nl, L) * 1.1 + .45);
  col += hex(0x6fb4ff) * exp(-max(r - R, 0.) / .028) * dayl * .9 * step(R, r);
  if (r < R) {
    vec3 n = vec3(uv, sqrt(R * R - r * r)) / R;
    mat3 M = rotY(radians(14.)) * rotX(radians(-27.)) * rotZ(radians(-12.));
    vec3 q = M * n, Lp = M * L;
    float lat = asin(clamp(q.y, -1., 1.)), lon = atan(q.x, q.z);
    float m = texture(land, vec2(lon / (2. * PI) + .5, lat / PI + .5)).r;
    float isLand = smoothstep(.44, .56, m);
    float deg = degrees(lat), alat = abs(deg), dlon = degrees(lon);
    float nz = fbm(q * 5., 6), nf = fbm(q * 22. + 3., 5);
    // land: forest, grass, sand, tundra, snow by latitude, broken up by noise
    float wet = exp(-pow((deg - 1.) / 9., 2.)) * smoothstep(.3, .55, nz + .12);
    float arid = exp(-pow((alat - 23.) / 9.5, 2.)) * smoothstep(.28, .5, nz + nf * .25 + .1);
    arid = max(arid, exp(-pow((deg - 24.) / 8.5, 2.)) * smoothstep(-22., -8., dlon) * smoothstep(64., 50., dlon));
    vec3 lc = mix(hex(0x6b8140), hex(0x23491f), sat(wet + smoothstep(44., 58., deg) * .7));
    lc = mix(lc, hex(0x87924f), smoothstep(.35, .7, nf) * .5);
    lc = mix(lc, mix(hex(0xd2ae72), hex(0xb48a55), nf), sat(arid * 1.25));
    lc = mix(lc, hex(0x7b7d62), smoothstep(60., 68., deg + (nz - .5) * 10.));
    float ice = smoothstep(69., 74., deg + (nz - .5) * 9.);
    ice = max(ice, smoothstep(59., 63., deg) * smoothstep(-64., -56., dlon) * smoothstep(-16., -24., dlon));
    ice = max(ice, smoothstep(-60., -64., deg));
    lc = mix(lc, hex(0xf2f5f8), ice);
    lc *= .82 + .36 * nf;
    // sea: deep blue, lighter near the coasts, pack ice near the pole
    vec3 sc = mix(hex(0x0a2c6b), hex(0x1c66b4), smoothstep(.04, .42, m) * .85 + (nz - .5) * .25);
    sc = mix(sc, hex(0xe8eff5), smoothstep(74., 80., deg + (nz - .5) * 12.));
    vec3 surf = mix(sc, lc, isLand);
    float cl = clouds(q);
    float sh = clouds(normalize(q + Lp * .03));
    float ndl = dot(n, L);
    float day = smoothstep(-.16, .5, ndl);
    surf *= 1. - .42 * sh * (1. - cl);
    vec3 h = normalize(L + vec3(0, 0, 1));
    float spec = pow(sat(dot(n, h)), 48.) * (1. - isLand) * (1. - cl) * .55;
    vec3 lit = surf * (day * 1.25 + .012) + vec3(1., .93, .8) * spec * day;
    vec3 cloudc = vec3(.96, .97, 1.) * (day * 1.3 + .015);
    lit = mix(lit, cloudc, cl * .93);
    // air: bluer and lighter towards the limb, warm at the terminator
    float rim = pow(1. - n.z, 2.6);
    lit = mix(lit, hex(0x6fb4ff) * (day * 1.2 + .02), rim * .78);
    lit += hex(0x2a6fd6) * .10 * day * (1. - n.z);
    
    // the night side keeps a little light so that the disc stays whole
    lit += hex(0x2c44a8) * .2 * (1. - day) * (.6 + .4 * cl + .3 * isLand);
    float edge = smoothstep(R, R - 2.5 / iResolution.y, r);
    col = mix(col, lit, edge);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
