// LiveSetup — fabrique la police « LiveSetup Wide » (capitales larges, carrées, futuristes) du look
// Black and White. Dessin original : chaque lettre est décrite ci-dessous par ses traits, puis
// convertie en contours TrueType. Aucune police tierce, aucun téléchargement.
//
//   node scripts/make-wide-font.mjs        → templates/overlays/black-white/font.css (données intégrées)
//
// Repère : hauteur de capitale 700, ligne de base 0, traits donnés au centre. « r » : rayon des angles.
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';

const UPM = 1000, CAP = 700, ASC = 960, DESC = -240;

// Une lettre : (h) => { w: largeur du dessin, s: traits }. h = demi-épaisseur du trait.
// Trait : { p: points, r: rayon (0 = angle vif), c: fermé } ; contour plein : { f: points }.
const L = (p, r = 0, c = false) => ({ p, r, c });
const box = (x0, y0, x1, y1) => ({ f: [[x0, y0], [x0, y1], [x1, y1], [x1, y0]] });
function letters(h) {
  const b = h, t = CAP - h, m = CAP / 2, R = 120, W = 660, l = h, r = W - h;
  const G = {
    A: { w: 700, s: [L([[0 + h * 0.95, 0], [350 - h * 0.35, t], [350 + h * 0.35, t], [700 - h * 0.95, 0]]), L([[190, 190], [510, 190]])], flat: true },
    B: { w: W, s: [L([[l, b], [r, b], [r, m], [l, m]], R * 0.75), L([[l, m], [r - 24, m], [r - 24, t], [l, t]], R * 0.75), L([[l, 0], [l, CAP]])] },
    C: { w: W, s: [L([[W, b], [l, b], [l, t], [W, t]], R)] },
    D: { w: W, s: [L([[l, b], [r, b], [r, t], [l, t]], R * 1.15), L([[l, 0], [l, CAP]])] },
    E: { w: 620, s: [L([[620, b], [l, b], [l, t], [620, t]], R * 0.5), L([[l, m], [560, m]])] },
    F: { w: 600, s: [L([[l, 0], [l, t], [600, t]], R * 0.5), L([[l, m], [540, m]])] },
    G: { w: W, s: [L([[W, t], [l, t], [l, b], [r, b], [r, m - 10], [350, m - 10]], R)] },
    H: { w: W, s: [L([[l, 0], [l, CAP]]), L([[r, 0], [r, CAP]]), L([[l, m], [r, m]])] },
    I: { w: 2 * h, s: [L([[l, 0], [l, CAP]])] },
    J: { w: 600, s: [L([[0, b], [600 - h, b], [600 - h, CAP]], R)] },
    K: { w: 650, s: [L([[l, 0], [l, CAP]]), L([[l, m], [250, m], [650 - h * 1.1, CAP]], 0), L([[250, m], [650 - h * 1.1, 0]])], cut: true },
    L: { w: 600, s: [L([[l, CAP], [l, b], [600, b]], R * 0.5)] },
    M: { w: 820, s: [box(0, 0, 2 * h, CAP), box(820 - 2 * h, 0, 820, CAP), { f: [[0, CAP], [2.4 * h, CAP], [410 + h, 200], [410 - h, 200]] }, { f: [[820, CAP], [820 - 2.4 * h, CAP], [410 - h, 200], [410 + h, 200]] }] },
    N: { w: 690, s: [L([[l, 0], [l, CAP]]), L([[690 - h, 0], [690 - h, CAP]]), { f: [[0, CAP], [2.5 * h, CAP], [690, 0], [690 - 2.5 * h, 0]] }] },
    O: { w: W + 20, s: [L([[l, b], [r + 20, b], [r + 20, t], [l, t]], R, true)] },
    P: { w: W, s: [L([[l, 0], [l, t], [r, t], [r, 235], [l, 235]], R * 0.95)], sq: true },
    Q: { w: W + 20, s: [L([[l, b], [r + 20, b], [r + 20, t], [l, t]], R, true), { f: [[420, 210], [420 + 2.3 * h, 210], [740, -60], [740 - 2.3 * h, -60]] }] },
    R: { w: W, s: [L([[l, 0], [l, t], [r, t], [r, 245], [l, 245]], R * 0.95), { f: [[300, 245], [300 + 2.7 * h, 245], [670, 0], [670 - 2.7 * h, 0]] }] },
    S: { w: W, s: [L([[W - 14, t], [l, t], [l, m], [r, m], [r, b], [14, b]], R * 0.9)] },
    T: { w: 640, s: [L([[0, t], [640, t]]), L([[320, 0], [320, CAP]])] },
    U: { w: W + 10, s: [L([[l, CAP], [l, b], [r + 10, b], [r + 10, CAP]], R)] },
    V: { w: 700, s: [L([[h * 0.95, CAP], [350 - h * 0.35, b], [350 + h * 0.35, b], [700 - h * 0.95, CAP]])], flat: true },
    W: { w: 980, s: [0, 1].flatMap((k) => { const x = (v) => (k ? 980 - v : v); return [{ f: [[x(0), CAP], [x(2.2 * h), CAP], [x(240 + 1.1 * h), 0], [x(240 - 1.1 * h), 0]] }, { f: [[x(490 - 1.1 * h), 560], [x(490 + 1.1 * h), 560], [x(240 + 1.1 * h), 0], [x(240 - 1.1 * h), 0]] }]; }) },
    X: { w: 680, s: [{ f: [[0, CAP], [2.6 * h, CAP], [680, 0], [680 - 2.6 * h, 0]] }, { f: [[680, CAP], [680 - 2.6 * h, CAP], [0, 0], [2.6 * h, 0]] }] },
    Y: { w: 680, s: [L([[340, 0], [340, 300]]), { f: [[0, CAP], [2.6 * h, CAP], [340 + 1.05 * h, 260], [340 - 1.05 * h, 260]] }, { f: [[680, CAP], [680 - 2.6 * h, CAP], [340 - 1.05 * h, 260], [340 + 1.05 * h, 260]] }] },
    Z: { w: 650, s: [box(0, CAP - 2 * h, 650, CAP), box(0, 0, 650, 2 * h), { f: [[650 - 3 * h, CAP - h], [650, CAP - h], [3 * h, h], [0, h]] }] },
    // Chiffres : même chasse, le compte à rebours ne bouge pas.
    0: { w: 620, s: [L([[l, b], [620 - h, b], [620 - h, t], [l, t]], R, true)] },
    1: { w: 620, s: [L([[130, t], [330, t], [330, 0]], 0)] },
    2: { w: 620, s: [L([[0, t], [620 - h, t], [620 - h, m], [l, m], [l, b], [620, b]], R * 0.85)] },
    3: { w: 620, s: [L([[0, t], [620 - h, t], [620 - h, b], [0, b]], R * 0.85), L([[130, m], [620 - h, m]])] },
    4: { w: 620, s: [L([[l, CAP], [l, 235], [620, 235]], R * 0.4), L([[470, 0], [470, 470]])] },
    5: { w: 620, s: [L([[600, t], [l, t], [l, 330]], 0), L([[0, m + 30], [620 - h, m + 30], [620 - h, b], [0, b]], R * 0.85)] },
    6: { w: 620, s: [L([[590, t], [l, t], [l, b], [620 - h, b], [620 - h, m], [l, m]], R * 0.85)] },
    7: { w: 620, s: [box(0, CAP - 2 * h, 620, CAP), { f: [[620, CAP - h], [620 - 2.6 * h, CAP - h], [150, 0], [150 + 2.4 * h, 0]] }] },
    8: { w: 620, s: [L([[l, b], [620 - h, b], [620 - h, t], [l, t]], R * 0.85, true), L([[l, m], [620 - h, m]])] },
    9: { w: 620, s: [L([[620 - h, m], [l, m], [l, t], [620 - h, t], [620 - h, b], [30, b]], R * 0.85)] },
  };
  const d = 2 * h * 1.05; // point
  Object.assign(G, {
    '.': { w: d, s: [box(0, 0, d, d)] },
    ',': { w: d, s: [{ f: [[0, d], [d, d], [d, 0], [d * 0.35, -d * 0.95], [d * 0.05, -d * 0.95], [d * 0.3, 0], [0, 0]] }] },
    ':': { w: d, s: [box(0, 110, d, 110 + d), box(0, 590 - d, d, 590)] },
    ';': { w: d, s: [box(0, 590 - d, d, 590), { f: [[0, d], [d, d], [d, 0], [d * 0.35, -d * 0.95], [d * 0.05, -d * 0.95], [d * 0.3, 0], [0, 0]] }] },
    '!': { w: d, s: [box(0, 0, d, d), box(0, d * 1.45, d, CAP)] },
    '?': { w: 560, s: [L([[0, t], [560 - h, t], [560 - h, m - 10], [290, m - 10], [290, d * 1.45]], R * 0.8), box(290 - d / 2, 0, 290 + d / 2, d)] },
    "'": { w: d * 0.9, s: [{ f: [[0, CAP], [d * 0.9, CAP], [d * 0.72, CAP - 230], [d * 0.18, CAP - 230]] }] },
    '"': { w: d * 2.3, s: [box(0, CAP - 230, d * 0.85, CAP), box(d * 1.45, CAP - 230, d * 2.3, CAP)] },
    '-': { w: 340, s: [L([[0, m], [340, m]])] },
    '–': { w: 520, s: [L([[0, m], [520, m]])] },
    '—': { w: 820, s: [L([[0, m], [820, m]])] },
    _: { w: 620, s: [box(0, -2 * h, 620, 0)] },
    '/': { w: 420, s: [{ f: [[420, CAP + 40], [420 - 2.2 * h, CAP + 40], [0, -40], [2.2 * h, -40]] }] },
    '\\': { w: 420, s: [{ f: [[0, CAP + 40], [2.2 * h, CAP + 40], [420, -40], [420 - 2.2 * h, -40]] }] },
    '|': { w: 2 * h, s: [box(0, -80, 2 * h, CAP + 80)] },
    '+': { w: 460, s: [L([[0, m], [460, m]]), L([[230, m - 230], [230, m + 230]])] },
    '=': { w: 460, s: [box(0, m + h * 0.6, 460, m + h * 2.4), box(0, m - h * 2.4, 460, m - h * 0.6)] },
    '*': { w: 340, s: [L([[0, 540], [340, 540]]), L([[170, 370], [170, 710]])] },
    '×': { w: 440, s: [{ f: [[0, 130 + 1.4 * h], [1.4 * h, 130], [440, 570 - 1.4 * h], [440 - 1.4 * h, 570]] }, { f: [[440, 130 + 1.4 * h], [440 - 1.4 * h, 130], [0, 570 - 1.4 * h], [1.4 * h, 570]] }] },
    '#': { w: 640, s: [L([[200, 0], [200, CAP]]), L([[440, 0], [440, CAP]]), L([[0, 220], [640, 220]]), L([[0, 480], [640, 480]])] },
    '%': { w: 860, s: [L([[l * 0.8, 430], [300, 430], [300, t], [l * 0.8, t]], 60, true), L([[560, b], [860 - l * 0.8, b], [860 - l * 0.8, 270], [560, 270]], 60, true), { f: [[680, CAP], [680 - 2 * h, CAP], [180, 0], [180 + 2 * h, 0]] }] },
    '&': { w: 700, s: [L([[540, t], [l, t], [l, b], [560, b], [560, 380]], R * 0.8), L([[l, m], [700, m]])] },
    '@': { w: 760, s: [L([[620, b], [l, b], [l, t], [760 - h, t], [760 - h, 230], [330, 230], [330, 470], [760 - h, 470]], R * 0.7)] },
    '(': { w: 300, s: [L([[300, -50 + h], [l, -50 + h], [l, CAP + 50 - h], [300, CAP + 50 - h]], R)] },
    ')': { w: 300, s: [L([[0, -50 + h], [300 - h, -50 + h], [300 - h, CAP + 50 - h], [0, CAP + 50 - h]], R)] },
    '[': { w: 290, s: [L([[290, -50 + h], [l, -50 + h], [l, CAP + 50 - h], [290, CAP + 50 - h]])] },
    ']': { w: 290, s: [L([[0, -50 + h], [290 - h, -50 + h], [290 - h, CAP + 50 - h], [0, CAP + 50 - h]])] },
    '<': { w: 420, s: [L([[420, 590], [h * 1.6, m], [420, 110]])], cut: true },
    '>': { w: 420, s: [L([[0, 590], [420 - h * 1.6, m], [0, 110]])], cut: true },
    '•': { w: d * 1.3, s: [box(0, m - d * 0.65, d * 1.3, m + d * 0.65)] },
    '·': { w: d, s: [box(0, m - d / 2, d, m + d / 2)] },
    '…': { w: d * 4.4, s: [box(0, 0, d, d), box(d * 1.7, 0, d * 2.7, d), box(d * 3.4, 0, d * 4.4, d)] },
    '«': { w: 560, s: [L([[270, 520], [h * 1.5, m], [270, 180]]), L([[560, 520], [290 + h * 1.5, m], [560, 180]])] },
    '»': { w: 560, s: [L([[0, 520], [270 - h * 1.5, m], [0, 180]]), L([[290, 520], [560 - h * 1.5, m], [290, 180]])] },
    '€': { w: 660, s: [L([[660, b], [120 + l, b], [120 + l, t], [660, t]], R), box(0, m + h * 0.4, 520, m + h * 1.9), box(0, m - h * 1.9, 520, m - h * 0.4)] },
    $: { w: W, s: [L([[W - 14, t], [l, t], [l, m], [r, m], [r, b], [14, b]], R * 0.9), box(W / 2 - h * 0.8, -80, W / 2 + h * 0.8, CAP + 80)] },
    '°': { w: 260, s: [L([[h * 0.8, 440 + h * 0.8], [260 - h * 0.8, 440 + h * 0.8], [260 - h * 0.8, CAP - h * 0.8], [h * 0.8, CAP - h * 0.8]], 50, true)], thin: 0.8 },
    Æ: { w: 1040, s: [L([[h * 0.95, 0], [400, t], [1040, t]]), L([[560, CAP], [560, b], [1040, b]]), L([[250, 190], [560, 190]]), L([[560, m], [980, m]])], flat: true },
    Œ: { w: 1080, s: [L([[1080, b], [l, b], [l, t], [1080, t]], R), L([[600, 0], [600, CAP]]), L([[600, m], [1020, m]])] },
  });
  return G;
}

