// LiveSetup — fabrique la police « LiveSetup Bubble » (capitales rondes et dodues) du look Girly.
// Dessin original : chaque lettre est décrite ci-dessous par ses traits, tracés avec un gros feutre
// rond, puis convertis en contours TrueType. Aucune police tierce, aucun téléchargement.
//
//   node scripts/make-bubble-font.mjs      → templates/overlays/girly/font.css (données intégrées)
//
// Repère : hauteur de capitale 700, ligne de base 0, traits donnés au centre du feutre (h = demi-épaisseur).
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { trueType } from './true-type.mjs';

const CAP = 700, ASC = 990, DESC = -240;
const rad = (d) => (d * Math.PI) / 180;
// Arc d'ellipse, de a à z degrés (sens trigonométrique).
const arc = (cx, cy, rx, ry, a, z) => { const n = Math.max(2, Math.ceil(Math.abs(z - a) / 13)); return Array.from({ length: n + 1 }, (_, i) => { const t = rad(a + ((z - a) * i) / n); return [cx + rx * Math.cos(t), cy + ry * Math.sin(t)]; }); };
// Courbe souple passant par les points (Catmull-Rom).
const soft = (p) => { const o = []; for (let i = 0; i < p.length - 1; i++) { const a = p[i - 1] || p[i], b = p[i], c = p[i + 1], d = p[i + 2] || c; for (let k = 0; k < 7; k++) { const t = k / 7, t2 = t * t, t3 = t2 * t; o.push([0, 1].map((j) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t2 + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t3))); } } o.push(p[p.length - 1]); return o; };
const ring = (cx, cy, rx, ry, k) => ({ ring: [cx, cy, rx, ry], k }), dot = (x, y, k = 1.12) => ({ p: [[x, y], [x + 0.1, y]], k });

