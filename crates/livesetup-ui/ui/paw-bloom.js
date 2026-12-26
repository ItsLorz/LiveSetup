/* LiveSetup — transition « Paw Stamp & Bloom » du look Girly.
   1. une grosse patte rose tamponne le centre de l'écran, avec un ressort ; cœurs et étoiles jaillissent ;
   2. elle s'ouvre en fleur : un pétale lavande puis un pétale rose pastel balaient tout l'écran, décor de
      pattes et d'oreilles en relief ; la scène change là, sous la patte qui rebondit une fois ;
   3. la fleur se referme doucement sur la patte, qui disparaît d'un petit bond.
   Décor et patte (girly-art.js) sont dessinés une fois à la taille affichée, puis seulement déplacés. */
(function (root) {
  'use strict';
  const FPS = 60, FRAMES = 84;             // 1,4 s
  const POINT_MS = 660;                    // changement de scène, écran entièrement couvert
  const COVER = [0.37, 0.6];
  const HIT = POINT_MS / ((FRAMES / FPS) * 1000), LAND = 0.1, PETALS = 9;

  const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const inOut = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);
  const out = (x) => 1 - Math.pow(1 - x, 3);
  // Ressort amorti : dépasse, revient, se pose.
  const spring = (x) => (x <= 0 ? 0 : x >= 1 ? 1 : 1 - Math.exp(-6.2 * x) * Math.cos(13 * x));

  let set = null;
  function prepare(w, h, colors) {
    const key = `${w}x${h}|${colors.accent}|${colors.accent2}|${colors.bg}`;
    if (set && set.key === key) return set;
    const A = root.GirlyArt, T = A.tints(colors), m = Math.min(w, h), R = Math.hypot(w, h) / 2;

    // Décor de l'écran couvert : dégradé pastel, pois, pattes et oreilles en relief dans les coins.
    const scene = A.surface(w, h), x = scene.getContext('2d'), g = x.createLinearGradient(0, 0, w, h);
    g.addColorStop(0, T.p0); g.addColorStop(0.5, T.p1); g.addColorStop(1, T.l1);
    x.fillStyle = g; x.fillRect(0, 0, w, h);
    x.fillStyle = 'rgba(255,255,255,.6)';
    const step = m * 0.062;
    for (let j = 0, py = step / 2; py < h; py += step / 2, j++) for (let px = (j % 2) * (step / 2) + step / 4; px < w; px += step) { x.beginPath(); x.arc(px, py, m * (j % 2 ? 0.0022 : 0.0036), 0, 7); x.fill(); }
    const glow = x.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, R * 0.8);
    glow.addColorStop(0, 'rgba(255,255,255,.85)'); glow.addColorStop(1, 'rgba(255,255,255,0)');
    x.fillStyle = glow; x.fillRect(0, 0, w, h);
    const at = (px, py, r, fn) => { x.save(); x.translate(px, py); x.rotate(r); fn(); x.restore(); };
    const carve = (s) => A.carved(x, 'paw', s, T.p2, A.rgba(T.deep, 0.5), 'rgba(255,255,255,.95)');
    at(m * 0.16, m * 0.14, -0.4, () => carve(m * 0.5)); at(w - m * 0.17, h - m * 0.14, -0.34, () => carve(m * 0.55));
    at(w - m * 0.1, m * 0.08, -2.36, () => A.ear(x, m * 0.52, T)); at(m * 0.13, h - m * 0.08, 0.42, () => A.ear(x, m * 0.52, T));

    // Grosse patte bombée, et petits éléments projetés.
    const s = m * 0.6, paw = A.sprite(s, 0.16, (c) => A.puffy(c, 'paw', s, A.mix(T.a, '#FFFFFF', 0.42), T.a, { line: '#FFFFFF', width: 9, shadow: A.rgba(T.deep, 0.5), shade: A.rgba(T.deep, 0.55) }));
    const small = m * 0.085, bit = (kind, top, low) => A.sprite(small, 0.16, (c) => A.puffy(c, kind, small, top, low, { line: '#FFFFFF', width: 9 }));
    const bits = [bit('heart', A.mix(T.a, '#FFFFFF', 0.3), T.a), bit('star', '#FFFFFF', T.l2), bit('heart', T.p0, T.p3), bit('star', '#FFF2B8', '#FFC23D'), bit('paw', '#FFFFFF', T.p2)];
    const r = A.random(17);
    // Éclats du tampon, puis couronne qui suit le bord de la fleur.
    const pop = Array.from({ length: 22 }, (_, i) => ({ a: (i / 22) * Math.PI * 2 + r() * 0.3, d: m * (0.34 + 0.3 * r()), s: 0.5 + 0.8 * r(), spin: (r() - 0.5) * 4, i: i % 5 }));
    const crown = Array.from({ length: 34 }, (_, i) => ({ a: (i / 34) * Math.PI * 2 + r() * 0.16, k: 0.93 + 0.13 * r(), s: 0.7 + 0.9 * r(), spin: (r() - 0.5) * 5, i: i % 5 }));
    const drift = Array.from({ length: 26 }, () => ({ x: r(), y: r(), s: 0.45 + 0.8 * r(), v: 0.1 + 0.22 * r(), spin: (r() - 0.5) * 3, i: Math.floor(r() * 5) }));
    return (set = { key, T, A, m, R, scene, paw, bits, pop, crown, drift });
  }

  // Fleur : cercle aux bords festonnés.
  function flower(ctx, cx, cy, r, turn) {
    ctx.beginPath();
    for (let i = 0; i <= 180; i++) {
      const a = (i / 180) * Math.PI * 2, q = r * (1 - 0.055 + 0.055 * Math.abs(Math.sin((PETALS * a) / 2 + turn)) * 2 - 0.055);
      ctx[i ? 'lineTo' : 'moveTo'](cx + Math.cos(a) * q, cy + Math.sin(a) * q);
    }
    ctx.closePath();
  }
  function stamp(ctx, img, x, y, k, rot, alpha) {
    if (k <= 0 || alpha <= 0) return;
    ctx.save();
    ctx.translate(x, y); ctx.rotate(rot); ctx.scale(k, k);
    ctx.globalAlpha = alpha;
    ctx.drawImage(img, -img.width / 2, -img.height / 2);
    ctx.restore();
  }

  // Écran couvert : décor, petits éléments qui flottent.
  function garden(ctx, S, w, h, t) {
    const z = 1.02 + 0.05 * seg(t, 0.2, 1);
    ctx.drawImage(S.scene, (w - w * z) / 2, (h - h * z) / 2, w * z, h * z);
    for (const d of S.drift) stamp(ctx, S.bits[d.i], d.x * w, ((((d.y - d.v * t) % 1) + 1) % 1) * h, d.s, d.spin * t, 0.85);
  }

  function draw(ctx, w, h, t, colors) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, w, h);
    if (t <= 0 || t >= 1) return;
    const S = prepare(w, h, colors), { T, m, R } = S, cx = w / 2, cy = h / 2, full = R * 1.2, turn = t * 2.2;

    // Rayon de la fleur : ouverture, écran couvert, fermeture.
    const open = seg(t, 0.17, COVER[0]), shut = seg(t, COVER[1], 0.92);
    const rad = t < COVER[1] ? full * Math.pow(open, 1.7) : m * 0.2 + (full - m * 0.2) * (1 - inOut(shut));
    const alive = t >= 0.17 && shut < 1, covered = t >= COVER[0] && t <= COVER[1];
    if (covered) garden(ctx, S, w, h, t);
    else if (alive) {
      // Trois pétales superposés : lavande, blanc, puis le décor.
      const lead = t < COVER[1] ? [m * 0.13, m * 0.045] : [m * 0.075, m * 0.028], f = Math.min(1, rad / (m * 0.3));
      ctx.fillStyle = T.l2; flower(ctx, cx, cy, rad + lead[0] * f, -turn * 0.7); ctx.fill();
      ctx.fillStyle = T.p3; flower(ctx, cx, cy, rad + (lead[0] + lead[1]) * 0.5 * f, turn * 0.4 + 0.6); ctx.fill();
      ctx.fillStyle = '#FFFFFF'; flower(ctx, cx, cy, rad + lead[1] * f * 0.6, turn); ctx.fill();
      ctx.save(); flower(ctx, cx, cy, rad, turn); ctx.clip(); garden(ctx, S, w, h, t); ctx.restore();
      // Étoiles et cœurs portés par le bord.
      const a = Math.min(1, rad / (m * 0.35)) * (1 - seg(shut, 0.82, 1));
      for (const c of S.crown) stamp(ctx, S.bits[c.i], cx + Math.cos(c.a + t * 0.5) * (rad + lead[0]) * c.k, cy + Math.sin(c.a + t * 0.5) * (rad + lead[0]) * c.k, c.s, c.spin * t * 3, a);
    }

    // Onde du tampon.
    const o = seg(t, LAND, LAND + 0.16);
    if (o > 0 && o < 1) { ctx.globalAlpha = (1 - o) * 0.9; ctx.lineWidth = m * 0.035 * (1 - o) + 1; ctx.strokeStyle = '#FFFFFF'; flower(ctx, cx, cy, m * (0.3 + 0.34 * out(o)), 0.4); ctx.stroke(); ctx.globalAlpha = 1; }
    if (t > LAND) for (const p of S.pop) {
      const k = seg(t, LAND, LAND + 0.3);
      if (k < 1) stamp(ctx, S.bits[p.i], cx + Math.cos(p.a) * (m * 0.18 + p.d * out(k)), cy + Math.sin(p.a) * (m * 0.18 + p.d * out(k)) + m * 0.06 * k * k, p.s, p.spin * k, 1 - k * k * k);
    }

    // Patte : arrive en ressort, rebondit à la coupure, s'en va après une petite prise d'élan.
    const come = spring(seg(t, 0, 0.3)), beat = Math.sin(Math.PI * seg(t, HIT - 0.05, HIT + 0.09)) * 0.12, bye = seg(t, 0.87, 0.985);
    const leave = bye < 0.35 ? 1 + 0.12 * Math.sin((Math.PI / 2) * (bye / 0.35)) : 1.12 * Math.max(0, 1 - Math.pow((bye - 0.35) / 0.65, 1.8));
    const size = come * (1 + 0.16 * inOut(open) - 0.16 * inOut(shut) + beat) * leave;
    stamp(ctx, S.paw, cx, cy, size, -0.5 * (1 - Math.min(1, come)) - 0.1 + 0.2 * seg(t, HIT, 0.95) - 0.6 * bye * bye, 1);
  }

  // Pixels vides du WebM : le rose pastel des bords, pour des contours sans liseré sombre.
  root.Stinger.define('paw', { fps: FPS, frames: FRAMES, pointMs: POINT_MS, cover: COVER, prepare, draw, edge: (c) => root.GirlyArt.tints(c).p1 });
})(self);
