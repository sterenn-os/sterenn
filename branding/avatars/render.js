// Render an avatar's shader (shaders/lib.glsl, march.glsl when the picture
// has a scene to march, NAME.frag) to a square PNG with headless Chromium
// (WebGL 2, software rendering), tile by tile.
// Usage: node render.js NAME OUT.png [SIZE]  (default 2048)
// SHADER_DEFINES='#define MASK' in the environment sets options of a shader.
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');
const [name, out, size = '2048'] = process.argv.slice(2);
const S = +size;
const read = f => fs.readFileSync(path.join(__dirname, f), 'utf8');
const avatar = JSON.parse(read('avatars.json'))[name];
const hex = c => `hex(0x${c.slice(1)})`;
const frag = read(`shaders/${name}.frag`);
const src = [
  process.env.SHADER_DEFINES || '',
  `#define SKY_IN ${hex(avatar.sky[0])}`, `#define SKY_OUT ${hex(avatar.sky[1])}`, `#define SEED ${avatar.seed}.`,
  avatar.ground ? `#define GROUND ${hex(avatar.ground)}` : '',
  read('shaders/lib.glsl'), frag.includes('vec2 map(') ? read('shaders/march.glsl') : '', frag,
].join('\n');
const textures = Object.entries(avatar.textures || {}).map(([uniform, file]) =>
  ({ uniform, data: `data:image/${file.endsWith('.jpg') ? 'jpeg' : 'png'};base64,` + fs.readFileSync(path.join(__dirname, file)).toString('base64') }));
(async () => {
  const browser = await chromium.launch({ args: ['--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader'] });
  const page = await browser.newPage();
  page.on('console', m => { if (!m.text().includes('GPU stall')) console.log(m.text()); });
  const data = await page.evaluate(async ({ src, S, textures }) => {
    const c = document.createElement('canvas'); c.width = S; c.height = S;
    const gl = c.getContext('webgl2', { preserveDrawingBuffer: true, antialias: false });
    const sh = (t, s) => { const o = gl.createShader(t); gl.shaderSource(o, s); gl.compileShader(o);
      if (!gl.getShaderParameter(o, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(o)); return o; };
    const p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, '#version 300 es\nin vec2 a;void main(){gl_Position=vec4(a,0.,1.);}'));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, '#version 300 es\nprecision highp float;\nprecision highp sampler2D;\nuniform vec2 iResolution;\nout vec4 fragColor;\n' + src));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    gl.useProgram(p);
    const b = gl.createBuffer(); gl.bindBuffer(gl.ARRAY_BUFFER, b);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(p, 'a'); gl.enableVertexAttribArray(loc); gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    gl.uniform2f(gl.getUniformLocation(p, 'iResolution'), S, S);
    let unit = 0;
    for (const t of textures) {
      const img = new Image(); img.src = t.data; await img.decode();
      gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      gl.uniform1i(gl.getUniformLocation(p, t.uniform), unit++);
    }
    gl.enable(gl.SCISSOR_TEST); gl.viewport(0, 0, S, S);
    const T = 256;
    for (let y = 0; y < S; y += T) for (let x = 0; x < S; x += T) {
      gl.scissor(x, y, T, T); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.finish();
      await new Promise(r => setTimeout(r, 0));
    }
    return c.toDataURL('image/png');
  }, { src, S, textures });
  fs.writeFileSync(out, Buffer.from(data.split(',')[1], 'base64'));
  await browser.close();
})().catch(e => { console.error(e.message || e); process.exit(1); });
