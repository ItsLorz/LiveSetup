// LiveSetup — « Éclipse » : ciel en temps réel. Un seul shader WebGL 2, aucune bibliothèque, aucune
// texture : photosphère, lune, couronne à filaments, protubérances, anneau de diamant, étoiles.
// Rien à libérer d'autre qu'un programme et un contexte (rendus au départ de la page).
//
// start(canvas, api) → { draw(etat), stop() } ; `etat` est calculé par theme.js :
//   sun [x, y] · r · moon [x, y] · glow (échelle de la couronne) en px CSS, origine en haut à gauche ;
//   k 0..1 (totalité) · t (s).

const VERT = `#version 300 es
void main() {
  vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

const FRAG = `#version 300 es
precision highp float;
uniform vec2 uRes;
uniform vec2 uSun, uMoon;
uniform float uR, uGlow, uK, uT, uU;
uniform vec3 uAcc, uAcc2, uBg;
out vec4 o;

float hash(vec3 p) { p = fract(p * vec3(0.1031, 0.1030, 0.0973)); p += dot(p, p.yxz + 33.33); return fract((p.x + p.y) * p.z); }
float noise(vec3 p) {
  vec3 i = floor(p), f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  return mix(mix(mix(hash(i), hash(i + vec3(1, 0, 0)), f.x), mix(hash(i + vec3(0, 1, 0)), hash(i + vec3(1, 1, 0)), f.x), f.y),
             mix(mix(hash(i + vec3(0, 0, 1)), hash(i + vec3(1, 0, 1)), f.x), mix(hash(i + vec3(0, 1, 1)), hash(i + vec3(1, 1, 1)), f.x), f.y), f.z);
}

