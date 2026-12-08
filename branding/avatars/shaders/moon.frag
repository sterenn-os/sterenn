// The Moon as the Lunar Reconnaissance Orbiter mapped it: a waning gibbous
// Moon drawn by NASA's Scientific Visualization Studio (moon.jpg), turned
// so that its night side lies where the other worlds have theirs.
uniform sampler2D moon;
const float R = .70;
const float DISC = .985;   // radius of the Moon in moon.jpg, in half-widths
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // the sky sinks on the lit side and stays light behind the night side
  HOLD = vec3(-.4, .05, .8); TONE = -.4;
  vec3 col = deepSky(uv, .7);
  float r = length(uv);
  if (r < R) {
    vec3 n = vec3(uv, sqrt(R * R - r * r)) / R;
    vec2 t = rot(radians(38.)) * uv / R * DISC * .994;
    vec3 day = srgb(texture(moon, t * .5 + .5).rgb);
    // earthshine keeps the night side readable against the sky
    vec3 night = hex(0x3a5a78) * .07 * (.55 + .45 * n.z) * (.8 + .4 * fbm(n * 3., 4));
    col = mix(col, day * 1.22 + night, smoothstep(R, R - 2.5 / iResolution.y, r));
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
