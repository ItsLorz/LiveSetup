/* LiveSetup — transition « Neon Ribbon Swipe » du look Relax Deluxe (registre et minutage : stinger.js). */
(function (root) {
  'use strict';
  const FPS = 60, FRAMES = 84;             // 1,4 s
  const POINT_MS = 620;            // milieu de la plage entièrement couverte (images 24 à 49)
  const COVER = [0.4, 0.6];                // part de la durée où aucun pixel de la scène n'est visible
  const ANGLE = (62 * Math.PI) / 180;      // direction des rubans, vers le bas à droite

  const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
  const seg = (t, a, b) => clamp((t - a) / (b - a));
  const inOut = (x) => (1 - Math.cos(Math.PI * x)) / 2;
  const out = (x) => 1 - Math.pow(1 - x, 3);
  const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.substr(i, 2), 16));
  const mix = (a, b, k) => a.map((v, i) => Math.round(v + (b[i] - v) * k));
  const css = (c, a = 1) => `rgba(${c[0]},${c[1]},${c[2]},${a})`;

  // t : 0 → 1. couleurs : { accent, accent2, bg } en #RRGGBB. Le fond du canevas reste transparent.
  function draw(ctx, w, h, t, colors) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    if (t <= 0 || t >= 1) return;
    const accent = rgb(colors.accent), bg = rgb(colors.bg), m = Math.min(w, h);
    const cos = Math.cos(ANGLE), sin = Math.sin(ANGLE);
    // Repère : s le long des rubans, l en travers (positif vers le haut à droite).
    const S = (w / 2) * cos + (h / 2) * sin, L = (w / 2) * sin + (h / 2) * cos;
    const at = (s, l) => [w / 2 + s * cos + l * sin, h / 2 + s * sin - l * cos];
    const W = m * 0.05, pitch = m * 0.068, glow = W * 1.7;

    // Ouverture : les deux moitiés du volet s'écartent, bordées par les rubans.
    const open = inOut(seg(t, COVER[1], 0.985));
    const gap = open * (L + pitch + glow);
    const bend = [-0.62, -0.1 - 0.5 * open, 0.1 + 0.5 * open, 0.42];
    const side = [-1, -1, 1, 1], offset = [-1.5, -0.5, 0.5, 1.5];
    const from = -S - m * 0.12, to = S + m * 0.12;
    const lateral = (i, s) => {
      const k = Math.max(0, (s - S * (i === 0 ? -0.15 : 0.05)) / S);
      // Rubans intérieurs parallèles tant que le volet est fermé, puis ils s'arrondissent.
      const curve = i === 1 || i === 2 ? bend[i] * open : bend[i];
      return offset[i] * pitch + side[i] * gap + curve * m * k * k;
    };
    const poly = (points) => { ctx.beginPath(); points.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); };
    const N = 36, step = (i) => from + ((to - from) * i) / N;

    // ── Volet sombre ──
    const [gx0, gy0] = at(0, -L), [gx1, gy1] = at(0, L);
    const veil = ctx.createLinearGradient(gx0, gy0, gx1, gy1);
    veil.addColorStop(0, css(bg));
    veil.addColorStop(0.5, css(mix(bg, accent, 0.1)));
    veil.addColorStop(1, css(mix(bg, accent, 0.03)));
    ctx.fillStyle = veil;
    if (t < COVER[0]) {
      // Entrée : l'arête, légèrement courbe, descend en diagonale depuis le coin haut gauche.
      const s0 = -S - m * 0.02 + (2 * S + m * 0.16) * inOut(seg(t, 0, COVER[0]));
      const edge = [];
      for (let i = 0; i <= N; i++) { const l = -L * 1.1 + (2.2 * L * i) / N; edge.push(at(s0 - m * 0.07 * Math.pow(l / L, 2), l)); }
      poly([...edge, at(-S * 1.5, L * 1.1), at(-S * 1.5, -L * 1.1)]);
      ctx.closePath();
      ctx.fill();
      ctx.lineCap = 'butt';
      for (const [width, a] of [[0.05, 0.05], [0.028, 0.1], [0.013, 0.22], [0.0045, 1]]) {
        poly(edge);
        ctx.lineWidth = m * width;
        ctx.strokeStyle = css(accent, a);
        ctx.stroke();
      }
    } else if (open <= 0) {
      ctx.fillRect(0, 0, w, h);
    } else {
      // Sortie : chaque moitié s'arrête sous son ruban intérieur ; au départ les deux se touchent.
      const k = clamp(gap / (pitch * 1.5));
      for (const i of [1, 2]) {
        const lip = [];
        for (let j = 0; j <= N; j++) { const s = step(j), own = lateral(i, s), mid = (lateral(1, s) + lateral(2, s)) / 2; lip.push(at(s, mid + (own - mid) * k)); }
        const far = side[i] * (L + pitch) * 2.4;
        poly([...lip, at(to, far), at(from, far)]);
        ctx.closePath();
        ctx.fill();
      }
    }

    // ── Rubans néon : halo en passes larges et légères (aucun flou coûteux), puis la matière ──
    const light = mix(accent, [255, 255, 255], 0.32), deep = mix(accent, bg, 0.16);
    ctx.lineJoin = 'round';
    for (let i = 0; i < 4; i++) {
      const start = 0.09 + i * 0.045, head = from + (to - from + glow) * out(seg(t, start, start + 0.34));
      if (head <= from) continue;
      const pts = [];
      for (let j = 0; j <= N; j++) { const s = Math.min(head, step(j)); pts.push(at(s, lateral(i, s))); if (s >= head) break; }
      if (pts.length < 2) continue;
      ctx.lineCap = 'butt';
      for (const [k, a] of [[3.4, 0.035], [2.6, 0.06], [2, 0.1], [1.5, 0.18], [1.18, 0.34]]) {
        poly(pts);
        ctx.lineWidth = W * k;
        ctx.strokeStyle = css(accent, a);
        ctx.stroke();
      }
      const [x0, y0] = at(from, 0), [x1, y1] = at(to, 0);
      const body = ctx.createLinearGradient(x0, y0, x1, y1);
      body.addColorStop(0, css(deep));
      body.addColorStop(0.35 + 0.3 * t, css(light));
      body.addColorStop(1, css(accent));
      poly(pts);
      ctx.lineWidth = W;
      ctx.strokeStyle = body;
      ctx.stroke();
    }
  }

  root.Stinger.define('ribbon', { fps: FPS, frames: FRAMES, pointMs: POINT_MS, cover: COVER, draw, edge: (c) => c.accent });
})(self);