void main() {
  vec2 px = vec2(gl_FragCoord.x, uRes.y - gl_FragCoord.y);
  vec2 ds = px - uSun, dm = px - uMoon;
  float rs = length(ds), rm = length(dm);
  vec2 dir = ds / max(rs, 1.0);
  float rMoon = uR * 1.025;
  float aa = 1.2;
  float sun = 1.0 - smoothstep(uR - aa, uR + aa, rs);
  float moon = 1.0 - smoothstep(rMoon - aa, rMoon + aa, rm);

  // ── Ciel : fond de la marque, crépuscule à l'horizon pendant la totalité ──
  float y = px.y / uRes.y;
  vec3 col = uBg * mix(1.25, 0.55, y * y) * mix(1.0, 0.7, uK);
  col += uAcc * 0.055 * uK * smoothstep(0.62, 1.05, y);

  // ── Étoiles : une par case au plus, scintillement lent ──
  float cell = 64.0 * uU;
  vec2 id = floor(px / cell), q = fract(px / cell) - 0.5;
  float h = hash(vec3(id, 3.0));
  vec2 off = vec2(hash(vec3(id, 7.0)), hash(vec3(id, 11.0))) - 0.5;
  float star = exp(-dot(q - off * 0.8, q - off * 0.8) * 5200.0 / (0.6 + 2.4 * h * h)) * step(0.62, h);
  star *= 0.55 + 0.45 * sin(uT * (0.5 + h) + h * 90.0);
  col += vec3(0.85, 0.92, 1.0) * star * mix(0.18, 0.85, uK) * smoothstep(0.4, 2.6, (rs - uR) / uGlow);

  // ── Couronne : distance au limbe en unités de halo, filaments selon l'angle ──
  float x = max(rs - uR, 0.0) / uGlow;
  float f = uR / uGlow;                      // même finesse de filaments quel que soit le rayon
  float poles = 1.0 + 0.34 * abs(dot(dir, vec2(0.34, 0.94)));
  float xs = x * poles;
  float slow = uT * 0.028;
  float n1 = noise(vec3(dir * 2.1 * f, xs * 0.30 - slow));
  float n2 = noise(vec3(dir * 5.3 * f + 9.0, xs * 0.45 - slow * 1.7));
  float n3 = noise(vec3(dir * 15.0 * f + 21.0, xs * 0.22 + slow));
  float stream = pow(0.52 * n1 + 0.33 * n2 + 0.15 * n3, 2.6) * 5.2;
  float breath = 1.0 + 0.05 * sin(uT * 0.6);
  float outer = exp(-xs * 2.3 / breath) * (0.10 + 1.25 * stream);
  float inner = exp(-x * 11.0) * (0.85 + 0.5 * n2);
  float far = 0.05 / (1.0 + xs * xs * 1.6);
  float vis = mix(0.34, 1.0, uK);
  vec3 warm = mix(vec3(1.0), uAcc, 0.35);
  vec3 cor = warm * inner * 1.15
    + mix(uAcc, mix(uAcc, uAcc2, 0.8), smoothstep(0.35, 1.7, xs)) * outer * 1.35
    + mix(uAcc, uAcc2, 0.5) * far;
  col += cor * vis;

  // ── Protubérances : langues brèves au ras du limbe ──
  float pr = pow(noise(vec3(dir * 6.5 * f + 40.0, uT * 0.05)), 5.0) * 5.0;
  col += mix(uAcc, vec3(1.0, 0.45, 0.5), 0.25) * pr * exp(-x * 26.0) * (0.4 + 0.6 * uK) * 1.5;

  // ── Photosphère, puis la lune par-dessus tout ──
  float mu = sqrt(max(0.0, 1.0 - (rs * rs) / (uR * uR)));
  vec3 photo = mix(uAcc * 1.5 + 0.25, vec3(2.6, 2.45, 2.2), pow(mu, 0.55));
  col = mix(col, photo, sun);

  float mare = noise(vec3(dm / rMoon * 2.6 + 4.0, 1.0)) * 0.6 + noise(vec3(dm / rMoon * 7.0, 2.0)) * 0.4;
  float rim = smoothstep(rMoon * 0.80, rMoon, rm);
  vec3 body = uBg * 0.16 + uAcc2 * (0.012 + 0.020 * mare) + uAcc2 * rim * rim * 0.05 * (1.0 - uK);
  col = mix(col, body, moon);

  // ── Lumière directe : éblouissement du croissant, puis anneau de diamant ──
  vec2 ax = uSun - uMoon;
  float d = length(ax) / uR;
  float open = clamp(d / 2.0, 0.0, 1.0);     // part du soleil dégagée (approchée)
  vec2 lit = uSun + (d > 0.0001 ? normalize(ax) : vec2(-0.7, 0.7)) * uR;
  vec2 dl = px - lit;
  float ld = length(dl) / uGlow;
  float bead = smoothstep(0.0, 0.035, d) * (1.0 - smoothstep(0.05, 0.42, d));
  float glare = open * 0.85;
  vec3 hot = mix(vec3(1.0, 0.98, 0.95), uAcc, 0.18);
  col += hot * glare * exp(-length(px - mix(uSun, lit, 0.6)) / uGlow * 1.9) * (1.0 - moon * 0.92);
  col += hot * bead * (0.020 / (ld * ld + 0.0035) + 0.55 * exp(-ld * 3.2));
  float streak = exp(-abs(dl.y) / (uGlow * 0.012)) * exp(-abs(dl.x) / (uGlow * 0.75));
  col += mix(uAcc2, vec3(1.0), 0.45) * streak * (bead * 0.9 + open * 0.10);

  // ── Rendu final : courbe douce, vignette, tramage anti-bandes ──
  vec2 v = px / uRes - 0.5;
  col *= 1.0 - 0.42 * dot(v, v);
  col = 1.0 - exp(-col * 1.25);
  col += (hash(vec3(px, fract(uT) * 61.0)) - 0.5) / 255.0;
  o = vec4(col, 1.0);
}`;

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

export function start(canvas, api) {
  const opts = { alpha: false, antialias: false, depth: false, stencil: false, powerPreference: 'high-performance', preserveDrawingBuffer: false };
  const gl = canvas.getContext('webgl2', opts);
  if (!gl) throw new Error('WebGL 2 indisponible');
  let prog = null, vao = null, u = {}, scale = 1, w = 0, h = 0;

  function compile(type, src) {
    const s = gl.createShader(type);
    gl.shaderSource(s, src);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s) || 'shader');
    return s;
  }
  function build() {
    const vs = compile(gl.VERTEX_SHADER, VERT), fs = compile(gl.FRAGMENT_SHADER, FRAG);
    prog = gl.createProgram();
    gl.attachShader(prog, vs);
    gl.attachShader(prog, fs);
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(gl.getProgramInfoLog(prog) || 'programme');
    gl.deleteShader(vs);
    gl.deleteShader(fs);
    vao = gl.createVertexArray();
    u = {};
    for (const n of ['uRes', 'uSun', 'uMoon', 'uR', 'uGlow', 'uK', 'uT', 'uU', 'uAcc', 'uAcc2', 'uBg']) u[n] = gl.getUniformLocation(prog, n);
  }
  function resize() {
    w = innerWidth;
    h = innerHeight;
    canvas.width = Math.max(1, Math.round(w * scale));
    canvas.height = Math.max(1, Math.round(h * scale));
  }
  build();
  resize();

  // Résolution adaptative : si la machine ne tient pas ~50 i/s, le ciel (doux par nature) passe à
  // 75 % puis 50 %. Jamais l'inverse, pour ne pas osciller.
  let acc = 0, n = 0;
  function budget(dt) {
    acc += dt;
    if (++n < 45) return;
    if (acc / n > 0.0205 && scale > 0.5) {
      scale -= 0.25;
      resize();
    }
    acc = 0;
    n = 0;
  }

  let lost = false;
  const onLost = (e) => { e.preventDefault(); lost = true; document.body.classList.add('no-webgl'); };
  const onBack = () => {
    try { build(); resize(); lost = false; document.body.classList.remove('no-webgl'); } catch (e) { /* repli CSS conservé */ }
  };
  canvas.addEventListener('webglcontextlost', onLost);
  canvas.addEventListener('webglcontextrestored', onBack);
  addEventListener('resize', resize);

  return {
    draw(s, dt) {
      if (lost || !prog) return;
      if (dt) budget(dt);
      const k = scale;
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.useProgram(prog);
      gl.bindVertexArray(vao);
      gl.uniform2f(u.uRes, canvas.width, canvas.height);
      gl.uniform2f(u.uSun, s.sun[0] * k, s.sun[1] * k);
      gl.uniform2f(u.uMoon, s.moon[0] * k, s.moon[1] * k);
      gl.uniform1f(u.uR, s.r * k);
      gl.uniform1f(u.uGlow, s.glow * k);
      gl.uniform1f(u.uU, s.unit * k);
      gl.uniform1f(u.uK, s.k);
      gl.uniform1f(u.uT, s.t);
      gl.uniform3fv(u.uAcc, rgb(api.theme.accent));
      gl.uniform3fv(u.uAcc2, rgb(api.theme.accent2));
      gl.uniform3fv(u.uBg, rgb(api.theme.bg));
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    },
    // Départ de la page (changement de scène dans OBS, vignette retirée) : tout est rendu au GPU.
    stop() {
      removeEventListener('resize', resize);
      canvas.removeEventListener('webglcontextlost', onLost);
      canvas.removeEventListener('webglcontextrestored', onBack);
      if (prog) gl.deleteProgram(prog);
      if (vao) gl.deleteVertexArray(vao);
      prog = vao = null;
      const ext = gl.getExtension('WEBGL_lose_context');
      if (ext) ext.loseContext();
      canvas.width = canvas.height = 1;
    },
    info: () => ({ scale, w: canvas.width, h: canvas.height }),
  };
}
