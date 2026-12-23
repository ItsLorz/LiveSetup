// LiveSetup — look « Black and White » : titres à découpes, encre, filigrane, contours biseautés, alertes.
// Module ES sans dépendance, aucun réseau. Tout est dessiné une fois à la taille affichée, puis animé
// par le compositeur (CSS) : aucune boucle permanente ici.
import { mountAlertBrush } from './alert-brush.js';

const api = window.LiveSetupOverlay, Ink = window.LiveSetupInk;
const root = document.documentElement, body = document.body;
const unit = () => Math.min(innerWidth, innerHeight) / 1080;
const portrait = () => innerHeight > innerWidth;
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };
const el = (tag, cls = '', inner = []) => { const e = document.createElement(tag); e.className = cls; e.append(...inner); return e; };
const $all = (s) => [...document.querySelectorAll(s)];

// Police choisie dans LiveSetup : elle remplace celle des titres ; « Segoe UI » (réglage d'origine)
// laisse la police du look.
const chosen = getComputedStyle(root).getPropertyValue('--font').split(',')[0].replace(/["']/g, '').trim();
if (chosen && chosen !== 'Segoe UI') root.style.setProperty('--display', 'var(--font)');

// ── Titre : « a / b / c » = petite ligne, puis grandes lignes. Sans « / », ou avec une seule grande
//    ligne longue, le texte est équilibré sur deux lignes. La taille suit la largeur disponible. ──
function balance(text) {
  // Une ponctuation seule reste collée au mot précédent (« Merci ! »).
  const words = text.split(' ').reduce((a, w) => { if (a.length && /^[!?:;…»]+$/.test(w)) a[a.length - 1] += '\u00a0' + w; else a.push(w); return a; }, []);
  if (words.length < 2 || text.length < 9) return [words.join(' ')];
  const lines = text.length > 26 ? 3 : 2;
  let best = null, score = Infinity;
  const tryCut = (cuts) => {
    const parts = [0, ...cuts].map((c, i, a) => words.slice(c, a[i + 1]).join(' ')), s = Math.max(...parts.map((p) => p.length));
    if (parts.every(Boolean) && s < score) { score = s; best = parts; }
  };
  for (let i = 1; i < words.length; i++) {
    if (lines === 2 || words.length < 3) tryCut([i]);
    else for (let j = i + 1; j < words.length; j++) tryCut([i, j]);
  }
  return best;
}
function split(text) {
  const parts = text.split('/').map((s) => s.trim()).filter(Boolean);
  const lead = parts.length > 1 ? parts.shift() : '';
  return { lead, big: parts.length > 1 ? parts.slice(0, 3) : balance(parts[0] || '') };
}
function setTitle(h) {
  const text = (h.dataset.text = h.dataset.text || h.textContent.trim().replace(/\s+/g, ' '));
  if (!text) return;
  const keep = h.hasAttribute('data-keep'), { lead, big } = keep ? { lead: '', big: [text] } : split(text);
  h.style.setProperty('--k1', 1);
  const line = (t, i, cls) => { const l = el('span', `ln ${cls}`, [el('span', 'tx', [t]), ' ']); l.style.setProperty('--i', i); return l; };
  const rows = big.map((t, i) => line(t, i + (lead ? 1 : 0), 'big'));
  rows[0].firstChild.prepend(el('i', 'dash'));
  if (rows.length > 1) rows[rows.length - 1].firstChild.prepend(el('i', 'dash s'));
  rows[rows.length - 1].firstChild.append(el('i', 'chk', [el('i'), el('i'), el('i'), el('i')]));
  h.replaceChildren(...(lead ? [line(lead, 0, 'lead')] : []), ...rows);
  // Place du tiret comprise (0,55 em à gauche de la première ligne).
  const size = parseFloat(getComputedStyle(rows[0]).fontSize), room = h.clientWidth, need = Math.max(...rows.map((r, i) => r.offsetWidth + (i ? 0 : size * 0.55)));
  if (need > room) h.style.setProperty('--k1', Math.max(0.3, (room / need) * 0.995).toFixed(3));
}

// ── Encre du bord gauche : corps arraché, poils secs, éclaboussures. [hauteur, bord, longueur sèche] ──
const SHAPES = {
  page: { w: 700, keys: [[0, 590, 54], [0.1, 545, 62], [0.13, 490, 56], [0.2, 470, 66], [0.42, 478, 60], [0.455, 420, 195], [0.5, 375, 215], [0.56, 318, 190], [0.59, 340, 60], [0.7, 318, 64], [0.84, 350, 60], [0.88, 300, 175], [0.95, 300, 150], [1, 372, 60]] },
  tall: { w: 420, keys: [[0, 330, 50], [0.06, 300, 60], [0.1, 250, 56], [0.27, 262, 60], [0.31, 205, 150], [0.36, 178, 150], [0.4, 196, 56], [0.55, 178, 60], [0.6, 210, 58], [0.64, 160, 150], [0.7, 165, 140], [0.74, 200, 58], [0.92, 190, 60], [1, 240, 60]] },
};
function drawInk(host) {
  const u = unit(), s = SHAPES[portrait() ? 'tall' : 'page'], k = body.classList.contains('jc') && !portrait() ? 0.86 : 1;
  // Marges de 40 et 30 px autour : les calques glissent sans découvrir le bord de l'image.
  const w = Math.ceil((s.w * k + 40) * u), h = Math.ceil(innerHeight + 60 * u), at = (d, dry) => s.keys.map(([y, e, l]) => [y, e * k + 40 + d, l > 100 ? l * dry : l]);
  const a = Ink.band(w, h, u, { keys: at(0, 1), seed: 5 }), b = Ink.band(w, h, u, { keys: at(-34, 1.25), seed: 41 });
  const c = Ink.surface(w, h), x = c.getContext('2d'), g = a.getContext('2d'), last = s.keys.length - 1;
  // Grain gris très léger dans le blanc.
  Ink.splatter(g, { n: portrait() ? 160 : 120, seed: 21, x: 0, y: 0, w: w * 0.62, h, r0: 0.6 * u, r1: 5 * u, color: 'rgba(5,5,7,.07)', fade: 0.6 });
  for (let i = 0; i < last; i++) {
    const [y0, e0] = s.keys[i], [y1, e1] = s.keys[i + 1], n = Math.round((y1 - y0) * (portrait() ? 260 : 170));
    Ink.splatter(x, { n, seed: 60 + i, x: (Math.min(e0, e1) * k + 20) * u, y: y0 * h, w: 150 * u, h: (y1 - y0) * h, r0: 0.7 * u, r1: 6.5 * u, color: '#fff' });
  }
  const m = portrait() ? [[0.12, 250], [0.86, 200]] : [[0.21, 455], [0.86, 300]];
  m.forEach(([y, e], i) => Ink.hairs(x, { n: 8, seed: 4 + i, x: (e * k + 24) * u, y: y * h, w: (portrait() ? 110 : 170) * u, h: 54 * u, bend: (i ? -40 : 46) * u, u, color: '#fff' }));
  host.replaceChildren(a, b, c);
}
function drawSpots(host) {
  const u = unit(), w = innerWidth, h = innerHeight, c = Ink.surface(w, h), x = c.getContext('2d');
  // Quelques nuages d'éclaboussures gris sombre, comme projetés sur le fond.
  [[0.34, 0.8, 0.16, 0.2, 90], [0.7, 0.14, 0.1, 0.1, 34], [0.9, 0.52, 0.12, 0.2, 46], [0.5, 0.05, 0.45, 0.9, 46]].forEach(([px, py, pw, ph, n], i) =>
    Ink.splatter(x, { n, seed: 100 + i, x: px * w, y: py * h, w: pw * w, h: ph * h, r0: 0.8 * u, r1: 8 * u, color: 'rgba(255,255,255,.13)', fade: 0.85 }));
  host.replaceChildren(c);
}

// Filigrane : contour du texte seul. Les lettres sont faites de traits qui se croisent : on trace
// le contour, puis on vide l'intérieur.
function drawMark(host) {
  const u = unit(), title = document.querySelector('.title'), text = (title && title.dataset.text) || 'live';
  const { big } = split(text), words = [big[0], big.length > 1 ? big[big.length - 1] : big[0]];
  const size = (portrait() ? 250 : 236) * u, w = innerWidth + Math.ceil(150 * u), h = Math.ceil(size * 0.98), family = getComputedStyle(root).getPropertyValue('--display').trim();
  host.replaceChildren(...words.map((word, i) => {
    const c = Ink.surface(w, h), x = c.getContext('2d');
    x.font = `700 ${size}px ${family.startsWith('var') ? getComputedStyle(root).getPropertyValue('--font') : '"LiveSetup Wide"'}`;
    x.textBaseline = 'alphabetic';
    const str = word.toLocaleUpperCase('fr'), tw = x.measureText(str).width, step = tw + size * 0.4;
    x.lineWidth = 3.4 * u;
    x.lineJoin = 'miter';
    for (let px = (portrait() ? 220 : 440) * u - (i ? tw * 0.18 : tw * 0.06); px < w; px += step) {
      x.globalCompositeOperation = 'source-over';
      x.strokeStyle = 'rgba(255,255,255,.085)';
      x.strokeText(str, px, h * 0.86);
      x.globalCompositeOperation = 'destination-out';
      x.fillText(str, px, h * 0.86);
    }
    return c;
  }));
}

// ── Contour biseauté : trait fin, segments épais, crans et hachures. cam : au ras de la source (l'image
//    est découpée à la même forme, camframe.rs) ; wide / tall : décor Just Chatting. ──
function drawHud(host) {
  const w = host.clientWidth, h = host.clientHeight, kind = host.dataset.hud, m = Math.min(w, h);
  if (!w || !h) return;
  const cam = kind === 'cam', C = cam ? Math.round(Ink.clamp(0.07 * m, 12, 30)) : 24 * unit(), b = cam ? Ink.clamp(m * 0.0085, 2, 4) : 3 * unit(), o = b / 2, k = cam ? Ink.clamp(m / 420, 0.55, 1.5) : unit() * 1.15;
  const poly = (p) => 'M' + p.map((q) => q.map((v) => +v.toFixed(2)).join(' ')).join('L') + 'Z';
  const line = poly([[C, o], [w - C, o], [w - o, C], [w - o, h - C], [w - C, h - o], [C, h - o], [o, h - C], [o, C]]);
  const T = 6 * k, S = 5 * k, bars = [], tint = [];
  // Segments épais, extrémités en biseau, tournés vers l'intérieur.
  const top = (x0, x1, y, d) => bars.push([[x0, y], [x1, y], [x1 - S, y + d], [x0 + S, y + d]]);
  top(w * 0.1, w * 0.3, 0, T); top(w * 0.7, w * 0.78, 0, T);
  top(w * 0.7, w * 0.9, h, -T); top(w * 0.22, w * 0.3, h, -T);
  const side = (y0, y1, x, d) => bars.push([[x, y0], [x, y1], [x + d, y1 - S], [x + d, y0 + S]]);
  side(h * 0.36, h * 0.64, 0, T); side(h * 0.36, h * 0.64, w, -T);
  // Hachures.
  const hash = (x, y, d, list) => { for (let i = 0; i < 4; i++) list.push([[x + i * 9 * k + 5 * k, y], [x + i * 9 * k + 9 * k, y], [x + i * 9 * k + 4 * k, y + d], [x + i * 9 * k, y + d]]); };
  hash(w * 0.62, 0, T * 1.1, bars); hash(w * 0.32, h, -T * 1.1, tint);
  host.innerHTML = `<svg viewBox="0 0 ${w} ${h}" aria-hidden="true"><path class="line" stroke-width="${b}" d="${line}"/><path class="bar" d="${bars.map(poly).join('')}"/><path class="tint" d="${tint.map(poly).join('')}"/></svg>`;
}

// ── Bandeau : tache d'encre sous « LIVE » ──
function drawBar(host) {
  const live = document.querySelector('.ib-live'), h = innerHeight;
  if (!live || !h) return;
  // La matière sèche tient dans la marge à droite du mot « LIVE » : le texte reste sur du blanc plein.
  const u = Ink.clamp(h / 130, 0.28, 1.2), e = live.offsetWidth / u, dry = (parseFloat(getComputedStyle(live).paddingRight) / u) * 0.8, wet = dry * 0.4;
  const w = Math.ceil(live.offsetWidth * 1.5), dpr = Math.min(devicePixelRatio || 1, 2);
  const c = Ink.band(Math.ceil(w * dpr), Math.ceil(h * dpr), u * dpr, { seed: 5, keys: [[0, e, wet], [0.3, e * 0.95, wet], [0.44, e * 0.98, dry], [0.62, e * 0.97, dry], [0.75, e * 0.99, wet], [1, e * 0.93, wet]] });
  c.style.cssText = `width:${w}px;height:${h}px`;
  host.replaceChildren(c);
}

// Encre lisible sur la couleur choisie ; point LIVE : la couleur, sauf si elle se perd dans le blanc.
function inks() {
  const c = api.theme.accent;
  if (!/^#[0-9a-f]{6}$/i.test(c)) return;
  const [r, g, b] = [1, 3, 5].map((i) => { const v = parseInt(c.substr(i, 2), 16) / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
  const lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
  root.style.setProperty('--on1', lum > 0.19 ? '#050507' : '#ffffff');
  root.style.setProperty('--on-white', lum > 0.45 ? '#050507' : c);
}

const each = (sel, fn) => $all(sel).forEach(fn);
function layout() {
  each('.title', setTitle);
  each('.bw-ink', drawInk);
  each('.bw-spots', drawSpots);
  each('.bw-mark', drawMark);
  each('.hud', drawHud);
  each('.ib-ink', drawBar);
}
inks();
layout();
api.on('theme', inks);
addEventListener('resize', debounce(layout, 160));
// La police du look est intégrée à la feuille de style : prête presque aussitôt, puis tout est recalé.
Promise.all(['700 20px "LiveSetup Wide"', '500 20px "LiveSetup Wide"'].map((f) => document.fonts.load(f, 'A'))).then(() => { each('.title', setTitle); each('.bw-mark', drawMark); each('.ib-ink', drawBar); }).catch(() => {});

// Micro coupé (programme de fond de LiveSetup) : signalé dans le coin du cadre webcam.
const mic = () => body.classList.toggle('mic-off', api.state.mic === false);
api.on('state', mic);
mic();

const card = document.querySelector('[data-alert]');
if (card) mountAlertBrush(card, api, Ink);