// ── Traits → contours ─────────────────────────────────────────────────────
const sub = (a, b) => [a[0] - b[0], a[1] - b[1]], len = (v) => Math.hypot(v[0], v[1]);
const unit = (v) => { const n = len(v) || 1; return [v[0] / n, v[1] / n]; };
// Arrondit les angles d'une ligne : chaque angle devient un arc de quelques segments.
function rounded(pts, r, closed) {
  if (!r) return pts;
  const out = [], n = pts.length;
  for (let i = 0; i < n; i++) {
    if (!closed && (i === 0 || i === n - 1)) { out.push(pts[i]); continue; }
    const p = pts[i], a = pts[(i - 1 + n) % n], b = pts[(i + 1) % n];
    const u = unit(sub(a, p)), v = unit(sub(b, p)), k = Math.min(r, len(sub(a, p)) / 2, len(sub(b, p)) / 2);
    const S = [p[0] + u[0] * k, p[1] + u[1] * k], E = [p[0] + v[0] * k, p[1] + v[1] * k];
    // Angle droit partout dans ce dessin : arc de cercle de centre S + v·k.
    const C = [p[0] + (u[0] + v[0]) * k, p[1] + (u[1] + v[1]) * k], N = 9;
    const a0 = Math.atan2(S[1] - C[1], S[0] - C[0]);
    let da = Math.atan2(E[1] - C[1], E[0] - C[0]) - a0;
    while (da > Math.PI) da -= 2 * Math.PI;
    while (da < -Math.PI) da += 2 * Math.PI;
    for (let j = 0; j <= N; j++) out.push([C[0] + k * Math.cos(a0 + (da * j) / N), C[1] + k * Math.sin(a0 + (da * j) / N)]);
  }
  return out;
}
// Décale la ligne de d vers sa gauche (raccords en onglet).
function offset(pts, d, closed) {
  const n = pts.length, normal = (i) => { const v = unit(sub(pts[(i + 1) % n], pts[i])); return [-v[1], v[0]]; };
  return pts.map((p, i) => {
    const first = !closed && i === 0, last = !closed && i === n - 1;
    const n1 = first ? normal(0) : normal((i - 1 + n) % n), n2 = last ? n1 : normal(i);
    const m = unit([n1[0] + n2[0], n1[1] + n2[1]]), c = Math.max(0.42, m[0] * n2[0] + m[1] * n2[1]);
    return [p[0] + (m[0] * d) / c, p[1] + (m[1] * d) / c];
  });
}
const area = (c) => c.reduce((s, p, i) => { const q = c[(i + 1) % c.length]; return s + p[0] * q[1] - q[0] * p[1]; }, 0) / 2;
const cw = (c) => (area(c) > 0 ? [...c].reverse() : c); // TrueType : plein = sens horaire
const ccw = (c) => (area(c) < 0 ? [...c].reverse() : c);
function outline(g, h) {
  const out = [];
  for (const s of g.s) {
    if (s.f) { out.push(cw(s.f)); continue; }
    const w = h * (g.thin || 1), line = rounded(s.p, s.r, s.c);
    if (s.c) out.push(cw(offset(line, area(line) > 0 ? -w : w, true)), ccw(offset(line, area(line) > 0 ? w : -w, true)));
    else {
      let band = [...offset(line, w), ...offset(line, -w).reverse()];
      // Jambes obliques : coupées net sur la ligne de base et la hauteur de capitale.
      if (g.flat || g.cut) {
        const ends = [[0, band.length - 1], [line.length - 1, line.length]];
        ends.forEach(([i, j], e) => {
          const [p, q] = e ? [line[line.length - 1], line[line.length - 2]] : [line[0], line[1]], v = sub(p, q);
          if (Math.abs(v[1]) < 1 || (p[1] !== 0 && p[1] !== CAP)) return;
          for (const k of [i, j]) { const a = band[k], dy = p[1] - a[1]; band[k] = [a[0] + (v[0] / v[1]) * dy, p[1]]; }
        });
      }
      out.push(cw(band));
    }
  }
  return out;
}

