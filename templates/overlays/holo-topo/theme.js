// LiveSetup — look « HOLO VIP » : titres contour / plein, relief topographique, pièce holographique.
// Module ES sans dépendance, aucun réseau. Tout est propre à la page et rendu à sa fermeture.
//
// Pièce maîtresse, dans l'ordre : boucle vidéo locale (holo-loop.webm puis .mp4, posée par
// l'utilisateur dans le dossier des overlays), shader WebGL 2 (holo-form.js), dessin SVG animé.
// ?nogl force le SVG, ?novideo ignore la boucle, ?thumb : vignette de l'application.
import { topo } from './holo-topo.js';
import { start as startForm, fallback } from './holo-form.js';

const api = window.LiveSetupOverlay;
const root = document.documentElement;
const body = document.body;
const query = new URLSearchParams(location.search);
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };
const unit = () => (innerHeight > innerWidth ? innerWidth : innerHeight) / 1080;

// ── Titre : 1 à 3 lignes, la plus grande taille qui tient ; première ligne en contour, le reste plein ──
function splitTitle(h) {
  const text = (h.dataset.text = h.dataset.text || h.textContent.trim().replace(/\s+/g, ' '));
  if (!text) return;
  // la ponctuation isolée (« ! », « ? ») reste avec son mot
  const words = text.split(' ').reduce((a, w) => { if (a.length && /^[!?:;…»]+$/.test(w)) a[a.length - 1] += '\u00a0' + w; else a.push(w); return a; }, []);
  const cs = getComputedStyle(h), rem = parseFloat(getComputedStyle(root).fontSize) || 10;
  const ctx = document.createElement('canvas').getContext('2d');
  ctx.font = `${cs.fontWeight} 100px ${cs.fontFamily}`;
  const track = parseFloat(cs.getPropertyValue('--track')) || 0, lead = parseFloat(cs.getPropertyValue('--lead')) || 0.9;
  const width = (s) => ctx.measureText(s.toLocaleUpperCase('fr')).width / 100 + track * s.length;
  const boxW = h.clientWidth, boxH = parseFloat(cs.maxHeight) || 400, cap = (parseFloat(cs.getPropertyValue('--cap')) || 16) * rem;
  let best = null;
  const tryLines = (lines) => {
    const size = Math.min(boxW / Math.max(...lines.map(width)), boxH / (lines.length * lead), cap);
    let score = size;
    for (const l of lines.slice(0, -1)) {
      if (/\s\S{1,2}$/.test(l)) score *= 0.78; // pas de petit mot orphelin en fin de ligne
      if (/[,.;:!?…]$/.test(l)) score *= 1.12; // coupe naturelle
    }
    if (!best || score > best.score) best = { lines, size, score };
  };
  const n = words.length, join = (a, b) => words.slice(a, b).join(' ');
  tryLines([join(0, n)]);
  for (let i = 1; i < n; i++) {
    tryLines([join(0, i), join(i, n)]);
    for (let j = i + 1; j < n; j++) tryLines([join(0, i), join(i, j), join(j, n)]);
  }
  h.style.fontSize = `${(best.size / rem).toFixed(2)}rem`;
  h.replaceChildren(...best.lines.map((l, k) => {
    const mask = document.createElement('span'), s = document.createElement('span');
    mask.className = 'ln' + (k === 0 && best.lines.length > 1 ? ' out' : '');
    mask.style.setProperty('--k', k);
    s.textContent = l;
    mask.append(s, k < best.lines.length - 1 ? ' ' : '');
    return mask;
  }));
}
// Une ligne qui doit tenir dans sa boîte (signature, titre Just Chatting).
function fitLine(el, min) {
  if (!el) return;
  el.style.fontSize = '';
  const rem = parseFloat(getComputedStyle(root).fontSize) || 10;
  const size = parseFloat(getComputedStyle(el).fontSize), room = el.parentElement.clientWidth - (el.offsetLeft - el.parentElement.offsetLeft);
  if (el.scrollWidth > room && room > 0) el.style.fontSize = `${Math.max(min, (size / rem) * (room / el.scrollWidth) * 0.985).toFixed(2)}rem`;
}
function fitTexts() {
  document.querySelectorAll('.ht-copy .title').forEach(splitTitle);
  fitLine(document.querySelector('.signature'), 3);
  fitLine(document.querySelector('.jc-title'), 4);
}

// ── Relief : tracé une fois, puis seul le reflet bouge (CSS) ──
const SEEDS = { starting_soon: 12, brb: 41, ending: 77, just_chatting: 23, backdrop: 58 };
function drawTopo() {
  const page = document.querySelector('.fx > .topo'), bar = document.querySelector('[data-topo-host] .topo');
  if (page) topo(page, { unit: unit(), seed: SEEDS[api.element] || 7 });
  if (bar) topo(bar, { unit: Math.max(0.55, bar.clientHeight / 70), size: 0.62, seed: 5, step: 0.09, a: 0.16, b: 0.26 });
}

