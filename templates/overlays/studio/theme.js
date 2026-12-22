// LiveSetup — « 3D Studio » : point d'entrée. Mise en page (plateau, titre, grain), statut micro,
// puis rendu Three.js uniquement là où il sert (écrans plein cadre, fond vertical, cadre webcam)
// et seulement si WebGL 2 est disponible. Sinon, ou si le chargement échoue : body.no-webgl →
// décor CSS équivalent (jamais d'écran noir). ?nogl force le repli (tests).
const api = window.LiveSetupOverlay;
const NEEDS_3D = ['starting_soon', 'brb', 'ending', 'backdrop', 'webcam_frame'];
const root = document.documentElement;
const pad = (n) => String(n).padStart(2, '0');
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };

function webgl2() {
  try {
    return !!document.createElement('canvas').getContext('webgl2');
  } catch (e) {
    return false;
  }
}

function fallback(reason) {
  document.body.classList.remove('gl-on');
  document.body.classList.add('no-webgl');
  if (reason) console.warn('[LiveSetup] 3D Studio : repli CSS (' + reason + ')');
}

// Grain de film anti-banding : tuile 256 px de bruit à graine fixe (même image à chaque chargement).
function grain() {
  if (!document.querySelector('.fx-grain')) return;
  const n = 256, c = document.createElement('canvas');
  c.width = c.height = n;
  const ctx = c.getContext('2d'), img = ctx.createImageData(n, n);
  let s = 0x2f6b9d1;
  for (let i = 0; i < n * n; i++) {
    s ^= s << 13; s ^= s >>> 17; s ^= s << 5;
    const v = 128 + (((s >>> 0) % 256) - 128) * 0.9;
    img.data[i * 4] = img.data[i * 4 + 1] = img.data[i * 4 + 2] = v;
    img.data[i * 4 + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
  root.style.setProperty('--st-grain', `url("${c.toDataURL('image/png')}")`);
}

// Le décor CSS (halo, horizon du sol) suit la position du plateau 3D.
function stageVars() {
  const st = document.querySelector('[data-stage]');
  if (!st) return;
  const r = st.getBoundingClientRect();
  const cx = ((r.left + r.width / 2) / innerWidth) * 100;
  const cy = ((r.top + r.height * 0.46) / innerHeight) * 100;
  root.style.setProperty('--st-x', `${cx.toFixed(2)}%`);
  root.style.setProperty('--st-y', `${cy.toFixed(2)}%`);
  // horizon au niveau de l'ombre de contact (studio-scene.js : orbite = 44 % du petit côté)
  const radius = Math.min(r.width, r.height * 0.92) * 0.44;
  root.style.setProperty('--st-floor', `${(((r.top + r.height * 0.46 + radius * 1.04) / innerHeight) * 100).toFixed(2)}%`);
}

// Titre : réduit par pas de 4 px jusqu'à tenir en 3 lignes (16:9) ou 2 (9:16).
function fitTitle() {
  const t = document.querySelector('.scr .title');
  if (!t) return;
  root.style.removeProperty('--st-title');
  const rem = parseFloat(getComputedStyle(root).fontSize) || 1;
  const max = innerHeight > innerWidth ? 2 : 3;
  let size = parseFloat(getComputedStyle(t).fontSize) / rem;
  const lines = () => Math.round(t.offsetHeight / (parseFloat(getComputedStyle(t).lineHeight) || 1));
  while (lines() > max && size > 5.6) {
    size = Math.round((size - 0.4) * 10) / 10;
    root.style.setProperty('--st-title', `${size}rem`);
  }
}

// Cadre webcam : statut du micro, envoyé par LiveSetup (setState({ mic })). Sans info : masqué.
function micStatus() {
  const label = document.querySelector('[data-mic-label]');
  if (!label || !api) return;
  const show = (mic) => {
    const s = mic === true ? 'on' : mic === false ? 'off' : 'unknown';
    document.body.setAttribute('data-mic', s);
    label.textContent = s === 'off' ? 'Micro coupé' : 'Micro';
  };
  api.on('state', ({ state }) => { if ('mic' in state) show(state.mic); });
  show(api.state.mic);
}

function layout() {
  const since = new Date();
  document.querySelectorAll('[data-since]').forEach((e) => { e.textContent = `${pad(since.getHours())}:${pad(since.getMinutes())}`; });
  grain();
  micStatus();
  if (!document.body.classList.contains('scr')) return;
  const run = () => { fitTitle(); stageVars(); };
  (document.fonts ? document.fonts.ready : Promise.resolve()).then(run);
  addEventListener('resize', debounce(run, 120));
}

try {
  layout();
} catch (e) {
  console.warn('[LiveSetup] 3D Studio : ' + e);
}

if (!api || !NEEDS_3D.includes(api.element)) {
  // Chat, alertes, bandeau : 100 % CSS dans ce thème.
} else if (new URLSearchParams(location.search).has('nogl')) {
  fallback('');
} else if (!webgl2()) {
  fallback('WebGL 2 indisponible');
} else {
  import('./studio-scene.js')
    .then((m) => m.start(api))
    .catch((e) => fallback(String(e && e.message ? e.message : e)));
}
