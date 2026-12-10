// The great telescope of an observatory, seen from below: a massive white
// tube on an equatorial mount, its drum of a counterweight, under a pale
// dome of ribbed panels whose slit is open on the stars.
// A cylinder from a to b of radius r (Inigo Quilez, MIT).
float sdCyl(vec3 p, vec3 a, vec3 b, float r) {
  vec3 ba = b - a, pa = p - a;
  float baba = dot(ba, ba), paba = dot(pa, ba);
  float x = length(pa * baba - ba * paba) - r * baba, y = abs(paba - baba * .5) - baba * .5;
  float x2 = x * x, y2 = y * y * baba;
  float d = max(x, y) < 0. ? -min(x2, y2) : (x > 0. ? x2 : 0.) + (y > 0. ? y2 : 0.);
  return sign(d) * sqrt(abs(d)) / baba;
}
// The mount: where its axes cross, the tube's direction, the declination
// axis across it, the polar axis down to the pier.
const vec3 HEAD = vec3(0, .3, 0);
const vec3 TUBE = normalize(vec3(0, .961, -.276));
const vec3 DEC = normalize(cross(TUBE, vec3(0, 1, 0)));
const vec3 POLE = normalize(vec3(0, .71, 0) + cross(vec3(0, 1, 0), DEC) * .71);
const vec3 MID = HEAD + DEC * .75;   // where the tube sits on the declination axis
const float FLOOR = -2.4;
// The dome: its middle where it springs from the wall, its radius, the half
// width of its slit, open where the tube points.
const vec3 DOME = vec3(0, -.6, 0);
const float R = 6., SLIT = 1.1;
const vec3 OPEN = normalize(vec3(TUBE.x, 0, TUBE.z));
float DOMEON = 1.;
// Coordinates along the tube: x across, y along it, z on its upper side.
vec3 tubeSpace(vec3 p) { vec3 d = p - MID; return vec3(dot(d, DEC), dot(d, TUBE), dot(d, cross(DEC, TUBE))); }
vec2 scope(vec3 p) {
  vec3 t = tubeSpace(p);
  // the tube in eight flat sides, a round band where it rides on the axis,
  // the mirror cell below, a ring at the top
  vec2 a = abs(t.xz);
  float side = max(max(a.x, a.y), (a.x + a.y) * .7071) - .36;
  vec2 res = vec2(max(side, abs(t.y - 1.15) - 1.85) - .01, 1.);
  res = opU(res, vec2(sdRoundCyl(t, .17, .44, .02), 1.));
  res = opU(res, vec2(sdRoundCyl(t - vec3(0, -.85, 0), .16, .31, .02), 2.));
  res = opU(res, vec2(sdRoundCyl(t - vec3(0, -.69, 0), .025, .41, .01), 1.));
  res = opU(res, vec2(sdRoundCyl(t - vec3(0, 2.96, 0), .07, .41, .015), 1.));
  res = opU(res, vec2(sdCylinder(t - vec3(0, 2.98, 0), .06, .34), 3.));
  // a guide telescope along its side, a box of instruments on it
  res = opU(res, vec2(min(sdCyl(t, vec3(-.43, .4, .2), vec3(-.43, 2., .2), .065), sdRoundBox(t - vec3(-.12, .55, .39), vec3(.12, .1, .05), .015)), 1.));
  res = opU(res, vec2(sdCylinder(t - vec3(-.43, 2.01, .2), .01, .055), 3.));
  return res;
}
vec2 mount(vec3 p) {
  // the declination axis out to the drum of the counterweight
  float m = sdCyl(p, HEAD - DEC * 1.1, MID - DEC * .46, .2);
  m = min(m, sdCyl(p, HEAD - DEC * 1.68, HEAD - DEC * 1.08, .62) - .04);
  vec2 res = vec2(m, 4.);
  // the polar axis through the head, a collar, the pier under it
  vec3 low = HEAD - POLE * .8;
  m = sdCyl(p, HEAD + POLE * .28, low, .26) - .02;
  m = min(m, sdCyl(p, HEAD - POLE * .6, HEAD - POLE * .7, .38) - .02);
  m = min(m, sdCyl(p, vec3(low.x, FLOOR, low.z), low + vec3(0, .1, 0), .36) - .02);
  return opU(res, vec2(m, 5.));
}
// Inside of the dome and the wall under it, open where the slit is.
float dome(vec3 p) {
  vec3 q = p - DOME;
  float d = q.y > 0. ? abs(length(q) - R) - .08 : abs(length(q.xz) - R) - .08;
  vec3 side = cross(vec3(0, 1, 0), OPEN);
  float cut = min(SLIT - abs(dot(q, side)), min(q.y + .05, dot(q, OPEN) + 1.4));
  return max(d, cut);
}
vec2 map(vec3 p) {
  vec2 res = opU(scope(p), mount(p));
  res = opU(res, vec2(p.y - FLOOR, 9.));
  if (DOMEON > 0.) res = opU(res, vec2(dome(p), 8.));
  return res;
}
// The night through the slit: deep blue, sharp stars.
vec3 far(vec2 uv) {
  return mix(hex(0x1d3466), hex(0x050a1c), smoothstep(-.4, 1., uv.y)) + starDust(uv);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // warm lamps low in the dome on the front, the night of the slit on the edges
  LDIR = normalize(vec3(-.5, .4, .77));
  KEYC = vec3(1., .88, .74) * 1.5;
  RIMC = hex(0x8fb0ff);
  vec3 col = far(uv);
  // the camera stands low in front of the telescope and looks up at it
  vec3 at = HEAD + vec3(-.262, .9, 0), ro = vec3(2.2, -.2, 3.81), fw = normalize(at - ro);
  vec3 side = normalize(cross(fw, vec3(0, 1, 0))), up = cross(side, fw);
  vec3 rd = normalize(uv.x * side + uv.y * up + 1.3 * fw);
  vec2 hit = march(ro, rd);
  MEASURE(hit.y > 0. && hit.y < 8.)
  if (hit.y > 0.) {
    vec3 p = ro + rd * hit.x, n = normalAt(p), v = -rd;
    DOMEON = 0.;
    Mat m = Mat(vec3(.8), .5, 0., vec3(0));
    if (hit.y == 1.) {
      // white paint, the joints of the tube's panels in thin dark lines
      float y = tubeSpace(p).y, joint = smoothstep(.012, .004, abs(fract(y / .78 + .3) - .5) * .78) * step(.3, y) * step(y, 2.85);
      m = Mat(hex(0xe8e4da) * (1. - .55 * joint), .45, 0., vec3(0));
    }
    else if (hit.y == 2.) m = Mat(hex(0x6c7078), .4, .5, vec3(0));
    else if (hit.y == 4.) m = Mat(hex(0xdcd8ce), .5, 0., vec3(0));
    else if (hit.y == 5.) m = Mat(hex(0x9c988f), .55, 0., vec3(0));
    else if (hit.y == 8.) {
      // the dome: pale panels between steel ribs and rings, lit evenly from
      // below; the wall under it plainer
      vec3 q = p - DOME;
      float az = atan(q.x, q.z) / (2. * PI) * 40., el = atan(q.y, length(q.xz)) * 9.;
      float rib = smoothstep(.43, .47, abs(fract(az) - .5)), ring = smoothstep(.42, .47, abs(fract(el) - .5));
      float panel = hash12(floor(vec2(az, el)));
      vec3 c = hex(0xcdc7bb) * (.9 + .1 * panel) * (1. - .25 * smoothstep(.3, .45, max(abs(fract(az) - .5), abs(fract(el) - .5))));
      c = mix(c, hex(0x8a8e92), max(rib, ring) * step(0., q.y));
      if (q.y < 0.) c = hex(0xb8b2a6) * (1. - .3 * smoothstep(.02, .0, abs(q.y + .5)));
      m = Mat(c * .45, .75, 0., c * .12 * (1. - .4 * smoothstep(0., R, q.y)));
    }
    else if (hit.y == 9.) m = Mat(hex(0x5a5650), .7, 0., vec3(0));
    if (hit.y >= 8.) RIMC *= .1;
    col = light(p, n, v, m);
    if (hit.y == 3.) {
      // the dark of the open tube
      col = hex(0x0a0d14) + envMap(reflect(rd, n)) * .1;
    }
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