function letters(h) {
  const b = h, t = CAP - h, l = h, M = 352, L = (...p) => ({ p });
  // Lettre : [largeur du dessin, traits].
  const G = {
    A: [540, L([l, b], ...arc(270, 400, 270 - h, t - 400, 180, 0), [540 - h, b]), L([l, 262], [540 - h, 262])],
    B: [530, L([l, b], [l, t]), L([l, t], ...arc(285, 502, 158, t - 502, 90, -90), [l, 384]), L([l, 384], ...arc(292, (384 + b) / 2, 238 - h, (384 - b) / 2, 90, -90), [l, b])],
    C: [540, L(...arc(300, 350, 300 - h, t - 350, 48, 312))],
    D: [560, L([l, b], [l, t]), L([l, t], ...arc(250, 350, 310 - h, t - 350, 90, -90), [l, b])],
    E: [480, L([l, b], [l, t]), L([l, t], [480 - h, t]), L([l, M], [440 - h, M]), L([l, b], [480 - h, b])],
    F: [470, L([l, b], [l, t]), L([l, t], [470 - h, t]), L([l, M - 20], [430 - h, M - 20])],
    G: [570, L(...arc(300, 350, 300 - h, t - 350, 50, 352), [570 - h, 330]), L([570 - h, 322], [355, 322])],
    H: [540, L([l, b], [l, t]), L([540 - h, b], [540 - h, t]), L([l, M], [540 - h, M])],
    I: [2 * h, L([l, b], [l, t])],
    J: [440, L([440 - h, t], ...arc(228, 220, 212 - h, 220 - b, 0, -165))],
    K: [530, L([l, b], [l, t]), L([510 - h, t], [l + 30, 318]), L([l + 135, 400], [530 - h, b])],
    L: [460, L([l, t], [l, b]), L([l, b], [460 - h, b])],
    M: [700, L([l, b], [l + 14, t]), L([l + 14, t], [350, 250]), L([350, 250], [700 - h - 14, t]), L([700 - h - 14, t], [700 - h, b])],
    N: [560, L([l, b], [l, t]), L([l, t], [560 - h, b]), L([560 - h, b], [560 - h, t])],
    O: [610, ring(305, 350, 305 - h, 350 - h)],
    P: [520, L([l, b], [l, t]), L([l, t], ...arc(280, 466, 240 - h, t - 466, 90, -90), [l, 932 - t])],
    Q: [610, ring(305, 350, 305 - h, 350 - h), L([400, 215], [560, 45])],
    R: [530, L([l, b], [l, t]), L([l, t], ...arc(285, 476, 235 - h, t - 476, 90, -90), [l, 952 - t]), L([275, 952 - t], [530 - h, b])],
    S: [510, L(...soft([[500 - h, 560], [370, t - 4], [225, t - 2], [h + 6, 505], [175, 380], [345, 316], [504 - h, 195], [290, b + 2], [140, b + 8], [h - 4, 150]]))],
    T: [530, L([l, t], [530 - h, t]), L([265, t], [265, b])],
    U: [550, L([l, t], ...arc(275, 290, 275 - h, 290 - b, 180, 360), [550 - h, t])],
    V: [560, L([l, t], [280, b]), L([280, b], [560 - h, t])],
    W: [800, L([l, t], [235, b]), L([235, b], [400, 500]), L([400, 500], [565, b]), L([565, b], [800 - h, t])],
    X: [550, L([l, t], [550 - h, b]), L([550 - h, t], [l, b])],
    Y: [550, L([l, t], [275, 330]), L([550 - h, t], [275, 330]), L([275, 330], [275, b])],
    Z: [510, L([l, t], [510 - h, t]), L([510 - h, t], [l, b]), L([l, b], [510 - h, b])],
    // Chiffres : même chasse, le compte à rebours ne bouge pas.
    0: [540, ring(270, 350, 270 - h, 350 - h)],
    1: [540, L([135, 520], [290, t]), L([290, t], [290, b]), L([165, b], [415, b])],
    2: [540, L(...soft([[h + 10, 505], [165, t - 18], [285, t], [440, 540], [410, 400], [250, 230], [h + 10, b]])), L([h + 10, b], [540 - h, b])],
    3: [540, L(...arc(255, 497, 165, t - 497, 150, -90)), L([215, 374], ...arc(265, (374 + b) / 2, 265 - h, (374 - b) / 2, 90, -150))],
    4: [540, L([350, t], [h, 235]), L([h, 235], [540 - h, 235]), L([385, 420], [385, b])],
    5: [540, L([480 - h + 20, t], [140, t]), L([140, t], [h + 24, 392]), L(...soft([[h + 24, 392], [250, 432], [420, 360], [540 - h, 238], [400, 100], [240, b], [h, 150]]))],
    6: [540, ring(270, 236, 270 - h, 236 - h), L(...soft([[430, t], [280, 580], [150, 420], [h + 2, 240]]))],
    7: [540, L([h, t], [540 - h, t]), L([540 - h, t], [215, b])],
    8: [540, ring(270, 512, 172, 700 - h - 512), ring(270, 222, 270 - h, 222 - h)],
    9: [540, ring(270, 464, 270 - h, 236 - h), L(...soft([[540 - h - 2, 460], [390, 280], [260, 120], [110, b]]))],
    '.': [2.24 * h, dot(1.12 * h, 1.12 * h)],
    ',': [2.24 * h, dot(1.12 * h, 1.12 * h), { p: [[1.3 * h, h], [0.7 * h, -h]], k: 0.6 }],
    ':': [2.24 * h, dot(1.12 * h, 150), dot(1.12 * h, 500)],
    ';': [2.24 * h, dot(1.12 * h, 500), dot(1.12 * h, 1.12 * h), { p: [[1.3 * h, h], [0.7 * h, -h]], k: 0.6 }],
    '!': [2.24 * h, dot(1.12 * h, 1.12 * h), L([1.12 * h, 300], [1.12 * h, t])],
    '?': [470, L(...soft([[h, 510], [150, t - 12], [260, t], [400, 520], [340, 400], [235, 285]])), dot(235, 1.12 * h)],
    "'": [2 * h, { p: [[h, t + 10], [0.8 * h, 500]], k: 0.8 }],
    '"': [4 * h, { p: [[h, t + 10], [0.9 * h, 500]], k: 0.8 }, { p: [[3 * h, t + 10], [2.9 * h, 500]], k: 0.8 }],
    '-': [330, L([h, 330], [330 - h, 330])],
    '–': [460, L([h, 330], [460 - h, 330])],
    '—': [700, L([h, 330], [700 - h, 330])],
    _: [520, { p: [[h, -40], [520 - h, -40]], k: 0.8 }],
    '/': [430, L([h, 10], [430 - h, 690])],
    '\\': [430, L([h, 690], [430 - h, 10])],
    '|': [2 * h, L([h, -30], [h, 730])],
    '+': [440, L([h, M], [440 - h, M]), L([220, M - 220 + h], [220, M + 220 - h])],
    '=': [440, { p: [[h, 450], [440 - h, 450]], k: 0.85 }, { p: [[h, 230], [440 - h, 230]], k: 0.85 }],
    '×': [400, L([h, 480], [400 - h, 480 - (400 - 2 * h)]), L([400 - h, 480], [h, 480 - (400 - 2 * h)])],
    '#': [620, { p: [[210, b], [250, t]], k: 0.75 }, { p: [[390, b], [430, t]], k: 0.75 }, { p: [[h, 240], [600 - h, 240]], k: 0.75 }, { p: [[h + 20, 465], [620 - h, 465]], k: 0.75 }],
    '%': [720, ring(170, 535, 105, 105, 0.72), ring(550, 165, 105, 105, 0.72), { p: [[540, t], [180, b]], k: 0.8 }],
    '&': [620, L(...soft([[590 - h, b], [380, 260], [175, 470], [200, t - 10], [330, t - 4], [390, 510], [235, 390], [h + 6, 240], [170, b], [360, 100], [540, 330]]))],
    '@': [760, { p: arc(380, 330, 380 - h, 350 - h, -55, 262), k: 0.72 }, ring(370, 330, 110, 115, 0.72), { p: [[480, 440], [490, 250], [590, 220], [680, 330]], k: 0.72 }],
    '(': [290, L(...arc(330, 350, 330 - h, 390, 128, 232))],
    ')': [290, L(...arc(-40, 350, 330 - h, 390, 52, -52))],
    '[': [270, L([270 - h, 740 - h], [h, 740 - h]), L([h, 740 - h], [h, h - 40]), L([h, h - 40], [270 - h, h - 40])],
    ']': [270, L([h, 740 - h], [270 - h, 740 - h]), L([270 - h, 740 - h], [270 - h, h - 40]), L([270 - h, h - 40], [h, h - 40])],
    '<': [400, L([400 - h, 560], [h, M]), L([h, M], [400 - h, 144])],
    '>': [400, L([h, 560], [400 - h, M]), L([400 - h, M], [h, 144])],
    '•': [3 * h, dot(1.5 * h, M, 1.5)],
    '·': [2.24 * h, dot(1.12 * h, M)],
    '…': [8 * h, dot(1.12 * h, 1.12 * h), dot(4 * h, 1.12 * h), dot(6.88 * h, 1.12 * h)],
    '«': [510, { p: [[230, 500], [h, 340]], k: 0.8 }, { p: [[h, 340], [230, 180]], k: 0.8 }, { p: [[510 - h, 500], [280, 340]], k: 0.8 }, { p: [[280, 340], [510 - h, 180]], k: 0.8 }],
    '»': [510, { p: [[h, 500], [230, 340]], k: 0.8 }, { p: [[230, 340], [h, 180]], k: 0.8 }, { p: [[280, 500], [510 - h, 340]], k: 0.8 }, { p: [[510 - h, 340], [280, 180]], k: 0.8 }],
    '€': [600, L(...arc(360, 350, 360 - h - 60, t - 350, 50, 310)), { p: [[h * 0.7, 425], [400, 425]], k: 0.7 }, { p: [[h * 0.7, 275], [380, 275]], k: 0.7 }],
    '°': [260, ring(130, 580, 130 - 0.65 * h, 130 - 0.65 * h, 0.65)],
    Æ: [820, L([h, b], [330, t]), L([330, t], [820 - h, t]), L([440, t], [440, b]), L([440, b], [820 - h, b]), L([210, 230], [440, 230]), L([440, M + 20], [760 - h, M + 20])],
    Œ: [900, ring(305, 350, 305 - h, 350 - h), L([530, b], [530, t]), L([530, t], [900 - h, t]), L([530, M], [860 - h, M]), L([530, b], [900 - h, b])],
  };
  return G;
}

