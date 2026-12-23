/* LiveSetup — transition « Holo Wave » du look HOLO VIP.
   1. une vague de chrome liquide monte dans le sens de la flèche ↗ ; son bord suit le relief et des
      courbes de niveau la précèdent ;
   2. elle laisse un fond noir couvert de courbes, traversé par la lumière iridescente ; le bloc blanc
      au coin coupé s'ouvre et se referme au point de coupure ;
   3. une seconde vague, sur un autre relief, découvre la scène suivante.
   Les deux reliefs sont calculés une fois à la taille affichée. Ensuite, chaque pixel ne fait que lire
   sa couleur dans une table, selon sa distance au front : le coût par image est constant. */
(function (root) {
  'use strict';
  const FPS = 60, FRAMES = 90;             // 1,5 s
  const POINT_MS = 720;                    // milieu de la plage entièrement couverte
  const COVER = [0.4, 0.58];
  const Q = 4096;                          // finesse du relief : pas par unité de hauteur
  const HUES = 256, KEYS = 64;             // phases de la lumière iridescente ; phases calculées, les autres sont interpolées
  const BAND = 0.3, AHEAD = 0.17;          // épaisseur de la vague ; portée des courbes devant elle
  const MAG = [255, 79, 195], PEACH = [255, 178, 122]; // mêmes teintes que theme.css (--mag, --peach)

  const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const smooth = (x) => x * x * (3 - 2 * x);
  const outCubic = (x) => 1 - Math.pow(1 - x, 3);
  const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.substr(i, 2), 16));
  const mix = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k);
  const pack = (c, a) => ((Math.round(clamp(a) * 255) << 24) | (Math.round(c[2]) << 16) | (Math.round(c[1]) << 8) | Math.round(c[0])) >>> 0;
  // Dégradé cyclique : couleurs réparties également, phase libre.
  const cycle = (list, x) => { const p = (((x % 1) + 1) % 1) * list.length, i = Math.floor(p); return mix(list[i % list.length], list[(i + 1) % list.length], smooth(p - i)); };

  // Bruit de gradient déterministe : même vague dans l'aperçu et dans OBS.
  function noise(seed) {
    const perm = new Uint8Array(512);
    let s = seed;
    const rnd = () => { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return (s >>> 0) / 4294967296; };
    const p = Array.from({ length: 256 }, (_, i) => i);
    for (let i = 255; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [p[i], p[j]] = [p[j], p[i]]; }
    for (let i = 0; i < 512; i++) perm[i] = p[i & 255];
    const g = (h, x, y) => { const a = (h & 15) * 0.39269908; return Math.cos(a) * x + Math.sin(a) * y; };
    const f = (t) => t * t * t * (t * (t * 6 - 15) + 10);
    return (x, y) => {
      const X = Math.floor(x), Y = Math.floor(y), a = X & 255, b = Y & 255;
      x -= X; y -= Y;
      const u = f(x), A = perm[a] + b, B = perm[a + 1] + b;
      const n0 = g(perm[A], x, y) * (1 - u) + g(perm[B], x - 1, y) * u;
      const n1 = g(perm[A + 1], x, y - 1) * (1 - u) + g(perm[B + 1], x - 1, y - 1) * u;
      return n0 + (n1 - n0) * f(y);
    };
  }

  let set = null;
  function prepare(w, h, colors) {
    const key = `${w}x${h}|${colors.accent}|${colors.accent2}|${colors.bg}`;
    if (set && set.key === key) return set;
    const m = Math.min(w, h), n = noise(20261), bg = rgb(colors.bg), c1 = rgb(colors.accent), c2 = rgb(colors.accent2);
    // Sens de la vague : vers le haut à droite, un peu plus à plat en 16:9 qu'en 9:16.
    const ang = w > h ? 0.42 : 0.98, dx = Math.cos(ang), dy = -Math.sin(ang), D = w * dx - h * dy;
    const amp = (0.34 * m) / D, size = m * 0.62;
    const ramp = (x, y) => (x * dx + (y - h) * dy) / D; // 0 en bas à gauche, 1 en haut à droite
    const wave = (x, y, o) => {
      const a = x / size, b = y / size, k = n(a * 0.9 + o, b * 0.9 + 3.1) * 0.7;
      return ramp(x, y) + amp * (n(a + k + o, b - k) + 0.3 * n(a * 2.2 + o + 9, b * 2.2 + k));
    };
    const relief = (x, y) => { const a = x / (m * 0.42), b = y / (m * 0.42), k = n(a * 0.8 + 41, b * 0.8) * 0.9; return n(a + k + 17, b + k) + 0.32 * n(a * 2.1 + 5, b * 2.1 + k); };

    // Calcul sur une grille de quelques pixels, puis interpolation : préparation courte.
    const cell = Math.max(3, Math.round(m / 180)), nx = Math.ceil(w / cell) + 2, ny = Math.ceil(h / cell) + 2;
    const grid = (fn) => { const g = new Float32Array(nx * ny); for (let j = 0, i = 0; j < ny; j++) for (let k = 0; k < nx; k++) g[i++] = fn(k * cell, j * cell); return g; };
    const fill = (g, out, conv) => {
      for (let y = 0, i = 0; y < h; y++) {
        const gy = y / cell, j = gy | 0, v = gy - j, r = j * nx;
        for (let k = 0; k * cell < w; k++) {
          const a = g[r + k] + (g[r + nx + k] - g[r + k]) * v, b = g[r + k + 1] + (g[r + nx + k + 1] - g[r + k + 1]) * v, d = (b - a) / cell;
          for (let q = 0, end = Math.min(cell, w - k * cell); q < end; q++) out[i++] = conv(a + d * q, i);
        }
      }
      return out;
    };
    const f1 = grid((x, y) => wave(x, y, 0)), f2 = grid((x, y) => wave(x, y, 57)), topo = grid(relief);
    const range = (g) => { let lo = 1e9, hi = -1e9; for (const v of g) { if (v < lo) lo = v; if (v > hi) hi = v; } return [lo, hi]; };
    const [lo1, hi1] = range(f1), [lo2, hi2] = range(f2);
    const enter = fill(f1, new Uint16Array(w * h), (v) => (v - lo1) * Q), leave = fill(f2, new Uint16Array(w * h), (v) => (v - lo2) * Q);
    const hue = fill(grid((x, y) => 0.62 * ramp(x, y) + 0.5 * n(x / size * 0.8 + 77, y / size * 0.8)), new Uint8Array(w * h), (v) => Math.floor(v * HUES) & (HUES - 1));
    // Courbes de niveau du fond : épaisseur constante à l'écran, une courbe maîtresse sur quatre.
    const lines = new Uint8Array(w * h), STEP = 0.1, u = m / 1080;
    const slope = new Float32Array(nx * ny);
    for (let j = 0; j < ny; j++) for (let k = 0; k < nx; k++) { const a = Math.min(k, nx - 2), b = Math.min(j, ny - 2), i = b * nx + a; slope[j * nx + k] = Math.hypot(topo[i + 1] - topo[i], topo[i + nx] - topo[i]) / cell; }
    const grad = fill(slope, new Float32Array(w * h), (v) => v);
    fill(topo, lines, (v, i) => {
      const z = v / STEP, near = Math.round(z), px = (Math.abs(z - near) * STEP) / Math.max(grad[i - 1], 1e-5);
      return Math.round(31 * clamp((near % 4 === 0 ? 1.7 : 1.15) * Math.max(u, 0.6) + 0.5 - px) * (near % 4 === 0 ? 1 : 0.62));
    });

    // ── Table de la vague : [phase][distance au front]. Distance négative : devant la vague. ──
    const holo = [c2, c1, MAG, PEACH], dark = [5, 6, 12], white = [255, 255, 255];
    const front = Math.round(AHEAD * Q), len = front + Math.round(BAND * Q), aa = 2.2 / D;
    const chrome = new Uint32Array(HUES * len), sub = HUES / KEYS;
    for (let p = 0; p < HUES; p += sub) {
      const ph = p / HUES, turn = Math.sin(ph * Math.PI * 2);
      for (let k = 0; k < len; k++) {
        const d = (k - front) / Q;
        let c = null, a = 1;
        if (d < 0) {
          // Courbes qui précèdent la vague, de plus en plus fines et légères.
          a = 0;
          for (const [at, wd, al] of [[0.022, 2.6, 0.95], [0.052, 1.9, 0.7], [0.09, 1.5, 0.48], [0.14, 1.2, 0.28]]) a = Math.max(a, al * clamp((wd * u) / D / aa * 1.1 + 0.6 - Math.abs(-d - at) / aa));
          a = Math.max(a, clamp(1 + d / aa)); // bord lissé
          c = mix(cycle(holo, ph + d * 2), white, 0.45);
        } else {
          // Reflet d'un métal bombé : la normale tourne d'un bord à l'autre de la vague.
          const s = d / BAND, nrm = 1 - 2 * s, bend = Math.asin(nrm * 0.98) / 1.4;
          const r = bend * 0.95 + 0.2 * turn + 0.07 * Math.sin(s * 9 + ph * 12.566);
          c = cycle(holo, ph + bend * 0.55 + 0.1);
          c = mix(c, dark, 0.94 * Math.pow(clamp(Math.sin(r * 7.4 + 0.9)), 1.3));                     // horizons sombres
          c = mix(c, white, 0.95 * Math.pow(clamp(Math.sin(r * 5.2 + 3.5)), 5));                       // éclats
          c = mix(c, white, 0.85 * Math.exp(-Math.pow((s - 0.055) / 0.022, 2)));                       // arête de tête
          c = mix(c, bg, smooth(seg(s, 0.72, 1)));                                                     // se fond dans le noir
        }
        chrome[p * len + k] = pack(c, a);
      }
    }
    const from = new Uint8Array(chrome.buffer), row = len * 4;
    for (let p = 0; p < HUES; p++) {
      const k = (p % sub) / sub, a = (p - (p % sub)) * row, b = ((p - (p % sub) + sub) % HUES) * row;
      if (k) for (let i = 0; i < row; i++) from[p * row + i] = from[a + i] + (from[b + i] - from[a + i]) * k + 0.5;
    }
    // Table du fond : [phase][intensité de la courbe]. La lumière n'éclaire qu'une partie des phases.
    const ground = new Uint32Array(HUES * 32);
    for (let p = 0; p < HUES; p++) {
      const lit = Math.pow(clamp(Math.sin((p / HUES) * Math.PI)), 2.2), c = mix([150, 150, 160], cycle(holo, p / HUES + 0.1), clamp(lit * 1.6));
      for (let k = 0; k < 32; k++) ground[p * 32 + k] = pack(mix(mix(bg, c, 0.05 * lit), c, (k / 31) * (0.2 + 0.8 * lit)), 1);
    }
    // Hauteurs que le front doit parcourir, bords compris.
    set = { key, m, u, enter, leave, hue, lines, chrome, ground, front, len, out: null, hi1: (hi1 - lo1) * Q, hi2: (hi2 - lo2) * Q };
    return set;
  }

  // Signature du look : bloc blanc au coin coupé, flèche ↗. Il s'ouvre et se referme dans ce sens.
  function badge(ctx, w, h, t, m) {
    const open = outCubic(seg(t, 0.33, 0.44)), shut = Math.pow(seg(t, 0.55, 0.65), 2);
    if (open <= 0 || shut >= 1) return;
    const s = m * 0.2, x = w / 2 - s / 2, y = h / 2 - s / 2, cut = s * 0.24;
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(x, y); ctx.lineTo(x + s, y); ctx.lineTo(x + s, y + s - cut); ctx.lineTo(x + s - cut, y + s); ctx.lineTo(x, y + s);
    ctx.closePath();
    ctx.clip();
    ctx.beginPath(); // volet carré : du coin bas gauche vers le coin haut droit
    ctx.rect(x + s * shut, y + s * (1 - open), s * (open - shut), s * (open - shut));
    ctx.clip();
    ctx.fillStyle = '#fff';
    ctx.fillRect(x, y, s, s);
    const k = s * 0.66 / 24, slide = s * 0.5 * (1 - outCubic(seg(t, 0.37, 0.5))) - s * 0.5 * shut;
    ctx.translate(x + s * 0.17 - slide, y + s * 0.17 + slide);
    ctx.scale(k, k);
    ctx.fillStyle = '#070709';
    ctx.beginPath();
    [[7, 5], [19, 5], [19, 17], [15.8, 17], [15.8, 10.5], [7.3, 19], [5, 16.7], [13.5, 8.2], [7, 8.2]].forEach(([a, b], i) => (i ? ctx.lineTo(a, b) : ctx.moveTo(a, b)));
    ctx.fill();
    ctx.restore();
    // Repères techniques autour du bloc.
    const a = Math.min(open, 1 - shut), g = m * 0.17 * (0.8 + 0.2 * open), b = m * 0.011, th = Math.max(1, m * 0.0022);
    ctx.fillStyle = `rgba(255,255,255,${0.8 * a})`;
    for (const [i, j] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) { const X = w / 2 + i * g, Y = h / 2 + j * g; ctx.fillRect(X - b, Y - th / 2, b * 2, th); ctx.fillRect(X - th / 2, Y - b, th, b * 2); }
  }

  // t : 0 → 1. couleurs : { accent, accent2, bg } en #RRGGBB.
  function draw(ctx, w, h, t, colors) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    if (t <= 0 || t >= 1) return ctx.clearRect(0, 0, w, h);
    const S = prepare(w, h, colors), { enter, leave, hue, lines, chrome, ground, front, len } = S;
    if (!S.out) { S.out = ctx.createImageData(w, h); S.px = new Uint32Array(S.out.data.buffer); }
    const px = S.px, band = len - front, N = w * h, H = HUES - 1;
    if (t < COVER[1]) {
      // Le front finit sa course au début de la plage couverte ; la vague sort ensuite du cadre.
      const e = seg(t, 0, COVER[0] - 0.01), L = Math.round(-front + (S.hi1 + front + 4) * (0.35 * e + 0.65 * smooth(e)) + (t > COVER[0] - 0.01 ? band * outCubic(seg(t, COVER[0] - 0.01, COVER[0] + 0.12)) : 0));
      const roll = Math.round(t * HUES * 1.5), sweep = Math.round((0.95 - t * 1.9) * HUES);
      for (let i = 0; i < N; i++) {
        const k = L - enter[i] + front;
        px[i] = k < 0 ? 0 : k < len ? chrome[((hue[i] + roll) & H) * len + k] : ground[(((hue[i] + sweep) & H) << 5) + lines[i]];
      }
    } else {
      // Sortie : même vague vue de l'autre côté. Devant elle le fond, derrière elle la scène.
      const e = seg(t, COVER[1], 0.985), L = Math.round(-band + (S.hi2 + band + front) * (0.3 * e + 0.7 * smooth(e)));
      const roll = Math.round(t * HUES * 1.5), sweep = Math.round((0.95 - t * 1.9) * HUES);
      for (let i = 0; i < N; i++) {
        const k = leave[i] - L + front;
        px[i] = k < 0 ? 0 : k < len ? chrome[((hue[i] + roll) & H) * len + k] : ground[(((hue[i] + sweep) & H) << 5) + lines[i]];
      }
    }
    ctx.putImageData(S.out, 0, 0);
    badge(ctx, w, h, t, S.m);
  }

  root.Stinger.define('holo', { fps: FPS, frames: FRAMES, pointMs: POINT_MS, cover: COVER, prepare, draw, edge: () => '#FFFFFF' });
})(self);
