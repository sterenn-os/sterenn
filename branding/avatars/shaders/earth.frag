// The Earth seen from above Europe and Africa as night comes from the east:
// NASA's Blue Marble (earth.jpg) under clouds and a thin blue atmosphere,
// the lights of the towns in the dark, the Moon (moon.jpg) far behind.
uniform sampler2D earth, moon;
const float R = .70;
const vec3 MOON = vec3(.615, .615, .072);   // where in the picture, how large
// Lights of the towns, thick where people live close together.
float towns(vec2 at) {
  float crowd = smoothstep(.4, .68, fbm(vec3(at * 7., 2.), 4));
  return (starfield(at * .5, 36., .8, 3.) + starfield(at * .5 + 3., 61., .85, 5.) * .7) * crowd;
}
float clouds(vec3 q) {
  float lat = asin(q.y);
  vec3 w = q + .30 * warp(q, 1.7) + .10 * warp(q, 5.1);
  float c = fbm(w * 4.6 + 4., 8) * .72 + ridged(w * 3.1 + 9., 5) * .34;
  float cover = .60 + .07 * cos(lat * 6.) + .04 * cos(lat * 2.);
  return smoothstep(cover, cover + .24, c);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the black of space, hardly a veil of gas: the blue is the Earth's alone
  vec3 col = deepSky(uv, .2) * .6;
  float r = length(uv);
  vec3 L = normalize(vec3(-.76, .36, .5));
  // glow of the air just outside the disc, on the lit side
  vec3 nl = vec3(uv / max(r, 1e-4), 0.);
  float dayl = sat(dot(nl, L) * 1.1 + .45);
  col += hex(0x6fb4ff) * (exp(-max(r - R, 0.) / .028) * .9 + exp(-max(r - R, 0.) / .1) * .3) * dayl * step(R, r);
  vec2 md = uv - MOON.xy;
  if (length(md) < MOON.z) {
    vec3 far = srgb(texture(moon, rot(radians(30.)) * md / MOON.z * .485 + .5).rgb);
    col = mix(col, far * 1.25, smoothstep(MOON.z, MOON.z - 3. / iResolution.y, length(md)));
  }
  if (r < R) {
    vec3 n = vec3(uv, sqrt(R * R - r * r)) / R;
    mat3 M = rotY(radians(14.)) * rotX(radians(-27.)) * rotZ(radians(-12.));
    vec3 q = M * n, Lp = M * L;
    float lat = asin(clamp(q.y, -1., 1.)), lon = atan(q.x, q.z);
    vec3 surf = srgb(texture(earth, vec2(lon / (2. * PI) + .5, lat / PI + .5)).rgb);
    // water is the part of the map where blue leads
    float isLand = 1. - smoothstep(.0, .22, (surf.b - surf.r) / (surf.b + surf.r + .004));
    surf = mix(vec3(dot(surf, vec3(.3, .6, .1))), surf, 1.15) * 1.5 + hex(0x0b3f8f) * .16 * (1. - isLand);
    float cl = clouds(q);
    float sh = clouds(normalize(q + Lp * .03));
    float ndl = dot(n, L);
    float day = smoothstep(-.16, .5, ndl);
    surf *= 1. - .42 * sh * (1. - cl);
    vec3 h = normalize(L + vec3(0, 0, 1));
    float spec = pow(sat(dot(n, h)), 48.) * (1. - isLand) * (1. - cl) * .55;
    vec3 lit = surf * (day * 1.25 + .012) + vec3(1., .93, .8) * spec * day;
    // the last light is warm on the clouds
    float dusk = smoothstep(-.14, .04, ndl) * smoothstep(.42, .04, ndl);
    vec3 cloudc = mix(vec3(.96, .97, 1.), vec3(1.25, .7, .45), dusk * .8) * (day * 1.3 + .015);
    lit = mix(lit, cloudc, cl * .93);
    // air: bluer and lighter towards the limb, warm at the terminator
    float rim = pow(1. - n.z, 2.6);
    lit = mix(lit, hex(0x6fb4ff) * (day * 1.2 + .02), rim * .78);
    lit += hex(0x2a6fd6) * .10 * day * (1. - n.z);
    // the night side keeps a little light so that the disc stays whole
    lit += hex(0x2c44a8) * .2 * (1. - day) * (.6 + .4 * cl + .3 * isLand);
    lit += hex(0xffb650) * towns(vec2(lon, lat)) * isLand * (1. - .8 * cl) * smoothstep(.1, -.12, ndl) * 2.2;
    float edge = smoothstep(R, R - 2.5 / iResolution.y, r);
    col = mix(col, lit, edge);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
