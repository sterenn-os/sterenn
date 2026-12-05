// Ray marching of a scene given by map(): distance and material number
// (9 is the ground a subject stands on).
vec2 map(vec3 p);
// With MASK defined, a picture shows its subject in white on black instead:
// build.py measures there that the subject sits in the middle.
#ifdef MASK
#define MEASURE(subject) fragColor = vec4(vec3((subject) ? 1. : 0.), 1.); return;
#else
#define MEASURE(subject)
#endif
// Light of the sky on the subject.
#define AMBIENT (SKY_IN * .35)
// Light from below, on matte and on shiny parts: the blue of a planet, or
// the ground of a picture that has one (GROUND, from avatars.json).
#ifdef GROUND
#define BOUNCE GROUND
#define BELOW GROUND
#else
#define BOUNCE hex(0x3f7fe0)
#define BELOW hex(0x4f9dff)
#endif
vec2 march(vec3 ro, vec3 rd) {
  float t = 0., m = -1.;
  for (int i = 0; i < 160; i++) {
    vec2 h = map(ro + rd * t);
    if (h.x < .0006 * t) { m = h.y; break; }
    t += h.x * .8;
    if (t > 14.) break;
  }
  return vec2(t, m);
}
vec3 normalAt(vec3 p) {
  const vec2 e = vec2(.0007, -.0007);
  return normalize(e.xyy * map(p + e.xyy).x + e.yyx * map(p + e.yyx).x + e.yxy * map(p + e.yxy).x + e.xxx * map(p + e.xxx).x);
}
float shadow(vec3 ro, vec3 rd, float k) {
  float res = 1., t = .02;
  for (int i = 0; i < 48; i++) {
    float h = map(ro + rd * t).x;
    res = min(res, k * h / t);
    t += clamp(h, .01, .25);
    if (res < .004 || t > 6.) break;
  }
  return smoothstep(0., 1., sat(res));
}
float occlusion(vec3 p, vec3 n) {
  float o = 0., s = 1.;
  for (int i = 1; i <= 5; i++) { float h = .035 * float(i); o += (h - map(p + n * h).x) * s; s *= .7; }
  return sat(1. - 2.2 * o);
}
// The key light, where it comes from and its color, and the light that
// edges the subject from behind: a picture may set its own in main().
vec3 LDIR = normalize(SUN);
vec3 KEYC = vec3(1., .96, .9) * 1.6;
vec3 RIMC = vec3(-1.);   // the sky's own color until a picture sets one
// What shiny parts mirror: dark space, the Sun on the upper left, the blue
// of a planet below.
vec3 envMap(vec3 rd) {
  vec3 sky = AMBIENT;
  vec3 L = LDIR;
  float up = rd.y * .5 + .5;
  vec3 c = mix(sky * 1.2 + .02, vec3(.42, .47, .58), smoothstep(.5, 1., up));
  c = mix(c, BELOW * .45 + sky * .8, smoothstep(.4, .05, up) * .7);
  c += KEYC / 1.6 * (smoothstep(.985, .999, dot(rd, L)) * 12. + pow(sat(dot(rd, L)), 10.) * 1.3 + pow(sat(dot(rd, L)), 2.5) * .5);
  c += vec3(.9, .95, 1.) * pow(sat(dot(rd, normalize(vec3(.8, .25, .35)))), 6.) * .6;
  return c;
}
struct Mat { vec3 alb; float rough; float metal; vec3 emit; };
// Light of a surface point: key light with shadow, sky and ground light,
// mirror of the surroundings, a cool edge light from the right.
vec3 light(vec3 p, vec3 n, vec3 v, Mat m) {
  vec3 sky = AMBIENT;
  vec3 L = LDIR;
  float ndl = dot(n, L), ndv = sat(dot(n, v));
  float sh = ndl > 0. ? shadow(p + n * .004, L, 9.) : 0.;
  float ao = occlusion(p, n);
  vec3 key = KEYC;
  vec3 dif = m.alb * (1. - m.metal) * (sat(ndl) * sh * key
    + (sky * .95 + .09) * (.5 + .5 * n.y) * ao
    + BOUNCE * .30 * (.5 - .5 * n.y) * ao
    + vec3(.7, .8, 1.) * .22 * sat(dot(n, normalize(vec3(.8, .1, .5)))) * ao);
  vec3 f0 = mix(vec3(.04), m.alb, m.metal);
  vec3 h = normalize(L + v);
  float a = max(m.rough * m.rough, .003);
  float ndh = sat(dot(n, h));
  float d = a * a / (PI * pow(ndh * ndh * (a * a - 1.) + 1., 2.));
  vec3 fres = f0 + (1. - f0) * pow(1. - ndv, 5.);
  vec3 spec = fres * min(d, 60.) * sat(ndl) * sh * key * .25;
  vec3 r = reflect(-v, n);
  vec3 refl = envMap(r) * fres * (1. - m.rough * .85) * mix(.6, 1., ao);
  vec3 rim = (RIMC.x < 0. ? mix(vec3(.75, .86, 1.), SKY_IN * 2.4 + .2, .55) : RIMC) * pow(1. - ndv, 3.2) * sat(dot(n, normalize(vec3(.7, .3, -.4))) + .45) * .85 * (1. - m.metal * .5);
  return dif + spec + refl + rim * (.4 + m.alb) + m.emit;
}