const ACCENTS = (h) => {
  const y = CAP + 60, a = h * 0.8;
  return {
    acute: (c) => [[[c - 30, y], [c + 60, y + 170], [c + 60 + 2.4 * a, y + 170], [c + 2 * a - 30, y]]],
    grave: (c) => [[[c + 30, y], [c - 60, y + 170], [c - 60 - 2.4 * a, y + 170], [c - 2 * a + 30, y]]],
    circ: (c) => [[[c - 170, y], [c - 45, y + 165], [c + 45, y + 165], [c + 170, y], [c + 170 - 2.1 * a, y], [c, y + 85], [c - 170 + 2.1 * a, y]]],
    trema: (c) => [[[c - 150, y + 20], [c - 150, y + 20 + 2 * a], [c - 150 + 2 * a, y + 20 + 2 * a], [c - 150 + 2 * a, y + 20]], [[c + 150 - 2 * a, y + 20], [c + 150 - 2 * a, y + 20 + 2 * a], [c + 150, y + 20 + 2 * a], [c + 150, y + 20]]],
    tilde: (c) => [[[c - 160, y + 20], [c - 160, y + 20 + 1.7 * a], [c + 160, y + 20 + 1.7 * a], [c + 160, y + 20]]],
    ced: (c) => [[[c - a, 0], [c + a, 0], [c + a, -90], [c - 10, -190], [c - 130, -190], [c - 130, -120], [c - a, -100]]],
  };
};
const COMPOSED = { À: 'A grave', Á: 'A acute', Â: 'A circ', Ä: 'A trema', Ã: 'A tilde', Ç: 'C ced', É: 'E acute', È: 'E grave', Ê: 'E circ', Ë: 'E trema', Í: 'I acute', Î: 'I circ', Ï: 'I trema', Ñ: 'N tilde', Ó: 'O acute', Ô: 'O circ', Ö: 'O trema', Õ: 'O tilde', Ù: 'U grave', Ú: 'U acute', Û: 'U circ', Ü: 'U trema', Ÿ: 'Y trema' };

