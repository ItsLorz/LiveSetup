// LiveSetup — « HOLO VIP » : pièce maîtresse, un anneau de chrome liquide. WebGL 2 sans bibliothèque :
// une grille déformée dans le vertex shader (normales calculées) et un MatCap chromatique procédural dans le
// fragment shader. Aucune texture, aucun fichier ; tout est rendu au GPU au départ de la page.
//
// start(canvas, api, { scale, spin }) → { draw(dt, t), stop(), info() }
// fallback() → SVG animé équivalent, quand WebGL 2 est indisponible.

const SEG_A = 260, SEG_B = 72;

const VERT = `#version 300 es
precision highp float;
in vec2 aUV;
uniform float uT, uSpin;
uniform vec2 uTilt;
centroid out vec3 vN, vP;
const float TAU = 6.28318530718;

vec3 form(vec2 uv) {
  float a = uv.x * TAU, b = uv.y * TAU;
  float R = 1.0 + 0.13 * sin(2.0 * a + uT * 0.31) + 0.09 * sin(3.0 * a - uT * 0.23 + 1.0);
  float r = 0.40 + 0.15 * sin(2.0 * a + 1.3 - uT * 0.27) + 0.09 * sin(3.0 * a + 0.4 + uT * 0.36) + 0.035 * sin(5.0 * a - uT * 0.5);
  // section elliptique qui se vrille d'un demi-tour : la matière semble couler le long de l'anneau
  float tw = a * 0.5 + 0.35 * sin(uT * 0.21);
  vec2 q = vec2(1.24 * r * cos(b), 0.74 * r * sin(b));
  q = mat2(cos(tw), sin(tw), -sin(tw), cos(tw)) * q;
  vec3 dir = vec3(cos(a), sin(a), 0.0);
  vec3 p = dir * (R + q.x) + vec3(0.0, 0.0, q.y + 0.24 * sin(2.0 * a + uT * 0.19));
  p += 0.055 * sin(p.yzx * 2.7 + vec3(uT * 0.33, -uT * 0.27, uT * 0.22));
  return p;
}
mat3 rx(float a) { float c = cos(a), s = sin(a); return mat3(1, 0, 0, 0, c, s, 0, -s, c); }
mat3 ry(float a) { float c = cos(a), s = sin(a); return mat3(c, 0, -s, 0, 1, 0, s, 0, c); }
mat3 rz(float a) { float c = cos(a), s = sin(a); return mat3(c, s, 0, -s, c, 0, 0, 0, 1); }

void main() {
  const float e = 0.0015;
  vec3 p = form(aUV);
  vec3 da = form(aUV + vec2(e, 0.0)) - form(aUV - vec2(e, 0.0));
  vec3 db = form(aUV + vec2(0.0, e)) - form(aUV - vec2(0.0, e));
  mat3 m = rx(uTilt.x) * ry(uTilt.y) * rz(uSpin);
  vN = m * normalize(cross(da, db));
  vP = m * p;
  float z = 5.6 - vP.z;                 // caméra à 5,6 unités, léger effet de perspective
  gl_Position = vec4(vP.xy * 3.02, (z - 5.6) * 0.4, z);
}`;

