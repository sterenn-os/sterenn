// A barred spiral galaxy as the Hubble Space Telescope saw it (galaxy.jpg,
// NGC 1300, NASA and ESA): warm core, blue arms, lanes of dust, pink clouds
// where stars are born, laid over the sky.
uniform sampler2D galaxy;
// the picture's height over its width, where its core lies from its middle
const float SHAPE = 1169. / 2048.;
const vec2 CORE = vec2(-.0254, .0642);
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  vec3 col = deepSky(uv, .3) * .8;
  vec2 g = rot(radians(-16.)) * uv / 1.16;
  vec2 t = vec2(g.x, g.y / SHAPE) + CORE;
  // the picture fades out before its edges
  float inside = smoothstep(1., .88, abs(t.x)) * smoothstep(1., .8, abs(t.y));
  vec3 light_ = max(srgb(texture(galaxy, t * .5 + .5).rgb) - .006, 0.) * inside;
  // where the galaxy is thick the sky does not show through, even in its dust
  float thick = dot(srgb(textureLod(galaxy, t * .5 + .5, 5.).rgb), vec3(1. / 3.)) * inside;
  col = col * (1. - sat(thick * 7.)) + light_ * 2.1;
  fragColor = finish(col, gl_FragCoord.xy);
}