// ── TrueType ──────────────────────────────────────────────────────────────
const u16 = (v) => [(v >> 8) & 255, v & 255], u32 = (v) => [(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255];
function font(half, name, weight, gap) {
  const raw = letters(half), glyphs = [{ ch: null, w: 500, c: [] }];
  const add = (ch, w, c, lsb = gap) => glyphs.push({ ch, w: Math.round(w + 2 * lsb), c: c.map((k) => k.map(([x, y]) => [Math.round(x + lsb), Math.round(y)])) });
  for (const ch of [' ', '\u00a0']) add(ch, 260 - 2 * gap, []);
  add('\u202f', 130 - 2 * gap, []);
  for (const [ch, g] of Object.entries(raw)) add(ch, g.w, outline(g, half), /\d/.test(ch) ? gap * 1.02 : gap);
  for (const [ch, def] of Object.entries(COMPOSED)) { const [base, acc] = def.split(' '), g = raw[base]; add(ch, g.w, [...outline(g, half), ...ACCENTS(half)[acc](g.w / 2).map(cw)]); }
  const map = new Map();
  glyphs.forEach((g, i) => {
    if (!g.ch) return;
    const c = g.ch.codePointAt(0), low = g.ch.toLowerCase();
    map.set(c, i);
    if (low.length === 1 && low !== g.ch) map.set(low.codePointAt(0), i);
  });
  for (const [a, b] of [['’', "'"], ['‘', "'"], ['“', '"'], ['”', '"'], ['‑', '-'], ['‚', ',']]) map.set(a.codePointAt(0), map.get(b.codePointAt(0)));

  // glyf + loca + hmtx
  const glyf = [], loca = [0], hmtx = [];
  let maxPts = 0, maxCt = 0;
  const all = [Infinity, Infinity, -Infinity, -Infinity];
  for (const g of glyphs) {
    const pts = g.c.flat();
    let xMin = 0;
    if (pts.length) {
      const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]), bb = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
      xMin = bb[0];
      bb.forEach((v, i) => { all[i] = i < 2 ? Math.min(all[i], v) : Math.max(all[i], v); });
      const out = [...u16(g.c.length), ...bb.flatMap((v) => u16(v & 0xffff))];
      let end = -1;
      for (const c of g.c) { end += c.length; out.push(...u16(end)); }
      out.push(0, 0);
      // Coordonnées en un octet quand c'est possible : police plus légère.
      const flags = [], xb = [], yb = [];
      let px = 0, py = 0;
      for (const [x, y] of pts) {
        let f = 1;
        const dx = x - px, dy = y - py;
        if (dx === 0) f |= 16; else if (Math.abs(dx) < 256) { f |= 2 | (dx > 0 ? 16 : 0); xb.push(Math.abs(dx)); } else xb.push(...u16(dx & 0xffff));
        if (dy === 0) f |= 32; else if (Math.abs(dy) < 256) { f |= 4 | (dy > 0 ? 32 : 0); yb.push(Math.abs(dy)); } else yb.push(...u16(dy & 0xffff));
        flags.push(f);
        px = x; py = y;
      }
      out.push(...flags, ...xb, ...yb);
      while (out.length % 4) out.push(0);
      glyf.push(...out);
      maxPts = Math.max(maxPts, pts.length);
      maxCt = Math.max(maxCt, g.c.length);
    }
    loca.push(glyf.length);
    hmtx.push(...u16(g.w), ...u16(xMin & 0xffff));
  }
  // cmap format 4 : un segment par suite de codes consécutifs vers des glyphes quelconques.
  const codes = [...map.keys()].sort((a, b) => a - b), segs = [];
  for (const c of codes) { const s = segs[segs.length - 1]; if (s && c === s.e + 1) { s.e = c; s.g.push(map.get(c)); } else segs.push({ s: c, e: c, g: [map.get(c)] }); }
  segs.push({ s: 0xffff, e: 0xffff, g: null });
  const n = segs.length, ids = [], ro = [];
  segs.forEach((s, i) => { if (!s.g) { ro.push(0); return; } ro.push(2 * (n - i) + 2 * ids.length); ids.push(...s.g); });
  const log = Math.floor(Math.log2(n)), sr = 2 * 2 ** log;
  const sub4 = [...u16(2 * n), ...u16(sr), ...u16(log), ...u16(2 * n - sr), ...segs.flatMap((s) => u16(s.e)), 0, 0, ...segs.flatMap((s) => u16(s.s)), ...segs.flatMap((s) => u16(s.g ? 0 : 1)), ...ro.flatMap(u16), ...ids.flatMap(u16)];
  const cmap = [...u16(0), ...u16(1), ...u16(3), ...u16(1), ...u32(12), ...u16(4), ...u16(sub4.length + 6), 0, 0, ...sub4];
  const names = [[1, name], [2, weight >= 700 ? 'Bold' : 'Regular'], [3, `${name} ${weight}`], [4, `${name} ${weight}`], [5, 'Version 1.0'], [6, `${name.replace(/ /g, '')}-${weight}`]];
  const str = names.map(([, v]) => [...v].flatMap((c) => u16(c.charCodeAt(0))));
  let off = 0;
  const nameT = [...u16(0), ...u16(names.length), ...u16(6 + 12 * names.length), ...names.flatMap(([id], i) => { const r = [...u16(3), ...u16(1), ...u16(0x409), ...u16(id), ...u16(str[i].length), ...u16(off)]; off += str[i].length; return r; }), ...str.flat()];
  const s16 = (v) => u16(v & 0xffff), avg = Math.round(glyphs.reduce((s, g) => s + g.w, 0) / glyphs.length), maxW = Math.max(...glyphs.map((g) => g.w));
  const bold = weight >= 700;
  const T = {
    'OS/2': [...u16(3), ...s16(avg), ...u16(weight), ...u16(7), ...u16(0), ...[650, 600, 0, 75, 650, 600, 0, 350, 2 * half, m50(), 0].flatMap(s16), ...Array(10).fill(0), ...u32(3), ...u32(0), ...u32(0), ...u32(0), ...[...'LSTP'].map((c) => c.charCodeAt(0)), ...u16(bold ? 0x20 : 0x40), ...u16(32), ...u16(Math.min(0xffff, codes[codes.length - 1])), ...s16(ASC), ...s16(DESC), ...s16(0), ...u16(ASC), ...u16(-DESC), ...u32(1), ...u32(0), ...s16(CAP), ...s16(CAP), ...u16(0), ...u16(32), ...u16(0)],
    cmap, glyf,
    head: [...u32(0x10000), ...u32(0x10000), ...u32(0), ...u32(0x5f0f3cf5), ...u16(3), ...u16(UPM), ...Array(16).fill(0), ...all.flatMap(s16), ...u16(bold ? 1 : 0), ...u16(8), ...s16(2), ...s16(1), ...s16(0)],
    hhea: [...u32(0x10000), ...s16(ASC), ...s16(DESC), ...s16(0), ...u16(maxW), ...s16(0), ...s16(0), ...s16(maxW), ...s16(1), ...s16(0), ...s16(0), ...Array(8).fill(0), ...s16(0), ...u16(glyphs.length)],
    hmtx, loca: loca.flatMap(u32),
    maxp: [...u32(0x10000), ...u16(glyphs.length), ...u16(maxPts), ...u16(maxCt), ...u16(0), ...u16(0), ...u16(2), ...Array(16).fill(0)],
    name: nameT,
    post: [...u32(0x30000), ...u32(0), ...s16(-150), ...s16(75), ...u32(0), ...Array(16).fill(0)],
  };
  function m50() { return 350; }
  const tags = Object.keys(T).sort((a, b) => (a < b ? -1 : 1)), nt = tags.length, lg = Math.floor(Math.log2(nt)), se = 16 * 2 ** lg;
  const pad = (a) => { const b = [...a]; while (b.length % 4) b.push(0); return b; };
  const sum = (a) => { let s = 0; for (let i = 0; i < a.length; i += 4) s = (s + ((a[i] << 24) | (a[i + 1] << 16) | (a[i + 2] << 8) | a[i + 3])) >>> 0; return s; };
  let at = 12 + 16 * nt;
  const dir = [...u32(0x10000), ...u16(nt), ...u16(se), ...u16(lg), ...u16(16 * nt - se)], body = [];
  let headAt = 0;
  for (const t of tags) { const p = pad(T[t]); if (t === 'head') headAt = at; dir.push(...[...t].map((c) => c.charCodeAt(0)), ...u32(sum(p)), ...u32(at), ...u32(T[t].length)); for (const v of p) body.push(v); at += p.length; }
  const file = [...dir, ...body], adj = (0xb1b0afba - sum(file)) >>> 0;
  u32(adj).forEach((v, i) => { file[headAt + 8 + i] = v; });
  return Buffer.from(file);
}

const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'templates', 'overlays', 'black-white', 'font.css');
const face = (w, buf) => `@font-face { font-family: "LiveSetup Wide"; font-weight: ${w}; font-display: block; src: url(data:font/ttf;base64,${buf.toString('base64')}) format("truetype"); }`;
const bold = font(74, 'LiveSetup Wide', 700, 58), light = font(46, 'LiveSetup Wide', 500, 70);
writeFileSync(out, `/* LiveSetup — police « LiveSetup Wide », dessinée pour ce projet. Fichier généré : ne pas éditer, lancer scripts/make-wide-font.mjs. */\n${face(500, light)}\n${face(700, bold)}\n`);
console.log(`font.css : 500 = ${light.length} octets, 700 = ${bold.length} octets`);