// ── Feutre rond → contours ────────────────────────────────────────────────
const area = (c) => c.reduce((s, p, i) => { const q = c[(i + 1) % c.length]; return s + p[0] * q[1] - q[0] * p[1]; }, 0) / 2;
const cw = (c) => (area(c) > 0 ? [...c].reverse() : c), ccw = (c) => (area(c) < 0 ? [...c].reverse() : c);
const ellipse = (cx, cy, rx, ry) => Array.from({ length: 32 }, (_, i) => [cx + rx * Math.cos((i * Math.PI) / 16), cy + ry * Math.sin((i * Math.PI) / 16)]);
function brush(pts, h) {
  const p = pts.filter((q, i) => !i || Math.hypot(q[0] - pts[i - 1][0], q[1] - pts[i - 1][1]) > 0.01), n = p.length;
  const dir = (i) => Math.atan2(p[i + 1][1] - p[i][1], p[i + 1][0] - p[i][0]), left = [], right = [];
  for (let i = 0; i < n; i++) {
    const a = dir(Math.max(0, i - 1)), z = dir(Math.min(n - 2, i));
    let turn = z - a; while (turn > Math.PI) turn -= 2 * Math.PI; while (turn < -Math.PI) turn += 2 * Math.PI;
    const m = a + turn / 2, k = h / Math.max(0.6, Math.cos(turn / 2));
    left.push([p[i][0] - Math.sin(m) * k, p[i][1] + Math.cos(m) * k]); right.push([p[i][0] + Math.sin(m) * k, p[i][1] - Math.cos(m) * k]);
  }
  const cap = (c, from) => Array.from({ length: 11 }, (_, i) => [c[0] + h * Math.cos(from - (Math.PI * (i + 1)) / 12), c[1] + h * Math.sin(from - (Math.PI * (i + 1)) / 12)]);
  return cw([...left, ...cap(p[n - 1], dir(n - 2) + Math.PI / 2), ...right.reverse(), ...cap(p[0], dir(0) - Math.PI / 2)]);
}
const outline = (strokes, h) => strokes.flatMap((s) => {
  const w = h * (s.k || 1);
  if (s.ring) { const [cx, cy, rx, ry] = s.ring; return [cw(ellipse(cx, cy, rx + w, ry + w)), ccw(ellipse(cx, cy, rx - w, ry - w))]; }
  return [brush(s.p, w)];
});

