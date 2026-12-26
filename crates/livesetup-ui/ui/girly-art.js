/* LiveSetup — look « Girly » : formes (patte, oreille, cœur, étoile, éclat), relief « papier découpé »
   et teintes pastel. Tout part des deux couleurs choisies dans LiveSetup : les changer recolore le look.
   Partagé par les pages (theme.js) et la transition (paw-bloom.js) : le fichier de l'interface et celui
   du look sont identiques (contrôlé par un test Rust). Fonctionne aussi dans un Worker. */
(function (root) {
  'use strict';
  const hex = (h) => [1, 3, 5].map((i) => parseInt(h.substr(i, 2), 16));
  const mix = (a, b, t) => { const p = hex(a), q = hex(b); return '#' + p.map((v, i) => Math.round(v + (q[i] - v) * t).toString(16).padStart(2, '0')).join(''); };
  const rgba = (h, a) => `rgba(${hex(h)},${a})`;
  const CREAM = '#FFF9FB';

  // Couleurs dérivées : pastels, contour framboise foncé, prune des panneaux.
  function tints(c) {
    const { accent: a, accent2: b, bg } = c;
    return {
      a, b, bg, cream: CREAM,
      p0: mix(a, '#FFFFFF', 0.84), p1: mix(a, '#FFFFFF', 0.72), p2: mix(a, '#FFFFFF', 0.58), p3: mix(a, '#FFFFFF', 0.4),
      l1: mix(b, '#FFFFFF', 0.7), l2: mix(b, '#FFFFFF', 0.45),
      ink: mix(a, bg, 0.52), deep: mix(a, bg, 0.28),
    };
  }

  // Suite pseudo-aléatoire : même décor à chaque ouverture.
  const random = (seed) => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const surface = (w, h) => {
    w = Math.max(1, Math.round(w)); h = Math.max(1, Math.round(h));
    if (typeof document === 'undefined') return new OffscreenCanvas(w, h);
    const c = document.createElement('canvas'); c.width = w; c.height = h; return c;
  };

  // ── Formes, dans un carré de 100 centré sur 0 ─────────────────────────────
  const path = (d) => new Path2D(d);
  const SHAPES = {};
  function shape(kind) {
    if (SHAPES[kind]) return SHAPES[kind];
    let p;
    if (kind === 'paw') {
      p = path('M0 1C15 1 23 11 30 20C39 31 35 46 20 46C11 46 7 42 0 42C-7 42 -11 46 -20 46C-35 46 -39 31 -30 20C-23 11 -15 1 0 1Z');
      for (const [x, y, rx, ry, r] of [[-36, -3, 10, 13.5, -0.42], [-14, -26, 10.8, 15.5, -0.13], [14, -26, 10.8, 15.5, 0.13], [36, -3, 10, 13.5, 0.42]]) { const e = new Path2D(); e.ellipse(x, y, rx, ry, r, 0, Math.PI * 2); p.addPath(e); }
    } else if (kind === 'ear') p = path('M-47 50C-45 8 -30 -30 -9 -46C-3 -50 3 -50 9 -46C30 -30 45 8 47 50Z');
    else if (kind === 'earIn') p = path('M-28 50C-27 20 -17 -6 -5 -17C-2 -20 2 -20 5 -17C17 -6 27 20 28 50Z');
    else if (kind === 'heart') p = path('M0 43C-54 8 -48 -40 -21 -40C-9 -40 -3 -33 0 -26C3 -33 9 -40 21 -40C48 -40 54 8 0 43Z');
    else if (kind === 'spark') p = path('M0 -50C4 -13 13 -4 50 0C13 4 4 13 0 50C-4 13 -13 4 -50 0C-13 -4 -4 -13 0 -50Z');
    else { // étoile aux pointes rondes
      p = new Path2D();
      const at = (i) => { const r = i % 2 ? 24 : 47, a = -Math.PI / 2 + (i * Math.PI) / 5; return [r * Math.cos(a), r * Math.sin(a)]; };
      const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
      p.moveTo(...mid(at(9), at(0)));
      for (let i = 0; i < 10; i++) p.arcTo(...at(i), ...mid(at(i), at((i + 1) % 10)), i % 2 ? 5 : 9);
      p.closePath();
    }
    return (SHAPES[kind] = p);
  }

  // Ombre à l'intérieur d'une forme : une plaque percée de la forme projette son ombre dans le trou.
  // Les ombres d'un canevas ignorent l'échelle du dessin : cotes données en pixels.
  function inner(x, p, color, blur, dx, dy) {
    const plate = new Path2D();
    plate.rect(-400, -400, 800, 800);
    plate.addPath(p);
    x.save();
    x.clip(p);
    x.shadowColor = color; x.shadowBlur = blur; x.shadowOffsetX = dx; x.shadowOffsetY = dy;
    x.fillStyle = color;
    x.fill(plate, 'evenodd');
    x.restore();
  }

  // Forme découpée dans le papier du fond : creuse, ombre en haut, arête claire en bas.
  function carved(x, kind, s, tone, shade, light) {
    const p = shape(kind);
    x.save();
    x.scale(s / 100, s / 100);
    x.shadowColor = light; x.shadowBlur = s * 0.012; x.shadowOffsetX = s * 0.008; x.shadowOffsetY = s * 0.018;
    x.fillStyle = tone; x.fill(p);
    x.shadowColor = 'transparent';
    inner(x, p, shade, s * 0.075, s * 0.018, s * 0.042);
    x.restore();
  }

  // Forme bombée : ombre portée, dégradé, reflet en haut, ombre propre en bas, contour facultatif.
  function puffy(x, kind, s, top, low, o) {
    const p = shape(kind);
    o = o || {};
    x.save();
    x.scale(s / 100, s / 100);
    if (o.shadow) { x.shadowColor = o.shadow; x.shadowBlur = s * 0.09; x.shadowOffsetY = s * 0.05; }
    if (o.line) { x.lineJoin = 'round'; x.lineWidth = o.width || 10; x.strokeStyle = o.line; x.stroke(p); x.shadowColor = 'transparent'; }
    const g = x.createLinearGradient(0, -50, 0, 50);
    g.addColorStop(0, top); g.addColorStop(1, low);
    x.fillStyle = g; x.fill(p);
    x.shadowColor = 'transparent';
    if (o.shade) inner(x, p, o.shade, s * 0.06, 0, -s * 0.035);
    inner(x, p, 'rgba(255,255,255,.75)', s * 0.035, s * 0.008, s * 0.024);
    x.restore();
  }

  // Oreille de chat : fourrure, intérieur plus clair, base coupée droite.
  function ear(x, s, t, o) {
    o = Object.assign({ top: t.p2, low: t.p1, in0: mix(t.a, '#FFFFFF', 0.28), in1: t.p2, line: '', shadow: rgba(t.deep, 0.28) }, o);
    puffy(x, 'ear', s, o.top, o.low, { shadow: o.shadow, line: o.line, width: o.width, shade: rgba(t.a, 0.35) });
    x.save();
    x.scale(s / 100, s / 100);
    const p = shape('earIn'), g = x.createLinearGradient(0, -20, 0, 50);
    g.addColorStop(0, o.in0); g.addColorStop(1, o.in1);
    x.fillStyle = g; x.fill(p);
    inner(x, p, rgba(t.deep, 0.42), s * 0.05, s * 0.01, s * 0.03);
    x.restore();
  }

  // Dessin posé au centre de son propre canevas, avec la marge de l'ombre. pad : part de la taille.
  function sprite(s, pad, draw) {
    const c = surface(s * (1 + 2 * pad), s * (1 + 2 * pad)), x = c.getContext('2d');
    x.translate(c.width / 2, c.height / 2);
    draw(x, s);
    return c;
  }

  // Cadre webcam : [part du petit côté, min px, max px]. Mêmes nombres que « girly » dans camframe.rs.
  const CAM = { inset: [0.034, 4, 24], head: [0.115, 14, 70], corner: [0.115, 12, 72] };

  root.GirlyArt = { hex, mix, rgba, tints, random, surface, shape, inner, carved, puffy, ear, sprite, CAM, CREAM };
})(self);