const FRAG = `#version 300 es
precision highp float;
centroid in vec3 vN, vP;
uniform float uT;
uniform vec3 uAcc, uAcc2;
out vec4 o;

vec3 ramp(float x, vec3 c1, vec3 c2) {
  // du creux sombre à l'éclat : encre, bleu nuit, couleur 2, couleur 1, magenta, pêche, crème
  vec3 k0 = vec3(0.012, 0.014, 0.035), k1 = vec3(0.03, 0.07, 0.24);
  vec3 k2 = c2, k3 = c1, k4 = vec3(0.94, 0.27, 0.66), k5 = vec3(1.0, 0.70, 0.42), k6 = vec3(1.0, 0.97, 0.90);
  vec3 c = mix(k0, k1, smoothstep(0.06, 0.24, x));
  c = mix(c, k2, smoothstep(0.24, 0.38, x));
  c = mix(c, k3, smoothstep(0.42, 0.55, x));
  c = mix(c, k4, smoothstep(0.56, 0.69, x));
  c = mix(c, k5, smoothstep(0.72, 0.83, x));
  return mix(c, k6, smoothstep(0.87, 0.97, x));
}

void main() {
  vec3 n = normalize(vN), v = normalize(vec3(0.0, 0.0, 5.6) - vP);
  float nv = dot(n, v);
  if (nv < 0.0) { n = -n; nv = -nv; }
  vec3 r = reflect(-v, n);
  // Studio imaginaire : bandes de lumière courbes, déformées par la réflexion elle-même (chrome liquide)
  vec2 q = r.xy + 0.30 * sin(r.yx * 2.6 + vec2(uT * 0.17, -uT * 0.13)) + 0.10 * sin(vP.yx * 3.1 + uT * 0.2);
  float w = 2.35 * q.y + 1.25 * sin(1.9 * q.x + 0.6 + uT * 0.09) + 0.75 * r.z;
  float band = 0.5 + 0.5 * sin(w * 1.75);
  float fine = 0.5 + 0.5 * sin(w * 4.1 + 2.6 * q.x + 1.0);
  float x = clamp(band * 0.86 + 0.16 * fine - 0.05, 0.0, 1.0);
  // les deux couleurs de la marque dominent sans remplacer tout le spectre
  vec3 c1 = mix(vec3(0.46, 0.20, 0.95), uAcc, 0.76), c2 = mix(vec3(0.05, 0.62, 0.95), uAcc2, 0.78);
  vec3 c = ramp(x, c1, c2);
  // film mince : la teinte glisse avec l'angle, surtout au bord
  float fr = pow(1.0 - nv, 2.6);
  vec3 film = 0.5 + 0.5 * cos(6.28318 * (nv * 1.35 + vec3(0.02, 0.36, 0.68) + r.y * 0.22));
  c = mix(c, c * 0.35 + film * 0.95, fr * 0.72);
  c *= smoothstep(-0.02, 0.24, nv) * 0.7 + 0.3; // liseré sombre : contour net, sans scintillement
  // sources étroites : l'éclat net qui fait « métal poli » et non « plastique »
  float key = smoothstep(0.935, 0.975, dot(r, normalize(vec3(-0.42, 0.74, 0.55))));
  float strip = smoothstep(0.06, 0.02, abs(r.x - 0.46 + 0.18 * sin(r.y * 2.4))) * smoothstep(-0.55, 0.1, r.y) * smoothstep(0.92, 0.6, r.y);
  c += vec3(1.0, 0.98, 0.95) * (key * 0.95 + strip * 0.5);
  // occlusion du trou et des plis
  float ao = smoothstep(0.30, 0.95, length(vP.xy)) * 0.45 + 0.55;
  c *= mix(ao, 1.0, smoothstep(-0.2, 0.5, vP.z));
  c = c * c * (3.0 - 2.0 * clamp(c, 0.0, 1.0)) * 0.35 + c * 0.68; // contraste
  o = vec4(clamp(c, 0.0, 1.0), 1.0);
}`;

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

