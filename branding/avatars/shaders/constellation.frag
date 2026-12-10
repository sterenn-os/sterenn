// The Big Dipper in a night sky: its seven stars where they are, the first
// one orange as it is, joined by thin lines that stop short of them.
const vec2 ST[7] = vec2[7](vec2(11.37, 6.25), vec2(11.63, .88), vec2(4.27, -1.81), vec2(1.21, 1.53),
                           vec2(-4.25, .46), vec2(-8.49, -.57), vec2(-11.83, -6.19));
const float MAG[7] = float[7](1.8, 2.4, 2.4, 3.3, 1.8, 2.2, 1.9);
vec2 place(int i) { return rot(radians(-14.)) * ST[i] * .056 + vec2(.0, .02); }
float seg(vec2 p, vec2 a, vec2 b) {
  vec2 ab = b - a; float l = length(ab); ab /= l;
  float t = clamp(dot(p - a, ab), .065, l - .065);
  return length(p - a - ab * t);
}
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // a dark night far from any town
  vec3 col = mix(hex(0x0a1020), hex(0x020306), smoothstep(-1.2, 1., uv.y)) + starDust(uv) * .8;
  // a band of faint stars and dust across the sky
  float band = exp(-pow((uv.y - uv.x * .55 + .15 + .12 * (fbm(vec3(uv * 2., 3.), 4) - .5)) / .42, 2.));
  col += hex(0xd8dcef) * band * (.05 + .16 * fbm(vec3(uv * 5., 1.), 6));
  col += (starfield(uv, 15., .22, 7.) * .4 + starfield(uv + 2., 27., .25, 9.) * .25) * (.5 + band) * .55;
  float d = min(min(min(seg(uv, place(0), place(1)), seg(uv, place(1), place(2))), min(seg(uv, place(2), place(3)), seg(uv, place(3), place(0)))),
                min(min(seg(uv, place(3), place(4)), seg(uv, place(4), place(5))), seg(uv, place(5), place(6))));
  // lines thick enough to be seen on a small picture
  col += hex(0xbfefff) * smoothstep(.0105, .0045, d) * .7;
  for (int i = 0; i < 7; i++) {
    vec2 p = uv - place(i);
    float b = pow(2.512, 2.2 - MAG[i]), r = length(p);
    float core = exp(-r * r / (.00075 * b)), glow = exp(-r / (.032 * sqrt(b)));
    float spike = exp(-abs(p.x) / .003) * exp(-abs(p.y) / (.035 * b)) + exp(-abs(p.y) / .003) * exp(-abs(p.x) / (.035 * b));
    vec3 tint = i == 0 ? hex(0xffc98a) : hex(0xaee6ff);
    col += vec3(1., .98, .95) * core * 4. + tint * (glow * .55 + spike * .5) * b;
  }
  // the faint companion of the sixth star
  vec2 pal = uv - place(5) - rot(radians(-14.)) * vec2(-.13, .15) * .056;
  col += hex(0xcfeeff) * exp(-dot(pal, pal) / .000012) * 1.6;
  fragColor = finish(col, gl_FragCoord.xy);
}
