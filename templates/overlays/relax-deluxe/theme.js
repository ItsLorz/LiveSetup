// LiveSetup — look « Relax Deluxe » : titres en deux lignes, poussières, contraste, micro, alertes.
// Module ES sans dépendance, aucun réseau. Rien ne tourne en continu ici : les poussières sont
// dessinées une fois puis déplacées par le compositeur (CSS), et la boucle des alertes ne vit que
// le temps d'une alerte (alert-fx.js).
import { mountAlertFx } from './alert-fx.js';

const api = window.LiveSetupOverlay;
const root = document.documentElement, body = document.body;
const unit = () => (innerHeight > innerWidth ? innerWidth : innerHeight) / 1080;
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };

// ── Titre : une ligne légère puis une ligne forte. « / » choisit la coupure ; sinon elle est placée
//    après une virgule ou un point, ou avant le dernier groupe de mots. La taille suit la largeur. ──
function cut(text) {
  if (text.includes('/')) return text.split('/').map((s) => s.trim()).filter(Boolean).slice(0, 3);
  const words = text.split(' ').reduce((a, w) => { if (a.length && /^[!?:;…»]+$/.test(w)) a[a.length - 1] += '\u00a0' + w; else a.push(w); return a; }, []);
  if (words.length < 2) return [text];
  let best = 1, score = Infinity;
  for (let i = 1; i < words.length; i++) {
    const a = words.slice(0, i).join(' '), b = words.slice(i).join(' ');
    // La première ligne est plus petite : l'équilibre visuel se fait à 0,74 de sa longueur.
    let s = Math.abs(a.length * 0.74 - b.length);
    if (/[,.;:!?…]$/.test(a)) s -= 9;
    if (/(^|\s)\S{1,2}$/.test(a)) s += 7; // pas de « de », « à » en fin de ligne
    if (s < score) { score = s; best = i; }
  }
  return [words.slice(0, best).join(' '), words.slice(best).join(' ')];
}
function setTitle(h) {
  const text = (h.dataset.text = h.dataset.text || h.textContent.trim().replace(/\s+/g, ' '));
  if (!text) return;
  const lines = cut(text);
  h.style.setProperty('--k', 1);
  h.replaceChildren(...lines.map((l, i) => {
    const row = document.createElement('span'), s = document.createElement('span');
    row.className = 'ln' + (i < lines.length - 1 ? ' lead' : '');
    row.style.setProperty('--i', i);
    s.textContent = l;
    row.append(s, i < lines.length - 1 ? ' ' : '');
    return row;
  }));
  const room = h.clientWidth, need = Math.max(...[...h.querySelectorAll('.ln > span')].map((s) => s.offsetWidth));
  if (need > room && !h.hasAttribute('data-keep')) h.style.setProperty('--k', Math.max(0.4, (room / need) * 0.985).toFixed(3));
}

// ── Poussières : deux plans, dessinés une fois sur deux largeurs d'écran, qui défilent sans fin ──
function drawDust(host) {
  const w = host.clientWidth, h = host.clientHeight;
  if (!w || !h) return;
  const u = unit();
  let seed = 7;
  const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  host.replaceChildren(...[[46, 0.7, 1.5, 0.5], [26, 1.1, 2.3, 0.72]].map(([n, r0, r1, a]) => {
    const c = document.createElement('canvas');
    c.width = w * 2;
    c.height = h;
    const x = c.getContext('2d');
    x.fillStyle = '#f5efe4';
    for (let i = 0; i < n; i++) {
      const px = rnd() * w, py = rnd() * h, r = (r0 + rnd() * (r1 - r0)) * u;
      x.globalAlpha = a * (0.25 + rnd() * 0.75);
      for (const dx of [0, w]) { x.beginPath(); x.arc(px + dx, py, r, 0, 7); x.fill(); }
    }
    return c;
  }));
}

// Encre sombre ou claire selon la luminosité de la couleur choisie (contraste du texte).
function inks() {
  const lum = (hex) => {
    const [r, g, b] = [1, 3, 5].map((i) => { const v = parseInt(hex.substr(i, 2), 16) / 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  [['--on1', api.theme.accent], ['--on2', api.theme.accent2]].forEach(([k, c]) => {
    if (/^#[0-9a-f]{6}$/i.test(c)) root.style.setProperty(k, lum(c) > 0.19 ? '#080c14' : '#ffffff');
  });
}

function layout() {
  document.querySelectorAll('.title').forEach(setTitle);
  document.querySelectorAll('.rd-dust').forEach(drawDust);
}
layout();
inks();
api.on('theme', inks);
addEventListener('resize', debounce(layout, 160));
if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => document.querySelectorAll('.title').forEach(setTitle));

// Micro coupé (programme de fond de LiveSetup) : signalé dans la courbe du cadre webcam.
const mic = () => body.classList.toggle('mic-off', api.state.mic === false);
api.on('state', mic);
mic();

const alertCard = document.querySelector('[data-alert]');
if (alertCard) mountAlertFx(alertCard, api);
