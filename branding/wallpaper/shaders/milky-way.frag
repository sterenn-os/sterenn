// The Milky Way above a planet: the gentle curve of a deep indigo world along
// the bottom of the frame, its thin atmosphere glowing where its star is
// about to rise, under a soft band of stars and gas.
void main() {
  vec2 frag = gl_FragCoord.xy, res = iResolution, p = (frag - .5 * res) / res.y;
  float px = 1. / res.y;
  vec3 col = skyBase(p) * .9;
  // the Milky Way, rising from the horizon to the upper right
  vec2 q = rot(radians(-62.)) * (p - vec2(-.02, -.1));
  float wob = (fbm2(vec2(q.x * 1.1, 5.), 4) - .5) * .22;
  float y = q.y - wob;
  float band = exp(-y * y / .016) * (.55 + .45 * fbm2(q * 2. + 9., 5));
  float gas = fbm(vec3(q * 4., 2.4), 6);
  float wisp = ridged(vec3(q * vec2(3., 7.) + 5., 1.), 6);
  vec3 glow = mix(DEEP, mix(BRAND, ICE, .25), .4 + .6 * gas) * band * pow(gas, 1.6) * (.6 + .8 * wisp);
  float dust = smoothstep(.45, .75, fbm(vec3(q * vec2(3., 9.) + vec2(0., wob * 4.), 7.), 6)) * exp(-pow((y + .012) / .06, 2.));
  glow *= mix(vec3(1.), MW_TINT, exp(-y * y / .007));   // its heart tinted (milky-way.palette.glsl)
  col += glow * (1. - .8 * dust) * .9;
  col += nightSky(frag + res.y * vec2(5.7, 4.3), 1. + 6. * band);
  // the planet: a huge sphere whose top just shows above the bottom edge
  vec2 c = vec2(.12, -3.82);
  float R = 3.5;
  vec2 d = p - c;
  float r = length(d), h = r - R;            // height above the surface
  float body = smoothstep(px, -px, h);
  // where the star will rise: on the limb, right of centre
  float a = atan(d.x, d.y);
  float dawn = exp(-pow((a - .12) / .11, 2.));
  float side = .35 + .65 * smoothstep(-.35, .14, a);
  // atmosphere: a thin bright line and a soft blue glow above it
  float hp = max(h, 0.);
  vec3 air = mix(BRAND, CYAN, .3) * exp(-hp / .016) * (.4 + 1.2 * dawn) * side;
  air += mix(VIOLET, BRAND, .6) * exp(-hp / .09) * .2 * side;
  air += ICE * exp(-abs(h) / .0014) * (.3 + 1.5 * dawn) * side;
  // the star just below the limb: a small flare spreading along it
  float sun = exp(-length(vec2((a - .12) * R * .9, h * 2.5)) / .018);
  air += mix(HAZE, WARM, .3) * sun * 1.3;
  col = mix(col, vec3(0.), body) + air * (1. - body);
  // the surface: night blue, clouds foreshortened towards the limb, lit
  // only along the edge, most near the dawn
  float depth = sqrt(max(-h, 0.) * 2. * R);
  vec2 uv = vec2(a * R * 2.2, depth * 3.);
  float cloud = fbm2(uv * 2.2 + 3., 5);
  float swirl = ridged(vec3(uv * vec2(1.4, 3.), 2.), 4);
  vec3 sc = mix(ABYSS, DEEP, .3 + .45 * cloud + .2 * swirl) * (.42 + .25 * cloud);
  float edge = exp(-max(-h, 0.) / .025);
  sc += mix(BRAND, SKY, .3) * edge * (.18 + .9 * dawn) * side * (.5 + .7 * cloud);
  sc += mix(BRAND, ICE, .5) * sun * .5;
  col += sc * body;
  fragColor = finish(col, frag);
}