// Accents : mêmes traits, un peu plus fins, posés au-dessus de la capitale.
const Y = CAP + 95;
const ACCENTS = {
  acute: (c) => [{ p: [[c - 35, Y], [c + 60, Y + 85]], k: 0.72 }], grave: (c) => [{ p: [[c + 35, Y], [c - 60, Y + 85]], k: 0.72 }],
  circ: (c) => [{ p: [[c - 105, Y], [c, Y + 85]], k: 0.68 }, { p: [[c, Y + 85], [c + 105, Y]], k: 0.68 }],
  trema: (c) => [{ p: [[c - 100, Y + 35], [c - 99, Y + 35]], k: 0.8 }, { p: [[c + 100, Y + 35], [c + 101, Y + 35]], k: 0.8 }],
  tilde: (c) => [{ p: soft([[c - 125, Y + 15], [c - 55, Y + 60], [c + 45, Y + 15], [c + 125, Y + 55]]), k: 0.62 }],
  ced: (c) => [{ p: soft([[c, 30], [c + 50, -80], [c - 50, -140]]), k: 0.58 }],
};
const COMPOSED = { À: 'A grave', Á: 'A acute', Â: 'A circ', Ä: 'A trema', Ã: 'A tilde', Ç: 'C ced', É: 'E acute', È: 'E grave', Ê: 'E circ', Ë: 'E trema', Í: 'I acute', Ì: 'I grave', Î: 'I circ', Ï: 'I trema', Ñ: 'N tilde', Ó: 'O acute', Ò: 'O grave', Ô: 'O circ', Ö: 'O trema', Õ: 'O tilde', Ù: 'U grave', Ú: 'U acute', Û: 'U circ', Ü: 'U trema', Ÿ: 'Y trema' };

function font(half, name, weight, gap) {
  const raw = letters(half), glyphs = [{ ch: null, w: 500, c: [] }];
  const add = (ch, w, c, lsb = gap) => glyphs.push({ ch, w: Math.round(w + 2 * lsb), c: c.map((k) => k.map(([x, y]) => [Math.round(x + lsb), Math.round(y)]).filter((p, i, a) => !i || p[0] !== a[i - 1][0] || p[1] !== a[i - 1][1])) });
  for (const ch of [' ', '\u00a0']) add(ch, 250 - 2 * gap, []);
  add('\u202f', 130 - 2 * gap, []);
  for (const [ch, [w, ...s]] of Object.entries(raw)) add(ch, w, outline(s, half));
  for (const [ch, def] of Object.entries(COMPOSED)) { const [base, acc] = def.split(' '), [w, ...s] = raw[base], wide = base === 'I' ? 200 : w, dx = (wide - w) / 2; add(ch, wide, [...outline(s, half).map((c) => c.map(([x, y]) => [x + dx, y])), ...outline(ACCENTS[acc](wide / 2 + (base === 'C' ? 25 : 0)), half)]); }
  return trueType(glyphs, { name, weight, half, CAP, ASC, DESC });
}

const out = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', 'templates', 'overlays', 'girly', 'font.css');
const face = (w, buf) => `@font-face { font-family: "LiveSetup Bubble"; font-weight: ${w}; font-display: block; src: url(data:font/ttf;base64,${buf.toString('base64')}) format("truetype"); }`;
const bold = font(86, 'LiveSetup Bubble', 700, 26), light = font(60, 'LiveSetup Bubble', 500, 40);
writeFileSync(out, `/* LiveSetup — police « LiveSetup Bubble », dessinée pour ce projet. Fichier généré : ne pas éditer, lancer scripts/make-bubble-font.mjs. */\n${face(500, light)}\n${face(700, bold)}\n`);
console.log(`font.css : 500 = ${light.length} octets, 700 = ${bold.length} octets`);