// ── Pièce maîtresse ──
let form = null;
function startHolo(host) {
  const canvas = document.createElement('canvas');
  canvas.className = 'holo-gl';
  host.innerHTML = fallback(); // toujours prêt : affiché par .no-webgl, y compris si le GPU lâche en route
  if (!query.has('nogl')) {
    try {
      host.appendChild(canvas); // avant start() : la résolution suit la taille affichée
      form = startForm(canvas, api, { phase: { brb: 47, ending: 14 }[api.element] || 29, scale: query.has('thumb') ? 0.5 : 1 });
    } catch (e) {
      canvas.remove();
      console.warn('[LiveSetup] HOLO VIP : dessin SVG (' + (e && e.message ? e.message : e) + ')');
    }
  }
  if (!form) body.classList.add('no-webgl');
  let slow = 1;
  const frame = (dt, t) => {
    if (!form) return;
    if (api.motion.reduced && (slow += dt) < 1) return; // « réduire les animations » : image fixe
    slow = 0;
    form.draw(dt, api.motion.reduced ? 0 : t);
  };
  frame(0, 0);
  const stop = api.loop(frame);
  api.on('theme', () => { slow = 1; frame(0, 0); });
  addEventListener('pagehide', () => { stop(); if (form) { form.stop(); form = null; } });
  if (query.has('debug')) window.__holo = () => (form ? form.info() : null);

  // Boucle locale : prend la place du shader dès qu'elle joue, sinon rien ne change.
  if (query.has('novideo') || query.has('thumb') || location.hostname.endsWith('localhost')) return;
  const files = ['holo-loop.webm', 'holo-loop.mp4'];
  const video = document.createElement('video');
  video.muted = video.loop = video.autoplay = video.playsInline = true;
  video.addEventListener('error', () => { if (files.length) video.src = files.shift(); });
  video.addEventListener('playing', () => {
    if (video.isConnected) return;
    host.appendChild(video);
    body.classList.add('has-loop');
    stop();
    if (form) { form.stop(); form = null; }
  });
  video.src = files.shift();
  api.on('paused', (p) => { if (video.isConnected) p ? video.pause() : video.play().catch(() => {}); });
  addEventListener('pagehide', () => { video.pause(); video.removeAttribute('src'); video.load(); });
}

// ── Cadre webcam : le micro coupé s'affiche dans la barre ──
function micStatus() {
  if (!document.querySelector('.cam-mic')) return;
  const show = (mic) => body.setAttribute('data-mic', mic === true ? 'on' : mic === false ? 'off' : 'unknown');
  api.on('state', ({ state }) => { if ('mic' in state) show(state.mic); });
  show(api.state.mic);
}

// ── Alertes : un pseudo long (25 caractères sur Twitch) rétrécit au lieu d'être coupé ──
function fitAlertName() {
  const al = document.querySelector('[data-alert]'), name = al && al.querySelector('.al-name');
  if (!name) return;
  new MutationObserver(() => {
    if (!al.classList.contains('show')) return;
    name.style.fontSize = '';
    if (name.scrollWidth <= name.clientWidth) return;
    const size = parseFloat(getComputedStyle(name).fontSize);
    name.style.fontSize = `${Math.max(size * 0.5, size * (name.clientWidth / name.scrollWidth) * 0.98).toFixed(1)}px`;
  }).observe(al, { attributes: true, attributeFilter: ['class'] });
}

// ── Bandeau : libellé de la phase du live ──
function phaseLabel() {
  const el = document.querySelector('[data-phase-label]');
  if (!el) return;
  const NAMES = { starting: 'Bientôt', live: 'Live', webcam: 'Live', pause: 'Pause', ending: 'Fin' };
  const show = () => { el.textContent = NAMES[api.state.phase] || 'Live'; };
  api.on('state', show);
  show();
}

try {
  micStatus();
  phaseLabel();
  fitAlertName();
  (document.fonts ? document.fonts.ready : Promise.resolve()).then(fitTexts);
  drawTopo();
  const again = debounce(() => { fitTexts(); drawTopo(); }, 150);
  addEventListener('resize', again);
  api.on('theme', debounce(fitTexts, 60));
  const host = document.querySelector('[data-holo]');
  if (host) startHolo(host);
} catch (e) {
  body.classList.add('no-webgl');
  console.warn('[LiveSetup] HOLO VIP : ' + e);
}
