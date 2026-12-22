// LiveSetup — look « Éclipse » : mécanique du ciel et petits comportements des sources.
// Module ES sans dépendance, aucun réseau.
//
// Le soleil est fixe ([data-sky] + variables CSS --sx --sy --sr) ; la lune se déplace :
//   starting  elle avance avec le compte à rebours, la totalité tombe à zéro ;
//   pause     totalité, la couronne respire ;
//   ending    la lune repart : anneau de diamant, puis le jour revient ;
//   talk / band   disque géant à l'horizon (Just Chatting) ou derrière la bande de jeu (9:16).
// Le compte à rebours est écrit DANS le disque de la lune et se déplace avec lui ([data-moon]).
// ?nogl force le décor CSS, ?p=0..1 fige l'avancement, ?thumb : vignette de l'application.
import { start as startSky } from './eclipse-sky.js';

const api = window.LiveSetupOverlay;
const root = document.documentElement;
const body = document.body;
const query = new URLSearchParams(location.search);
const mode = body.getAttribute('data-sky');
const THUMB = query.has('thumb');
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const smooth = (a, b, v) => { const x = clamp((v - a) / (b - a), 0, 1); return x * x * (3 - 2 * x); };
const easeOut = (x) => 1 - Math.pow(1 - clamp(x, 0, 1), 3);
const unit = () => (innerHeight > innerWidth ? innerWidth : innerHeight) / 1080;
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };

// ── Position de la lune : écart au soleil, en rayons solaires, et totalité ──
const START_GAP = 0.98, AXIS = -0.44; // approche par la droite, légèrement au-dessus
const countdown = { total: 0, t0: 0 };

function gap(t) {
  if (mode === 'starting') {
    const fixed = query.has('p') ? parseFloat(query.get('p')) : THUMB ? 0.93 : NaN;
    const p = !isNaN(fixed) ? fixed : countdown.total ? (performance.now() - countdown.t0) / countdown.total : 0.45;
    const arrive = 0.5 * Math.pow(1 - clamp(t / 2.2, 0, 1), 3); // entrée : la lune finit de glisser
    return START_GAP * Math.pow(1 - clamp(p, 0, 1), 0.9) + (p < 0.8 ? arrive : 0);
  }
  if (mode === 'ending') return t < 1.4 ? 0 : 0.42 * easeOut((t - 1.4) / 26);
  return 0;
}

function geometry() {
  const cs = getComputedStyle(body), v = (n) => parseFloat(cs.getPropertyValue(n)) || 0, u = unit();
  return { sun: [v('--sx') * u, v('--sy') * u], r: v('--sr') * u, glow: v('--sg') * u, unit: u };
}

function startSkyScene() {
  const canvas = document.createElement('canvas');
  canvas.className = 'sky';
  canvas.setAttribute('aria-hidden', 'true');
  const fx = document.querySelector('.fx');
  let sky = null;
  if (!query.has('nogl')) {
    try {
      sky = startSky(canvas, api);
      fx.appendChild(canvas);
    } catch (e) {
      console.warn('[LiveSetup] Éclipse : décor CSS (' + (e && e.message ? e.message : e) + ')');
    }
  }
  if (!sky) body.classList.add('no-webgl');

  let g = geometry();
  addEventListener('resize', () => { g = geometry(); });
  const riders = [...document.querySelectorAll('[data-moon]')];
  let last = '';
  let slow = 0;
  const frame = (dt, t) => {
    const calm = api.motion.reduced;
    if (calm && (slow += dt) < 1 && t > 0.1) return; // « réduire les animations » : une image par seconde
    slow = 0;
    const d = gap(calm ? 99 : t);
    const x = Math.cos(AXIS) * d * g.r, y = Math.sin(AXIS) * d * g.r;
    const moon = [g.sun[0] + x, g.sun[1] + y];
    const pos = `translate3d(${moon[0].toFixed(2)}px, ${moon[1].toFixed(2)}px, 0)`;
    if (pos !== last) { riders.forEach((e) => { e.style.transform = pos; }); last = pos; }
    if (sky) sky.draw({ sun: g.sun, r: g.r, glow: g.glow, unit: g.unit, moon, k: 1 - smooth(0, 0.16, d), t: calm ? 0 : t + 20 }, dt);
  };
  frame(0, 0);
  api.loop(frame);
  api.on('theme', () => frame(0, 1));
  addEventListener('pagehide', () => { if (sky) { sky.stop(); sky = null; } });
  if (query.has('debug')) window.__sky = () => (sky ? sky.info() : null);
}

// ── Compte à rebours : même origine que livesetup.js (attribut puis contrat) ──
function trackCountdown() {
  const el = document.querySelector('[data-countdown]');
  if (!el) return;
  countdown.total = (parseFloat(el.getAttribute('data-countdown')) || 0) * 60000;
  countdown.t0 = performance.now();
  api.on('countdown', (sec) => { countdown.total = sec * 1000; countdown.t0 = performance.now(); });
}

// ── Textes : le titre tient en 3 lignes (16:9) ou 2 (9:16), le pseudo tient dans son bloc ──
function fit(sel, name, maxLines, min) {
  const t = document.querySelector(sel);
  if (!t) return;
  root.style.removeProperty(name);
  const rem = parseFloat(getComputedStyle(root).fontSize) || 1;
  let size = parseFloat(getComputedStyle(t).fontSize) / rem;
  const over = () => t.scrollWidth > t.clientWidth + 1 || Math.round(t.offsetHeight / (parseFloat(getComputedStyle(t).lineHeight) || 1)) > maxLines;
  while (over() && size > min) {
    size = Math.round((size - 0.3) * 10) / 10;
    root.style.setProperty(name, `${size}rem`);
  }
}
function fitTexts() {
  fit('.ec-copy .title', '--ec-title', innerHeight > innerWidth ? 2 : 3, 5);
  fit('.ec-disc .title', '--ec-title', 3, 4);
  fit('.ec-disc .signature', '--ec-sig', 1, 2);
  fit('.jc-name', '--ec-jc', 1, 3.6);
}

// ── Cadre webcam : le micro coupé s'affiche, le micro ouvert reste discret ──
function micStatus() {
  if (!document.querySelector('.cam-mic')) return;
  const show = (mic) => body.setAttribute('data-mic', mic === true ? 'on' : mic === false ? 'off' : 'unknown');
  api.on('state', ({ state }) => { if ('mic' in state) show(state.mic); });
  show(api.state.mic);
}

// ── Bandeau : la petite lune et son libellé suivent la phase du live ──
function phaseLabel() {
  const el = document.querySelector('[data-phase-label]');
  if (!el) return;
  const NAMES = { starting: 'Bientôt', live: 'Live', webcam: 'Live', pause: 'Pause', ending: 'Fin' };
  const show = () => { el.textContent = NAMES[api.state.phase] || 'Live'; };
  api.on('state', show);
  show();
}

try {
  trackCountdown();
  micStatus();
  phaseLabel();
  if (body.classList.contains('scr')) {
    (document.fonts ? document.fonts.ready : Promise.resolve()).then(fitTexts);
    addEventListener('resize', debounce(fitTexts, 120));
    api.on('theme', debounce(fitTexts, 60));
  }
  if (mode) startSkyScene();
} catch (e) {
  body.classList.add('no-webgl');
  console.warn('[LiveSetup] Éclipse : ' + e);
}
