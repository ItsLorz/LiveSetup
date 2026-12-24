/* LiveSetup — transition « NGP Brush Slash » du look Team NGP.
   1. trois lames de néon fendent l'image, suivies de trois vagues de peinture : rouge, dégradé, noir ;
   2. les équerres néon du cadre webcam se verrouillent aux coins et le logo NGP s'écrase au centre :
      flash, éclats et décalage de couleurs au moment exact du changement de scène ;
   3. une lame blanche tranche l'écran en deux, logo compris ; les deux moitiés s'écartent, bordées de
      peinture et de néon, et découvrent la scène suivante.
   Pinceaux (ink.js), logo (ngp-art.js) et néons sont dessinés une fois à la taille affichée, puis seulement déplacés. */
(function (root) {
  'use strict';
  const FPS = 60, FRAMES = 84;             // 1,4 s
  const POINT_MS = 660;                    // impact du logo, écran entièrement couvert
  const COVER = [0.36, 0.6];
  const TILT = -0.2;                       // inclinaison des coups de pinceau et de la coupe (radians)
  const HIT = POINT_MS / ((FRAMES / FPS) * 1000), CUT = 0.565;

  const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const inOut = (x) => (x < 0.5 ? 2 * x * x : 1 - Math.pow(-2 * x + 2, 2) / 2);
  const out = (x) => 1 - Math.pow(1 - x, 3);
  const hex = (h) => [1, 3, 5].map((i) => parseInt(h.substr(i, 2), 16));
  const rgba = (h, a) => `rgba(${hex(h)},${a})`;

  // Le logo est une image : décodée avant la lecture (aperçu) ou l'encodage (Worker), une seule fois.
  let logo = null, loading = null;
  function load() {
    loading = loading || (async () => {
      const raw = atob(root.NgpArt.logo.split(',')[1]), bytes = Uint8Array.from(raw, (c) => c.charCodeAt(0));
      logo = await createImageBitmap(new Blob([bytes], { type: 'image/webp' }));
      set = null;
    })().catch((e) => { loading = null; throw e; });
    return loading;
  }

  let set = null;
  function prepare(w, h, colors) {
    const key = `${w}x${h}|${colors.bg}|${colors.accent}|${colors.accent2}|${!!logo}`;
    if (set && set.key === key) return set;
    const Ink = root.LiveSetupInk, m = Math.min(w, h), u = m / 1080, white = [255, 255, 255];
    const mid = root.NgpArt.mid(colors.accent, colors.accent2), hot = root.NgpArt.hot(colors.accent, colors.accent2), stops = [colors.accent, mid, colors.accent2];
    const L = w * Math.cos(TILT) + h * Math.abs(Math.sin(TILT)), diag = w * Math.abs(Math.sin(TILT)) + h * Math.cos(TILT);
    const n = w > h ? 4 : 6, bh = Math.ceil((diag / n) * 1.36), bw = Math.ceil(m * 0.9), rows = [];
    for (let i = 0; i < n; i++) {
      rows.push({
        y: (i + 0.5) * (diag / n) - diag / 2 - bh / 2,
        a: Ink.stroke(bw, bh, u, { seed: 41 + i * 7, color: white, dry: 0.66, head: 18, lip: 0.17 }),
        b: Ink.stroke(bw, bh, u, { seed: 83 + i * 5, color: hex(colors.bg), dry: 0.6, head: 14, lip: 0.17 }),
      });
    }
    const tint = (x, W, H) => { const g = x.createLinearGradient(0, H, W, 0); stops.forEach((c, i) => g.addColorStop(i / 2, c)); return g; };
    const dye = (c, fill) => { const x = c.getContext('2d'); x.globalCompositeOperation = 'source-in'; x.fillStyle = fill(x); x.fillRect(0, 0, c.width, c.height); return c; };
    // Coups de pinceau derrière le logo : un rouge, un en dégradé.
    const brush = (sw, sh, seed, fill) => {
      const c = Ink.stroke(sw, sh, u, { seed, color: white, dry: 0.45, head: 60, lip: 0.14 });
      Ink.splatter(c.getContext('2d'), { n: 60, seed: seed - 2, x: sw * 0.62, y: 0, w: sw * 0.38, h: sh, r0: u, r1: 9 * u, color: '#fff', stretch: 2.4 });
      return dye(c, fill);
    };
    const sw = Math.round(Math.min(w * 0.96, m * 1.5)), sh = Math.round(m * 0.34);
    const slash = brush(sw, sh, 7, (x) => tint(x, sw, sh)), under = brush(Math.round(sw * 0.86), Math.round(sh * 0.5), 19, () => hot);
    // Franges de peinture au bord de la coupe.
    const fw = Math.ceil(L * 1.12), fh = Math.ceil(m * 0.17), fringe = [23, 57].map((seed) => dye(Ink.stroke(fw, fh, u, { seed, color: white, dry: 0.5, head: 40, lip: 0.3 }), (x) => tint(x, fw, fh)));

    // Logo, son halo, et ses deux copies teintées pour le décalage de couleurs.
    const lh = Math.round(m * 0.62), lw = Math.round((lh * root.NgpArt.w) / root.NgpArt.h), pad = Math.round(m * 0.09), W = lw + 2 * pad, H = lh + 2 * pad, badge = Ink.surface(W, H), bx = badge.getContext('2d');
    const ghosts = [hot, colors.accent].map((c) => { const g = Ink.surface(W, H), x = g.getContext('2d'); if (logo) x.drawImage(logo, pad, pad, lw, lh); return dye(g, () => c); });
    if (logo) {
      bx.imageSmoothingQuality = 'high';
      for (const [c, b] of [[hot, pad * 0.85], [mid, pad * 0.45]]) { bx.shadowColor = c; bx.shadowBlur = b; bx.drawImage(logo, pad, pad, lw, lh); }
      bx.shadowBlur = 0;
      bx.drawImage(logo, pad, pad, lw, lh);
    }

    // Lame de néon : cœur blanc, corps coloré, pointes effilées.
    const blade = (c) => {
      const s = Ink.surface(Math.ceil(m * 1.3), Math.ceil(m * 0.12)), x = s.getContext('2d'), a = s.width, b = s.height / 2;
      const spike = (k, fill, blur) => { x.shadowColor = c; x.shadowBlur = blur; x.fillStyle = fill; x.beginPath(); x.moveTo(a * 0.03, b); x.lineTo(a * 0.78, b - k); x.lineTo(a * 0.97, b); x.lineTo(a * 0.78, b + k); x.closePath(); x.fill(); };
      spike(m * 0.011, c, m * 0.035); spike(m * 0.011, c, m * 0.02); spike(m * 0.0045, '#fff', 0);
      return s;
    };
    // Équerre du cadre webcam : corps translucide, arête vive. Dessinée pour le coin haut gauche.
    const corner = (c, k) => {
      const e = m * 0.4, g = m * 0.05, s = Ink.surface(Math.ceil(e + 2 * g), Math.ceil(e * 0.72 + 2 * g)), x = s.getContext('2d'), P = (a, b) => [g + a * e, g + b * e];
      const path = (pts, close) => { x.beginPath(); pts.forEach((p, i) => x[i ? 'lineTo' : 'moveTo'](...P(...p))); if (close) x.closePath(); };
      const edge = [[0, 0.62], [0, 0.29], [0.28, 0], [0.9, 0], [0.97, 0.08]], f = x.createLinearGradient(...P(0, 0), ...P(0.8, 0.5));
      f.addColorStop(0, rgba(c, 0.95)); f.addColorStop(1, rgba(k, 0.55));
      path([...edge, [0.48, 0.09], [0.32, 0.12], [0.1, 0.35], [0.06, 0.55]], true); x.fillStyle = f; x.fill();
      x.lineWidth = Math.max(2, 7 * u); x.shadowColor = c; x.strokeStyle = c;
      path(edge); for (const b of [m * 0.045, m * 0.02]) { x.shadowBlur = b; x.stroke(); }
      x.shadowBlur = 0; x.lineWidth = Math.max(1, 2.4 * u); x.strokeStyle = 'rgba(255,255,255,.85)'; path(edge); x.stroke();
      x.lineWidth = Math.max(1.5, 4 * u); x.strokeStyle = k; path([[0.1, 0.66], [0.1, 0.42], [0.36, 0.17], [0.92, 0.17]]); x.stroke();
      x.fillStyle = c; for (let i = 0; i < 3; i++) { path([[0.42 + i * 0.1, 0.27], [0.47 + i * 0.1, 0.205], [0.53 + i * 0.1, 0.205], [0.48 + i * 0.1, 0.27]], true); x.fill(); }
      return s;
    };
    // Lumière d'ambiance de l'écran couvert.
    const glow = Ink.surface(Math.ceil(w / 4), Math.ceil(h / 4)), gx = glow.getContext('2d');
    for (const [a, b, c, k] of [[0.5, 0.5, mid, 0.5], [0.05, 0.05, hot, 0.34], [0.95, 0.95, colors.accent, 0.42]]) {
      const g = gx.createRadialGradient(a * glow.width, b * glow.height, 0, a * glow.width, b * glow.height, Math.hypot(w, h) / 8.5);
      g.addColorStop(0, rgba(c, k)); g.addColorStop(1, rgba(c, 0)); gx.fillStyle = g; gx.fillRect(0, 0, glow.width, glow.height);
    }

    const r = Ink.random(27), tones = [...stops, hot];
    const bits = Array.from({ length: 64 }, (_, i) => ({ a: r() * Math.PI * 2, d: m * (0.35 + 0.95 * r()), s: u * (8 + 44 * r() * r()), k: 0.26 + 0.24 * r(), spin: (r() - 0.5) * 9, c: i % 5 ? tones[i % 4] : '#FFFFFF' }));
    // Éclats qui jaillissent le long de la coupe, et filets de vitesse de l'écran couvert.
    const chips = Array.from({ length: 46 }, (_, i) => ({ x: (r() - 0.5) * L, up: r() < 0.5 ? -1 : 1, d: m * (0.15 + 0.6 * r()), s: u * (6 + 26 * r() * r()), k: 0.18 + 0.19 * r(), spin: (r() - 0.5) * 12, c: i % 4 ? tones[i % 4] : '#FFFFFF' }));
    const streaks = Array.from({ length: 34 }, (_, i) => ({ y: (r() - 0.5) * diag, x: r(), l: m * (0.15 + 0.5 * r()), v: 1.6 + 2.6 * r(), h: Math.max(1, u * (1.5 + 4 * r() * r())), c: i % 3 ? tones[i % 4] : '#FFFFFF', a: 0.18 + 0.4 * r() }));
    set = {
      key, m, u, bw, bh, L, diag, rows, slash, under, fringe, badge, ghosts, bits, chips, streaks, glow, tint, mid, hot, bg: colors.bg,
      blades: [blade(hot), blade(colors.accent), blade(colors.accent2)], corners: [corner(hot, mid), corner(colors.accent, mid)],
      late: n === 4 ? [0.05, 0, 0.075, 0.025] : [0.055, 0.015, 0.075, 0, 0.065, 0.03],
      layer: Ink.surface(w, h), scene: Ink.surface(w, h),
    };
    return set;
  }

  // Un front de peinture qui avance : traînée devant, image du coup, puis corps plein derrière.
  function sweep(ctx, S, w, h, t, pick, start, len) {
    const { m, bw, bh, L, rows, late } = S;
    ctx.save();
    ctx.translate(w / 2, h / 2);
    ctx.rotate(TILT);
    const x0 = -L / 2 - m * 0.03, way = L + bw + m * 0.06;
    const solid = rows.map((r, i) => {
      const k = inOut(seg(t, start + late[i], start + late[i] + len)), x = x0 + way * k, sprite = pick(r);
      if (k <= 0) return x0;
      const speed = m * 0.17 * Math.sin(Math.PI * k);
      for (const [d, a] of [[speed, 0.18], [speed * 0.5, 0.36], [0, 1]]) { ctx.globalAlpha = a; ctx.drawImage(sprite, x - bw + d, r.y); }
      ctx.globalAlpha = 1;
      const step = bw * 0.26;
      for (let q = 1; x - q * step > x0; q++) ctx.drawImage(sprite, x - bw - q * step, r.y);
      const to = x - bw * 0.8;
      if (to > x0) ctx.fillRect(x0, r.y + bh * 0.2, to - x0, bh * 0.6);
      return to;
    });
    // Jointure de deux coups voisins : refermée dès que les deux sont passés ; bords haut et bas aussi.
    for (let i = 1; i < solid.length; i++) { const to = Math.min(solid[i - 1], solid[i]) - x0; if (to > 0) ctx.fillRect(x0, rows[i].y, to, rows[i - 1].y + bh - rows[i].y); }
    const first = solid[0] - x0, last = solid[solid.length - 1] - x0, end = rows[rows.length - 1].y;
    if (first > 0) ctx.fillRect(x0, rows[0].y, first, bh * 0.3);
    if (last > 0) ctx.fillRect(x0, end + bh * 0.7, last, bh * 0.3);
    ctx.restore();
  }
  // Le même front, rempli d'une couleur ou du dégradé de la palette.
  function colored(ctx, S, w, h, t, start, len, fill) {
    const x = S.layer.getContext('2d');
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.globalCompositeOperation = 'source-over';
    x.clearRect(0, 0, w, h);
    x.fillStyle = '#fff';
    sweep(x, S, w, h, t, (r) => r.a, start, len);
    x.globalCompositeOperation = 'source-in';
    x.fillStyle = fill || S.tint(x, w, h);
    x.fillRect(0, 0, w, h);
    ctx.drawImage(S.layer, 0, 0);
  }

  // Trois lames qui filent en diagonale, avant la peinture.
  function blades(ctx, S, w, h, t) {
    const { m, L, diag } = S;
    ctx.save();
    ctx.translate(w / 2, h / 2);
    ctx.rotate(TILT);
    ctx.globalCompositeOperation = 'lighter';
    S.blades.forEach((b, i) => {
      const k = seg(t, 0.005 + i * 0.03, 0.17 + i * 0.03);
      if (k <= 0 || k >= 1) return;
      const y = [-0.24, 0.2, -0.02][i] * diag, x = -L / 2 - b.width + (L + b.width * 1.2) * inOut(k);
      ctx.drawImage(b, x, y - b.height / 2);
      ctx.globalAlpha = 0.35; ctx.drawImage(b, x - m * 0.35, y - b.height * 0.32, b.width, b.height * 0.64); ctx.globalAlpha = 1;
    });
    ctx.restore();
  }

  // Écran couvert : lumière, filets de vitesse, coups de pinceau, équerres, logo.
  function covered(ctx, S, w, h, t) {
    const { m, L, slash, under, badge } = S, cx = w / 2, cy = h / 2, on = seg(t, 0.2, 0.31);
    if (on > 0) {
      ctx.globalAlpha = on * (0.75 + 0.25 * seg(t, HIT - 0.02, HIT));
      ctx.drawImage(S.glow, 0, 0, w, h);
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(TILT);
      for (const s of S.streaks) {
        const x = ((s.x + s.v * t) % 1) * (L + s.l * 2) - L / 2 - s.l * 2;
        ctx.globalAlpha = on * s.a; ctx.fillStyle = s.c; ctx.fillRect(x, s.y, s.l, s.h);
      }
      ctx.globalAlpha = 1;
      // Les pinceaux du fond filent de part et d'autre juste avant l'impact.
      const go = (img, from, a, b, y) => { const k = out(seg(t, a, b)); if (k > 0) ctx.drawImage(img, -img.width / 2 + from * (1 - k) * (w / 2 + img.width / 2 + m * 0.2) + from * -m * 0.03 * seg(t, b, 0.7), y - img.height / 2); };
      go(under, 1, HIT - 0.215, HIT - 0.03, m * 0.14);
      go(slash, -1, HIT - 0.24, HIT - 0.05, -m * 0.02);
      ctx.restore();
    }
    // Équerres : arrivent de l'extérieur et se verrouillent à l'impact.
    const c = seg(t, HIT - 0.12, HIT);
    if (c > 0) {
      const back = Math.sin(Math.PI * seg(t, HIT, HIT + 0.08)) * m * 0.018, off = Math.pow(1 - c, 2) * m * 0.55 - back, at = m * 0.015;
      for (const [sx, sy, i] of [[1, 1, 0], [-1, 1, 0], [1, -1, 1], [-1, -1, 1]]) {
        ctx.save(); ctx.translate(sx > 0 ? 0 : w, sy > 0 ? 0 : h); ctx.scale(sx, sy); ctx.globalAlpha = c; ctx.drawImage(S.corners[i], at - off, at - off); ctx.restore();
      }
    }
    // Zoom d'impact : le logo arrive de très près, s'écrase, rebondit d'un rien puis avance lentement.
    const z = seg(t, HIT - 0.17, HIT);
    if (z <= 0) return;
    const back = Math.sin(Math.PI * seg(t, HIT, HIT + 0.09)) * 0.08, scale = (1 + 2.8 * Math.pow(1 - z, 2.2)) * (1 - back) + 0.06 * seg(t, HIT + 0.09, 0.8);
    const bw = badge.width * scale, bh = badge.height * scale, apart = m * (0.05 * (1 - z) + 0.022 * Math.pow(1 - seg(t, HIT, HIT + 0.1), 2));
    ctx.save();
    ctx.translate(cx, cy);
    ctx.rotate(-0.14 * (1 - z));
    if (apart > 0.5) { ctx.globalAlpha = 0.75 * Math.min(1, z * 2.2); S.ghosts.forEach((g, i) => ctx.drawImage(g, -bw / 2 + (i ? apart : -apart), -bh / 2 + (i ? -apart : apart) * 0.25, bw, bh)); }
    ctx.globalAlpha = Math.min(1, z * 2.2);
    ctx.drawImage(badge, -bw / 2, -bh / 2, bw, bh);
    ctx.restore();
  }

  const shard = (ctx, s) => { ctx.beginPath(); ctx.moveTo(-s, -s * 0.3); ctx.lineTo(s, -s * 0.1); ctx.lineTo(s * 0.5, s * 0.34); ctx.lineTo(-s * 0.7, s * 0.24); ctx.closePath(); ctx.fill(); };

  function burst(ctx, S, w, h, t) {
    const { m, u, bits, mid } = S, cx = w / 2, cy = h / 2;
    // Onde de choc anguleuse, comme le cadre.
    [[0, S.hot, 0.03], [0.03, '#FFFFFF', 0.014]].forEach(([d, c, lw]) => {
      const o = seg(t, HIT + d, HIT + d + 0.2);
      if (o <= 0 || o >= 1) return;
      const R = m * (0.22 + 0.85 * out(o)), k = R * 0.42;
      ctx.globalAlpha = 1 - o;
      ctx.strokeStyle = c;
      ctx.lineWidth = m * lw * (1 - o) + u;
      ctx.beginPath();
      [[-R + k, -R], [R - k, -R], [R, -R + k], [R, R - k], [R - k, R], [-R + k, R], [-R, R - k], [-R, -R + k]].forEach((p, i) => ctx[i ? 'lineTo' : 'moveTo'](cx + p[0] * 1.15, cy + p[1] * 0.86));
      ctx.closePath();
      ctx.stroke();
    });
    // Éclats : partent vite, ralentissent, tournent et s'éteignent.
    if (t > HIT) for (const b of bits) {
      const k = seg(t, HIT, HIT + b.k);
      if (k >= 1) continue;
      const d = m * 0.14 + b.d * out(k);
      ctx.save();
      ctx.translate(cx + Math.cos(b.a) * d, cy + Math.sin(b.a) * d * 0.8 + m * 0.12 * k * k);
      ctx.rotate(b.a + b.spin * k);
      ctx.globalAlpha = 1 - k * k;
      ctx.fillStyle = b.c;
      shard(ctx, b.s * (1 - 0.5 * k));
      ctx.restore();
    }
    // Flash au point de coupure : bref, jamais un écran tout blanc.
    const f = t < HIT ? Math.pow(seg(t, HIT - 0.02, HIT), 2) : Math.pow(1 - seg(t, HIT, HIT + 0.12), 2);
    if (f > 0) {
      const g = ctx.createRadialGradient(cx, cy, 0, cx, cy, Math.hypot(w, h) * 0.55), c = hex(mid);
      g.addColorStop(0, `rgba(255,255,255,${0.8 * f})`);
      g.addColorStop(0.35, `rgba(${c.map((v) => Math.round(v + (255 - v) * 0.45))},${0.55 * f})`);
      g.addColorStop(1, `rgba(${c},${0.2 * f})`);
      ctx.globalAlpha = 1;
      ctx.fillStyle = g;
      ctx.fillRect(0, 0, w, h);
    }
    ctx.globalAlpha = 1;
  }

  // La lame blanche traverse, puis les deux moitiés de l'écran couvert s'écartent.
  function split(ctx, S, w, h, t) {
    const { m, u, L, diag, fringe } = S, k = seg(t, COVER[1], 0.93), gone = diag / 2 + m * 0.14, d = k < 1 ? gone * (0.05 * out(seg(k, 0, 0.12)) + 0.95 * Math.pow(k, 2.1)) : gone, move = d / Math.cos(TILT);
    if (k > 0) {
      ctx.clearRect(0, 0, w, h);
      for (const s of [-1, 1]) {
        ctx.save();
        ctx.translate(w / 2, h / 2 + s * move); // tout droit, vers le haut et le bas : aucun bord latéral ne se découvre
        ctx.rotate(TILT);
        // Frange de peinture, puis la moitié d'écran, puis l'arête de néon.
        const f = fringe[s < 0 ? 0 : 1];
        ctx.drawImage(f, -f.width / 2, -f.height * (s < 0 ? 0.42 : 0.58));
        ctx.beginPath(); ctx.rect(-L, s < 0 ? -diag * 1.6 : 0, 2 * L, diag * 1.6); ctx.clip();
        ctx.rotate(-TILT);
        ctx.drawImage(S.scene, -w / 2, -h / 2);
        ctx.restore();
        ctx.save();
        ctx.translate(w / 2, h / 2 + s * move); ctx.rotate(TILT);
        ctx.fillStyle = s < 0 ? S.hot : S.mid; ctx.fillRect(-L, -5 * u, 2 * L, 10 * u);
        ctx.fillStyle = '#fff'; ctx.fillRect(-L, -1.6 * u, 2 * L, 3.2 * u);
        ctx.restore();
      }
    }
    ctx.save();
    ctx.translate(w / 2, h / 2);
    ctx.rotate(TILT);
    // Lame : traverse l'écran, laisse un trait blanc qui s'amincit.
    const a = seg(t, CUT, COVER[1]), fade = 1 - seg(t, COVER[1], COVER[1] + 0.07);
    if (a > 0 && fade > 0) {
      const x = -L / 2 + L * 1.05 * inOut(a);
      const line = (hh, c, al) => { ctx.globalAlpha = al * fade; ctx.fillStyle = c; ctx.beginPath(); ctx.moveTo(-L / 2 - m * 0.05, -hh * 0.4); ctx.lineTo(x, -hh); ctx.lineTo(x + m * 0.12, 0); ctx.lineTo(x, hh); ctx.lineTo(-L / 2 - m * 0.05, hh * 0.4); ctx.closePath(); ctx.fill(); };
      line(m * 0.026, S.mid, 0.35); line(m * 0.013, S.hot, 0.8); line(m * 0.006, '#fff', 1);
    }
    // Éclats le long de la coupe.
    if (t > COVER[1] - 0.02) for (const c of S.chips) {
      const q = seg(t, COVER[1] - 0.02, COVER[1] - 0.02 + c.k);
      if (q >= 1) continue;
      ctx.save();
      ctx.translate(c.x + m * 0.12 * q, c.up * c.d * out(q));
      ctx.rotate(c.spin * q);
      ctx.globalAlpha = 1 - q * q;
      ctx.fillStyle = c.c;
      shard(ctx, c.s * (1 - 0.4 * q));
      ctx.restore();
    }
    ctx.restore();
    ctx.globalAlpha = 1;
  }

  function draw(ctx, w, h, t, colors) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, w, h);
    if (t <= 0 || t >= 1) return;
    const S = prepare(w, h, colors);
    if (t < COVER[0]) {
      colored(ctx, S, w, h, t, 0.0, 0.2, S.hot);
      colored(ctx, S, w, h, t, 0.035, 0.2);
      ctx.fillStyle = S.bg;
      sweep(ctx, S, w, h, t, (r) => r.b, 0.08, 0.195);
      blades(ctx, S, w, h, t);
      covered(ctx, S, w, h, t);
    } else if (t < 0.93) {
      // Secousse d'impact : le fond plein reste fixe, seul le décor bouge.
      const x = S.scene.getContext('2d'), k = t > HIT ? Math.pow(1 - seg(t, HIT, HIT + 0.09), 2) * S.m * 0.016 : 0;
      x.setTransform(1, 0, 0, 1, 0, 0);
      x.globalAlpha = 1;
      x.fillStyle = S.bg;
      x.fillRect(0, 0, w, h);
      x.translate(Math.sin(t * 900) * k, Math.cos(t * 700) * k);
      covered(x, S, w, h, t);
      if (t <= COVER[1]) ctx.drawImage(S.scene, 0, 0);
      split(ctx, S, w, h, t);
    }
    burst(ctx, S, w, h, t);
  }

  // Pixels vides du WebM : le violet des bords, pour des contours sans liseré sombre.
  root.Stinger.define('ngp', { fps: FPS, frames: FRAMES, pointMs: POINT_MS, cover: COVER, load, prepare, draw, edge: (c) => root.NgpArt.mid(c.accent, c.accent2) });
})(self);
