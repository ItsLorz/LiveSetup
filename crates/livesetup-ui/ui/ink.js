/* LiveSetup — encre du look Black and White : coups de pinceau secs, bords déchirés, éclaboussures.
   Tout est calculé au pixel près pour la taille affichée (aucune image, aucun agrandissement), une
   seule fois ; ensuite les pages ne font que déplacer ces calques. Tirages reproductibles : le même
   coup de pinceau à chaque affichage.

   Le même fichier sert aux overlays (templates/overlays/black-white/ink.js) et à la transition
   (crates/livesetup-ui/ui/ink.js) : deux copies identiques, contrôlées par un test Rust. */
(function (root) {
  'use strict';
  const clamp = (v, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
  const smooth = (a, b, x) => { x = clamp((x - a) / (b - a)); return x * x * (3 - 2 * x); };
  const surface = (w, h) => {
    if (typeof document === 'undefined') return new OffscreenCanvas(w, h);
    const c = document.createElement('canvas');
    c.width = w;
    c.height = h;
    return c;
  };
  const random = (seed) => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };

  // Bruit de valeurs 2D, 0 → 1, sur une table de 256 × 256.
  function noise(seed) {
    const r = random(seed), T = new Float32Array(65536);
    for (let i = 0; i < 65536; i++) T[i] = r();
    return (x, y) => {
      const xi = Math.floor(x), yi = Math.floor(y), a = x - xi, b = y - yi;
      const u = a * a * (3 - 2 * a), v = b * b * (3 - 2 * b);
      const x0 = xi & 255, x1 = (xi + 1) & 255, y0 = (yi & 255) << 8, y1 = ((yi + 1) & 255) << 8;
      const p = T[y0 + x0], q = T[y1 + x0];
      const top = p + (T[y0 + x1] - p) * u;
      return top + (q + (T[y1 + x1] - q) * u - top) * v;
    };
  }

  // Remplit un calque : encre là où f(x, y) > 0. Bord lissé sur un pixel d'après la pente de f.
  function raster(w, h, f, color) {
    const c = surface(w, h), x = c.getContext('2d'), img = x.createImageData(w, h), px = img.data;
    const [r, g, b] = color, W = w + 1;
    let up = new Float32Array(W), row = new Float32Array(W);
    const fill = (into, y) => { for (let i = 0; i < W; i++) into[i] = f(i, y); };
    fill(row, 0);
    for (let y = 0, o = 0; y < h; y++) {
      [up, row] = [row, up];
      fill(row, y + 1);
      for (let i = 0; i < w; i++, o += 4) {
        const v = up[i], gx = up[i + 1] - v, gy = row[i] - v, a = 0.5 + v / (Math.sqrt(gx * gx + gy * gy) + 1e-5);
        if (a <= 0) continue;
        px[o] = r; px[o + 1] = g; px[o + 2] = b;
        px[o + 3] = a >= 1 ? 255 : a * 255;
      }
    }
    x.putImageData(img, 0, 0);
    return c;
  }

  // Matière du pinceau : poils (longs dans le sens du geste, très fins en travers) + grain du papier.
  function bristle(seed) {
    const a = noise(seed), b = noise(seed + 11), c = noise(seed + 23), d = noise(seed + 37);
    return (s, l) => 0.44 * a(s * 0.011, l * 0.16) + 0.26 * b(s * 0.03, l * 0.4) + 0.2 * c(s * 0.07, l * 0.1) + 0.1 * d(s * 0.3, l * 0.33);
  }

  // Peinture arrachée au rouleau : taches rondes et trous, sans direction marquée.
  function grain(seed) {
    const a = noise(seed), b = noise(seed + 5), c = noise(seed + 9);
    return (x, y) => 0.5 * a(x * 0.045, y * 0.075) + 0.32 * b(x * 0.12, y * 0.17) + 0.18 * c(x * 0.31, y * 0.36);
  }

  // Interpolation d'une table [[y, bord, sec], …] : paliers nets, comme des coups empilés.
  function profile(keys) {
    return (y) => {
      let i = 0;
      while (i < keys.length - 2 && y > keys[i + 1][0]) i++;
      const [y0, e0, d0] = keys[i], [y1, e1, d1] = keys[i + 1], k = smooth(y0, y1, y);
      return [e0 + (e1 - e0) * k, d0 + (d1 - d0) * k];
    };
  }

  /* Bande déchirée qui longe le bord gauche. u : taille d'un pixel de référence (1080p).
     keys : [hauteur 0 → 1, bord, longueur sèche], en pixels de référence. Longueur sèche courte : bord
     arraché (taches) ; longue : poils de pinceau. */
  function band(w, h, u, { keys, seed = 1, color = [255, 255, 255] }) {
    const at = profile(keys), m = bristle(seed), g = grain(seed + 51), wob = noise(seed + 71), rag = noise(seed + 83);
    let ly = -1, e = 0, d = 1;
    return raster(w, h, (px, py) => {
      const x = px / u, y = py / u;
      if (py !== ly) { ly = py; [e, d] = at(py / h); }
      // Le bord ondule : grandes vagues, puis dents de 20 px.
      const edge = e + (wob(0.5, y * 0.011) - 0.5) * 46 + (rag(x * 0.02, y * 0.07) - 0.5) * 38;
      const k = (edge - x) / d;
      if (k > 1.5) return 1;
      if (k < -1.5) return -1;
      const hair = clamp((d - 70) / 70);
      return k + (m(x, y) - 0.52) * (0.9 + 1.5 * hair) + (g(x, y) - 0.5) * (3 - 2.1 * hair);
    }, color);
  }

  /* Coup de pinceau horizontal complet : attaque franche à gauche, poils secs à droite, bords irréguliers.
     dry : part de la longueur qui se termine en poils. */
  function stroke(w, h, u, { seed = 3, color = [255, 255, 255], dry = 0.3, head = 26, lip = 0.13 }) {
    const m = bristle(seed), wob = noise(seed + 71), W = w / u, H = h / u, tail = W * dry;
    return raster(w, h, (px, py) => {
      const x = px / u, y = py / u;
      const n = m(x, y) - 0.52, v = Math.min(y, H - y) / (H * lip);
      const left = (x - head * (0.5 + 1.1 * wob(3.3, y * 0.05))) / head;
      const right = (W - x - tail * 0.16 - tail * 0.7 * wob(9.1, y * 0.045)) / (tail * 0.5);
      const side = v - 0.42 - 0.5 * wob(x * 0.012, y > H / 2 ? 40 : 7);
      const k = Math.min(left, right, side * 1.6);
      if (k > 0.9) return 1;
      return k + n * 2.1;
    }, color);
  }

  // Éclaboussures : gouttes rondes ou étirées, peu de grosses, beaucoup de fines.
  function splatter(ctx, { n, seed, x, y, w, h, r0, r1, color, angle = 0, stretch = 1.6, fade = 0 }) {
    const r = random(seed);
    ctx.fillStyle = color;
    for (let i = 0; i < n; i++) {
      const s = r0 + (r1 - r0) * Math.pow(r(), 4), t = Math.pow(r(), 1.7), a = angle + (r() - 0.5) * 0.9;
      ctx.globalAlpha = fade ? 1 - fade * r() : 1;
      ctx.beginPath();
      ctx.ellipse(x + t * w, y + r() * h, s * (1 + (stretch - 1) * r()), s, a, 0, 7);
      ctx.fill();
    }
    ctx.globalAlpha = 1;
  }

  // Poils isolés : quelques traits courbes, interrompus, qui partent de la bande.
  function hairs(ctx, { n, seed, x, y, w, h, bend, u, color }) {
    const r = random(seed);
    ctx.strokeStyle = ctx.fillStyle = color;
    ctx.lineCap = 'round';
    for (let i = 0; i < n; i++) {
      const k = i / Math.max(1, n - 1), y0 = y + k * h + (r() - 0.5) * 5 * u, L = w * (0.45 + 0.55 * r()), x0 = x + r() * w * 0.18;
      let gap = 0;
      for (let s = 0; s < 1; s += 0.028) {
        if (gap > 0) { gap--; continue; }
        if (r() < 0.16) gap = 1 + Math.floor(r() * 4);
        const at = (v) => [x0 + v * L, y0 + bend * v * v];
        ctx.lineWidth = u * (0.7 + 3.4 * r() * (1 - s * 0.7));
        ctx.beginPath();
        ctx.moveTo(...at(s));
        ctx.lineTo(...at(Math.min(1, s + 0.03)));
        ctx.stroke();
      }
    }
  }

  root.LiveSetupInk = { surface, random, noise, raster, bristle, band, stroke, grain, splatter, hairs, clamp, smooth };
})(typeof self !== 'undefined' ? self : window);
