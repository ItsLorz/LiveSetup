/* LiveSetup — transition « Ink Brush & Whip-Slash » du look Black and White.
   1. des coups de pinceau blancs puis noirs traversent l'image à pleine vitesse et la couvrent ;
   2. une lame diagonale blanche, avec flou de mouvement, emporte l'encre et découvre la scène suivante.
   Les coups de pinceau (ink.js) sont calculés une fois à la taille affichée, puis seulement déplacés. */
(function (root) {
  'use strict';
  const FPS = 60, FRAMES = 72;             // 1,2 s
  const POINT_MS = 550;                    // milieu de la plage entièrement couverte
  const COVER = [0.38, 0.56];
  const TILT = -0.13;                      // inclinaison des coups de pinceau (radians)
  const LEAN = 0.36;                       // pente de la lame : décalage en x par unité de hauteur

  const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const inOut = (x) => (x < 0.5 ? 2 * x * x : 1 - Math.pow(-2 * x + 2, 2) / 2);
  const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.substr(i, 2), 16));
  const css = (c, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

  let set = null;
  // Fronts de peinture : seule la partie déchirée est une image, le reste du coup est un aplat.
  function prepare(w, h, colors) {
    const key = `${w}x${h}|${colors.bg}`;
    if (set && set.key === key) return set;
    const Ink = root.LiveSetupInk, m = Math.min(w, h), u = m / 1080, bg = rgb(colors.bg);
    const diag = Math.abs(Math.sin(TILT)) * w + Math.cos(TILT) * h, n = w > h ? 4 : 6;
    const bh = Math.ceil((diag / n) * 1.34), bw = Math.ceil(m * 0.86), rows = [];
    for (let i = 0; i < n; i++) {
      const make = (seed, color, dry) => Ink.stroke(bw, bh, u, { seed, color, dry, head: 14, lip: 0.17 });
      rows.push({ y: (i + 0.5) * (diag / n) - diag / 2 - bh / 2, white: make(31 + i * 7, [255, 255, 255], 0.72), black: make(97 + i * 5, bg, 0.62) });
    }
    // Départs dans le désordre : un geste, pas un store.
    const late = n === 4 ? [0.05, 0, 0.085, 0.03] : [0.06, 0.015, 0.09, 0, 0.075, 0.03];
    set = { key, m, u, bw, bh, rows, late, L: w * Math.cos(TILT) + h * Math.abs(Math.sin(TILT)) };
    return set;
  }

  function draw(ctx, w, h, t, colors) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, w, h);
    if (t <= 0 || t >= 1) return;
    const S = prepare(w, h, colors), { m, u, bw, bh, L } = S, bg = rgb(colors.bg);

    // ── 1. Encre ──
    if (t < COVER[0]) {
      ctx.translate(w / 2, h / 2);
      ctx.rotate(TILT);
      const x0 = -L / 2 - m * 0.03, way = L + bw + m * 0.06;
      const front = (r, i, sprite, color, start, len) => {
        const k = inOut(seg(t, start + S.late[i], start + S.late[i] + len)), x = x0 + way * k;
        if (k <= 0) return x0;
        const speed = m * 0.16 * Math.sin(Math.PI * k); // traînée : la même image, plus loin et plus légère
        for (const [d, a] of [[speed, 0.16], [speed * 0.5, 0.34], [0, 1]]) {
          ctx.globalAlpha = a;
          ctx.drawImage(sprite, x - bw + d, r.y);
        }
        // Corps du coup : la même image, reprise en arrière (bords irréguliers sur toute la longueur).
        ctx.globalAlpha = 1;
        const step = bw * 0.26;
        for (let q = 1; x - q * step > x0; q++) ctx.drawImage(sprite, x - bw - q * step, r.y);
        const solid = x - bw * 0.8 - x0;
        if (solid > 0) { ctx.fillStyle = color; ctx.fillRect(x0, r.y + bh * 0.2, solid, bh * 0.6); }
        return x - bw * 0.8;
      };
      S.rows.forEach((r, i) => front(r, i, r.white, '#fff', 0, 0.25));
      const done = S.rows.map((r, i) => front(r, i, r.black, css(bg), 0.07, 0.23));
      // Jointure de deux coups noirs voisins : refermée dès que les deux sont passés.
      for (let i = 1; i < done.length; i++) { const to = Math.min(done[i - 1], done[i]) - x0; if (to > 0) ctx.fillRect(x0, S.rows[i].y, to, S.rows[i - 1].y + bh - S.rows[i].y); }
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.globalAlpha = 1;
      return;
    }

    // ── 2. Lame : arête arrière nette (la scène suivante est derrière), arête avant floue ──
    const lean = h * LEAN, blur = m * 0.6, way = w + lean;
    // Abscisses en haut de l'image. L'arête avant part la première, l'arrière la rattrape : la lame
    // s'étire puis se referme. L'arrière reste hors champ tant que l'écran doit être couvert.
    const lead = -blur * 0.3 + (way + blur * 0.9) * inOut(seg(t, 0.36, 0.86));
    const tail = -0.05 * way + (way * 1.05 + m * 0.34) * inOut(seg(t, 0.46, 1));
    const X = t < COVER[1] ? Math.min(0, tail) : tail, wide = m * 0.5;
    // Largeur plafonnée en douceur : jamais un écran tout blanc.
    const blade = Math.max(m * 0.05, wide * (1 - Math.exp(-Math.max(0, lead - X) / wide)));
    const at = (x, y) => x - (y / h) * lean;
    const quad = (x, width, y0 = 0, y1 = h) => { ctx.beginPath(); ctx.moveTo(at(x, y0), y0); ctx.lineTo(at(x + width, y0), y0); ctx.lineTo(at(x + width, y1), y1); ctx.lineTo(at(x, y1), y1); ctx.closePath(); };
    ctx.fillStyle = css(bg);
    quad(X, w * 2 + lean * 2);
    ctx.fill();
    const move = Math.sin(Math.PI * seg(t, 0.3, 1)), started = lead > -blur * 0.3;

    // Filets de vitesse sur l'encre, devant la lame.
    ctx.save();
    quad(X, w * 2 + lean * 2);
    ctx.clip();
    const r = root.LiveSetupInk.random(11);
    for (let i = 0; i < 44; i++) {
      const y = r() * h, len = m * (0.12 + 0.6 * r()) * (0.35 + move), th = Math.max(1, u * (1.2 + 9 * r() * r() * r())), a = 0.25 + 0.65 * r(), v = 1.5 + 1.6 * r();
      const x = -len + ((r() * 0.7 + (t - COVER[0]) * v) % 1.5) * (w + len);
      const g = ctx.createLinearGradient(x, 0, x + len, 0);
      g.addColorStop(0, 'rgba(255,255,255,0)');
      g.addColorStop(0.8, `rgba(255,255,255,${a * Math.min(1, move * 1.6)})`);
      g.addColorStop(1, 'rgba(255,255,255,0)');
      ctx.fillStyle = g;
      ctx.fillRect(x, y, len, th);
    }
    // Flou de mouvement : l'arête avant se dissout dans le sens du geste (dégradé perpendiculaire à la lame).
    const n = Math.hypot(1, LEAN), nx = 1 / n, ny = LEAN / n, reach = blur * (0.35 + 0.65 * move);
    if (started) {
      const d = reach * nx, g = ctx.createLinearGradient(X + blade, 0, X + blade + d * nx, d * ny);
      for (let i = 0; i <= 6; i++) g.addColorStop(i / 6, `rgba(255,255,255,${(0.72 * Math.pow(1 - i / 6, 1.8)).toFixed(3)})`);
      quad(X, blade + reach);
      ctx.fillStyle = g;
      ctx.fill();
    }
    ctx.restore();

    // La lame, en trois blocs décalés (découpe géométrique de la référence).
    if (started) {
      ctx.fillStyle = '#fff';
      for (const [a, b, d] of [[0, 0.3, 0.05], [0.3, 0.78, 0], [0.78, 1, 0.09]]) { quad(X, blade + d * m, a * h, b * h + 0.5); ctx.fill(); }
    }
    // Derrière elle : un filet de la couleur choisie, puis des éclats qui s'estompent.
    if (X > 0) {
      const gap = m * 0.03 * (0.4 + move);
      quad(X - gap, gap * 0.42); ctx.fillStyle = colors.accent; ctx.fill();
      for (const [d, k, a, y0, y1] of [[2.6, 0.5, 0.8, 0.08, 0.62], [4.4, 0.3, 0.5, 0.34, 1], [6.8, 0.22, 0.28, 0, 0.46], [9.5, 0.16, 0.16, 0.5, 0.94]]) {
        quad(X - gap * d, gap * k, y0 * h, y1 * h);
        ctx.fillStyle = `rgba(255,255,255,${a})`;
        ctx.fill();
      }
    }
  }

  // Pixels vides du WebM : blancs, comme tout ce qui borde la transparence (pas de liseré sombre).
  root.Stinger.define('ink', { fps: FPS, frames: FRAMES, pointMs: POINT_MS, cover: COVER, prepare, draw, edge: () => '#FFFFFF' });
})(self);