export function start(canvas, api, opts = {}) {
  const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: true, depth: true, stencil: false, powerPreference: 'high-performance' });
  if (!gl) throw new Error('WebGL 2 indisponible');
  let prog = null, vao = null, vbo = null, ibo = null, count = 0, u = {}, scale = opts.scale || 1, lost = false;

  function shader(type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s) || 'shader');
    return s;
  }
  function build() {
    const vs = shader(gl.VERTEX_SHADER, VERT), fs = shader(gl.FRAGMENT_SHADER, FRAG);
    prog = gl.createProgram();
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.bindAttribLocation(prog, 0, 'aUV');
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(gl.getProgramInfoLog(prog) || 'programme');
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    u = {};
    for (const n of ['uT', 'uSpin', 'uTilt', 'uAcc', 'uAcc2']) u[n] = gl.getUniformLocation(prog, n);

    const uv = new Float32Array((SEG_A + 1) * (SEG_B + 1) * 2), idx = new Uint16Array(SEG_A * SEG_B * 6);
    let k = 0;
    for (let i = 0; i <= SEG_A; i++) for (let j = 0; j <= SEG_B; j++) { uv[k++] = i / SEG_A; uv[k++] = j / SEG_B; }
    k = 0;
    for (let i = 0; i < SEG_A; i++) for (let j = 0; j < SEG_B; j++) {
      const a = i * (SEG_B + 1) + j, b = a + SEG_B + 1;
      idx[k++] = a; idx[k++] = b; idx[k++] = a + 1; idx[k++] = a + 1; idx[k++] = b; idx[k++] = b + 1;
    }
    count = idx.length;
    vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    vbo = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
    gl.bufferData(gl.ARRAY_BUFFER, uv, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    ibo = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, ibo);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, idx, gl.STATIC_DRAW);
    gl.enable(gl.DEPTH_TEST);
    gl.clearColor(0, 0, 0, 0);
  }
  function resize() {
    const px = Math.max(16, Math.round((canvas.clientWidth || 600) * Math.min(window.devicePixelRatio || 1, 2) * scale));
    if (canvas.width !== px) canvas.width = canvas.height = px;
  }
  build();
  resize();

  // Résolution adaptative : si la machine ne tient pas ~50 i/s, 75 % puis 50 %. Jamais l'inverse.
  let acc = 0, frames = 0;
  function budget(dt) {
    acc += dt;
    if (++frames < 60) return;
    if (acc / frames > 0.0205 && scale > 0.5) { scale -= 0.25; resize(); }
    acc = 0;
    frames = 0;
  }
  const onLost = (e) => { e.preventDefault(); lost = true; document.body.classList.add('no-webgl'); };
  const onBack = () => {
    try { build(); resize(); lost = false; document.body.classList.remove('no-webgl'); } catch (e) { /* repli SVG conservé */ }
  };
  canvas.addEventListener('webglcontextlost', onLost);
  canvas.addEventListener('webglcontextrestored', onBack);
  addEventListener('resize', resize);

  return {
    draw(dt, t) {
      if (lost || !prog) return;
      if (dt) budget(dt);
      t += opts.phase || 0;
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.useProgram(prog);
      gl.bindVertexArray(vao);
      gl.uniform1f(u.uT, t);
      gl.uniform1f(u.uSpin, t * 0.085 * (opts.spin || 1));
      gl.uniform2f(u.uTilt, -0.34 + 0.16 * Math.sin(t * 0.17), 0.36 * Math.sin(t * 0.13 + 0.6));
      gl.uniform3fv(u.uAcc, rgb(api.theme.accent));
      gl.uniform3fv(u.uAcc2, rgb(api.theme.accent2));
      gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_SHORT, 0);
    },
    stop() {
      removeEventListener('resize', resize);
      canvas.removeEventListener('webglcontextlost', onLost);
      canvas.removeEventListener('webglcontextrestored', onBack);
      if (prog) gl.deleteProgram(prog);
      if (vbo) gl.deleteBuffer(vbo);
      if (ibo) gl.deleteBuffer(ibo);
      if (vao) gl.deleteVertexArray(vao);
      prog = vao = vbo = ibo = null;
      const ext = gl.getExtension('WEBGL_lose_context');
      if (ext) ext.loseContext();
      canvas.width = canvas.height = 1;
    },
    info: () => ({ scale, w: canvas.width, h: canvas.height, lost }),
  };
}

// Même silhouette en SVG : anneau organique, reflets en dégradés aux couleurs de la marque (theme.css).
export function fallback() {
  const ring = 'M300 34C402 22 498 78 541 172c37 82 28 171-15 246-46 79-131 130-226 138-101 9-196-31-240-117C22 364 14 265 49 185 92 89 195 46 300 34zM318 190c-59-8-117 21-133 76-17 60 14 117 73 135 62 19 131-6 151-67 21-66-23-135-91-144z';
  return `<svg class="form-svg" viewBox="0 0 600 600" aria-hidden="true"><defs>
    <clipPath id="ht-ring"><path clip-rule="evenodd" d="${ring}"/></clipPath>
    <filter id="ht-soft" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="13"/></filter>
    <filter id="ht-edge" x="-10%" y="-10%" width="120%" height="120%"><feGaussianBlur stdDeviation="5"/></filter>
  </defs><g clip-path="url(#ht-ring)"><rect class="f0" width="600" height="600"/>
    <g class="flow" filter="url(#ht-soft)"><path class="f2" d="M-20 210C120 60 300 10 470 60l60 60C360 70 170 130 40 300z"/><path class="f1" d="M30 330C60 480 200 590 380 560l130-60C370 540 200 500 130 360z"/><path class="f3" d="M430 110c110 90 140 230 60 350l-60 40c60-120 50-260-60-350z"/><path class="f4" d="M150 430c70 90 190 110 300 60l-20 50c-120 40-240 10-310-70z"/><path class="f5" d="M110 150c60-60 150-90 240-86l-10 24c-80 0-150 30-200 84z"/></g>
    <path class="rim" filter="url(#ht-edge)" fill-rule="evenodd" d="${ring}"/><path class="line" d="${ring}"/></g></svg>`;
}
