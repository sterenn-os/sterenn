// The Moon's near side: its seas where they are, craters, the rays of Tycho.
const float R = .70;
vec3 ll(float lat, float lon) { lat = radians(lat); lon = radians(lon); return vec3(cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon)); }
// A sea: 1 inside, 0 outside, around (lat, lon), r degrees wide, sx stretches it east-west.
float sea(vec3 q, float lat, float lon, float r, float sx) {
  vec3 c = ll(lat, lon);
  vec3 e = normalize(cross(vec3(0, 1, 0), c)), nn = cross(c, e);
  vec2 d = vec2(dot(q, e) / sx, dot(q, nn)) / radians(r);
  return smoothstep(1.3, .6, length(d)) * step(0., dot(q, c));
}
float seas(vec3 q) {
  vec3 w = normalize(q + .13 * warp(q, 2.6) + .05 * warp(q, 7.) + .02 * warp(q, 19.));
  float s = 0.;
  s = max(s, sea(w, 33., -16., 18., 1.15));   // Imbrium
  s = max(s, sea(w, 27., 18., 11.5, 1.));     // Serenitatis
  s = max(s, sea(w, 8., 31., 13., 1.15));     // Tranquillitatis
  s = max(s, sea(w, 17., 59., 8., .8));       // Crisium
  s = max(s, sea(w, -6., 51., 11., .75));     // Fecunditatis
  s = max(s, sea(w, -15., 35., 6., 1.));      // Nectaris
  s = max(s, sea(w, -21., -16., 12., 1.2));   // Nubium
  s = max(s, sea(w, -24., -39., 7., 1.));     // Humorum
  s = max(s, sea(w, 20., -55., 20., .8));     // Procellarum
  s = max(s, sea(w, 0., -45., 16., .8));
  s = max(s, sea(w, 7., -28., 9., 1.2));      // Insularum
  s = max(s, sea(w, -10., -23., 7., 1.));     // Cognitum
  s = max(s, sea(w, 56., 0., 5., 6.));        // Frigoris
  s = max(s, sea(w, 13., 4., 4.5, 1.2));      // Vaporum
  s = max(s, sea(w, 46., -30., 7., 1.6));     // Sinus Iridum side
  return smoothstep(.25, .8, s);
}
// Craters of one size: height (in radii of the Moon) at q.
float craters(vec3 q, float f, float seed) {
  vec3 g = floor(q * f);
  float h = 0.;
  for (int i = -1; i <= 1; i++) for (int j = -1; j <= 1; j++) for (int k = -1; k <= 1; k++) {
    vec3 o = g + vec3(i, j, k), rnd = hash33(o + seed);
    vec3 c = (o + rnd) / f;
    if (abs(length(c) - 1.) > .5 / f || hash13(o + seed + 9.) > .55) continue;
    c = normalize(c);
    float rad = (.10 + .36 * pow(hash13(o + seed + 5.), 2.)) / f;
    float d = length(q - c) / rad;
    if (d > 1.6) continue;
    float bowl = (d * d - 1.) * smoothstep(1.05, .8, d);
    float rimw = exp(-pow((d - 1.02) / .2, 2.));
    h += (bowl * .55 + rimw * .32) * rad;
  }
  return h;
}
float relief(vec3 q) {
  float smooth_ = 1. - .75 * seas(q);
  return (craters(q, 6., 1.) * .8 + craters(q, 11., 2.) + craters(q, 21., 3.) + craters(q, 39., 4.) * .9) * smooth_
    + (fbm(q * 12., 5) - .5) * .010 * smooth_;
}
// A bright crater with rays around (lat, lon).
float rays(vec3 q, float lat, float lon, float reach, float n) {
  vec3 c = ll(lat, lon);
  vec3 e = normalize(cross(vec3(0, 1, 0), c)), nn = cross(c, e);
  vec2 d = vec2(dot(q, e), dot(q, nn));
  float r = length(d) / radians(reach), a = atan(d.y, d.x);
  float streak = pow(vnoise(vec3(cos(a) * n, sin(a) * n, lat)), 4.) * 2.4 + pow(vnoise(vec3(cos(a) * n * 2.3, sin(a) * n * 2.3, lon)), 5.) * 1.6;
  streak *= .6 + .8 * vnoise(vec3(d * 40., 1.));
  return (smoothstep(.06, .025, r) * 1.6 + streak * exp(-r * 3.4) * smoothstep(.02, .09, r)) * smoothstep(-.05, .2, dot(q, c));
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = backdrop(uv);
  float r = length(uv);
  vec3 L = normalize(SUN + vec3(.12, -.08, .35));
  if (r < R) {
    vec3 n = vec3(uv, sqrt(R * R - r * r)) / R;
    mat3 M = rotX(radians(-5.)) * rotZ(radians(-8.));
    vec3 q = M * n;
    // bumps from the craters
    float e = .002;
    float h0 = relief(q);
    vec3 g = vec3(relief(normalize(q + vec3(e, 0, 0))), relief(normalize(q + vec3(0, e, 0))), relief(normalize(q + vec3(0, 0, e)))) - h0;
    g = (g - q * dot(g, q)) / e;
    vec3 qn = normalize(q - g * .8);
    vec3 nb = transpose(M) * qn;
    float s = seas(q);
    float nz = fbm(q * 4., 6), nf = fbm(q * 19. + 2., 5);
    vec3 high = hex(0xc2beb4), low = hex(0x55555c);
    vec3 alb; alb = mix(high, low, s * (.72 + .36 * fbm(q * 7. + 5., 5)));
    alb *= .78 + .4 * nz * (1. - s * .4) + (nf - .5) * .18;
    alb += vec3(1., .98, .94) * .22 * rays(q, -43., -11., 50., 2.2);    // Tycho
    alb += vec3(1., .98, .94) * .2 * rays(q, 10., -20., 16., 1.8);    // Copernicus
    alb += vec3(1., .98, .94) * .18 * rays(q, 8., -38., 10., 1.6);      // Kepler
    alb += vec3(1., .98, .94) * .2 * rays(q, 24., -47., 7., 1.5);     // Aristarchus
    alb = mix(alb, low * .75, smoothstep(.035, .02, acos(clamp(dot(q, ll(51., -9.)), -1., 1.))));   // Plato
    alb = mix(alb, low * .75, smoothstep(.05, .03, acos(clamp(dot(q, ll(-5., -68.)), -1., 1.))));   // Grimaldi
    alb -= sat(-h0 * 30.) * .06;
    float ndl = dot(nb, L), ndl0 = dot(n, L);
    // the Moon has no air: a hard, flat light, hardly darker towards the limb
    float lam = sat(ndl) * smoothstep(-.02, .12, ndl0);
    float flat_ = mix(lam, sqrt(lam), .45);
    vec3 lit = alb * flat_ * 1.32 * (.8 + .2 * n.z);
    lit += alb * hex(0x3a5a78) * .55 * (1. - smoothstep(-.1, .3, ndl0));   // earthshine keeps the dark side readable
    float edge = smoothstep(R, R - 2.5 / iResolution.y, r);
    col = mix(col, lit, edge);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
