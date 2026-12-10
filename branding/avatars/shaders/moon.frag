// The Moon as the Lunar Reconnaissance Orbiter mapped it: a waning gibbous
// Moon drawn by NASA's Scientific Visualization Studio (moon.jpg), turned
// so that its night side lies where the other worlds have theirs, in a
// clear night sky.
uniform sampler2D moon;
const float R = .70;
const float DISC = .985;   // radius of the Moon in moon.jpg, in half-widths
void main() {
  vec2 uv = (gl_FragCoord.xy * 2. - iResolution) / iResolution.y;
  // a clear night lit by the Moon: its light spread around it hides most
  // stars, and its night side the ones behind it
  float r = length(uv);
  vec3 col = mix(SKY_IN, SKY_OUT, smoothstep(-1.1, .9, uv.y)) + hex(0x6f8fc4) * .16 * exp(-max(r - R, 0.) / .2);
  col += fewStars(uv) * smoothstep(R, R + .04, r) * smoothstep(.75, 1.1, r);
  if (r < R) {
    vec3 n = vec3(uv, sqrt(R * R - r * r)) / R;
    vec2 t = rot(radians(38.)) * uv / R * DISC * .994;
    vec3 day = srgb(texture(moon, t * .5 + .5).rgb);
    // the last light along the terminator falls off quickly, as on the real Moon
    day *= smoothstep(.004, .05, dot(day, vec3(1. / 3.)));
    col += day * 1.22 * smoothstep(R, R - 2.5 / iResolution.y, r);
  }
  fragColor = finish(col, gl_FragCoord.xy);
}
