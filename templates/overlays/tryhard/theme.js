// LiveSetup — pack « FPS Tryhard » : micro-télémétrie, repères de calibrage, statut micro, glitch.
// Module ES sans dépendance, déterministe, aucun réseau.
//
// Télémétrie : uniquement des valeurs réelles, jamais de chiffres inventés.
//   UP / SESSION  durée du live : exacte si LiveSetup envoie setState({ streamStart }) ou si la page
//                 voit `obsStreamingStarted` ; « UP≈ » si le live était déjà lancé au chargement
//                 (obsstudio.getStatus) ; sinon « SESSION » (depuis la 1re apparition, pause > 30 min
//                 = nouvelle session).
//   CHAT          messages par minute, mesurés par la source Chat ;
//   DERNIER       dernière alerte affichée par la source Alertes (jamais une alerte de test) ;
//   RENDU         images/s réellement rendues par la page (requestAnimationFrame) ;
//   règles        graduations en px du canvas 1080p de référence.
// Les sources d'un même OBS partagent le localStorage de l'origine des fichiers locaux :
// la source Chat écrit, le bandeau lit (événement `storage`). VERIFY(OBS) : partage entre sources.
//
// Micro (cadre webcam) : setState({ mic: true | false | null }) envoyé par LiveSetup (daemon :
// relevé toutes les 3 s, touche F10 ; Mode Live). Sans information : « MIC » neutre.
//
// Glitch : 160 ms, seulement à l'arrivée sur une scène, au changement de scène, à la fin du
// compte à rebours et à l'entrée d'une alerte. Jamais en continu, jamais sur le cadre webcam,
// jamais avec « réduire les animations ».
const api = window.LiveSetupOverlay;
const element = api ? api.element : document.body.getAttribute('data-element');
const root = document.documentElement;
const reduced = () => !!(api && api.motion && api.motion.reduced);
const portrait = () => innerHeight > innerWidth;
const GLITCH_MS = 160;
const KEY = {
  chat: 'livesetup:chat-rate',
  alert: 'livesetup:last-alert:v2', // v2 : les alertes de test ne sont plus retenues
  live: 'livesetup:live-start',
  session: 'livesetup:session',
};
const store = {
  get(k) {
    try { return JSON.parse(localStorage.getItem(k)); } catch (e) { return null; }
  },
  set(k, v) {
    try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* stockage indisponible : télémétrie partielle */ }
  },
};
const pad = (n) => String(n).padStart(2, '0');
const hms = (ms) => {
  const s = Math.max(0, Math.floor(ms / 1000));
  return `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}`;
};
const $all = (s) => [...document.querySelectorAll(s)];
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };

function glitch(target = document.body, ms = GLITCH_MS) {
  if (reduced()) return;
  target.classList.remove('tg-glitch');
  void target.offsetWidth; // relance l'animation
  target.classList.add('tg-glitch');
  setTimeout(() => target.classList.remove('tg-glitch'), ms);
}

// ── Statut du live (toutes les pages) ────────────────────────────────────────
function trackLive() {
  addEventListener('obsStreamingStarted', () => store.set(KEY.live, { t: Date.now(), approx: false }));
  addEventListener('obsStreamingStopped', () => store.set(KEY.live, null));
  if (api) {
    api.on('state', ({ state }) => {
      if (typeof state.streamStart === 'number' && state.streamStart > 0) store.set(KEY.live, { t: state.streamStart, approx: false });
      if (state.live === false) store.set(KEY.live, null);
    });
  }
  const obs = window.obsstudio;
  if (obs && typeof obs.getStatus === 'function') {
    // VERIFY(OBS) : nécessite le niveau d'accès « lecture du statut d'OBS » de la source.
    obs.getStatus((st) => {
      if (!st) return;
      const cur = store.get(KEY.live);
      if (st.streaming && !(cur && Date.now() - cur.t < 24 * 3600e3)) store.set(KEY.live, { t: Date.now(), approx: true });
      if (st.streaming === false) store.set(KEY.live, null);
    });
  }
}

// ── Chat : débit de messages (écrit) ──────────────────────────────────────────
function measureChat() {
  const box = document.querySelector('[data-chat]');
  if (!box) return;
  const stamps = [];
  new MutationObserver((muts) => {
    for (const m of muts) for (const n of m.addedNodes) if (n.classList && n.classList.contains('msg')) stamps.push(Date.now());
  }).observe(box, { childList: true });
  setInterval(() => {
    const now = Date.now();
    while (stamps.length && now - stamps[0] > 60e3) stamps.shift();
    store.set(KEY.chat, { rate: stamps.length, t: now });
  }, 5000);
}

// ── Alertes : glitch d'entrée + dernière alerte (écrit) ───────────────────────
function watchAlerts() {
  const al = document.querySelector('[data-alert]');
  if (!al) return;
  new MutationObserver(() => {
    if (!al.classList.contains('show') || al.dataset.seen === '1') {
      if (!al.classList.contains('show')) al.dataset.seen = '';
      return;
    }
    al.dataset.seen = '1';
    glitch(al);
    if (al.getAttribute('data-test') === '1') return; // alerte de test : jamais affichée comme « DERNIER »
    const kicker = (al.querySelector('.al-kicker') || {}).textContent || '';
    const name = (al.querySelector('.al-name') || {}).textContent || '';
    store.set(KEY.alert, { kicker, name, t: Date.now() });
  }).observe(al, { attributes: true, attributeFilter: ['class'] });
}

// ── Télémétrie (lit) : bandeau et écrans plein cadre, chaque champ est facultatif ──
function telemetry() {
  const upK = $all('[data-uptime-k]'), up = $all('[data-uptime]');
  const chat = $all('[data-chatrate]'), last = $all('[data-last]');
  const secs = $all('[data-clock-s]'), date = $all('[data-date]');
  if (!upK.length && !up.length && !chat.length && !last.length && !secs.length && !date.length) return;
  const set = (els, v) => els.forEach((e) => { if (e.textContent !== v) e.textContent = v; });
  const tick = () => {
    const now = Date.now(), d = new Date(now);
    const live = store.get(KEY.live);
    if (live && live.t) {
      set(upK, live.approx ? 'UP≈' : 'UP');
      set(up, hms(now - live.t));
    } else if (up.length) {
      let s = store.get(KEY.session);
      if (!s || now - s.seen > 30 * 60e3) s = { start: now, seen: now };
      s.seen = now;
      store.set(KEY.session, s);
      set(upK, 'Session');
      set(up, hms(now - s.start));
    }
    const c = store.get(KEY.chat);
    set(chat, c && now - c.t < 120e3 ? `${c.rate}/MIN` : '—');
    const l = store.get(KEY.alert);
    set(last, l && l.name ? `${l.kicker} · ${l.name}`.toUpperCase().slice(0, 42) : '—');
    set(secs, pad(d.getSeconds()));
    set(date, `${pad(d.getDate())}.${pad(d.getMonth() + 1)}.${d.getFullYear()}`);
  };
  tick();
  setInterval(tick, 1000);
  addEventListener('storage', tick);
  const since = new Date();
  $all('[data-since]').forEach((e) => { e.textContent = `${pad(since.getHours())}:${pad(since.getMinutes())}`; });
}

// ── Cadence de rendu mesurée (images/s), mise à jour chaque seconde ──────────────
function renderRate() {
  const out = $all('[data-fps]');
  if (!out.length || !api) return;
  let n = 0, acc = 0;
  api.loop((dt) => {
    n++;
    acc += dt;
    if (acc >= 1) {
      const v = String(Math.round(n / acc));
      out.forEach((e) => { e.textContent = v; });
      n = 0;
      acc = 0;
    }
  });
}

// ── Repères de calibrage : graduations chiffrées (px de référence) + croix de repérage ──
function rulers() {
  const unit = parseFloat(getComputedStyle(root).fontSize) / 10; // px réels par px de référence
  $all('[data-ruler]').forEach((r) => {
    r.textContent = '';
    const axis = r.getAttribute('data-ruler');
    const len = axis === 'x' ? r.offsetWidth : r.offsetHeight;
    const step = 240;
    for (let v = step; v * unit < len - 1; v += step) {
      const s = document.createElement('span');
      s.textContent = String(v).padStart(4, '0');
      s.style[axis === 'x' ? 'left' : 'top'] = `${(v * unit).toFixed(1)}px`;
      r.appendChild(s);
    }
  });
  // Tuile de 240 px de référence avec une croix de 9 px au coin : dessinée une fois (canvas).
  const size = Math.max(16, Math.round(240 * unit));
  const c = document.createElement('canvas');
  c.width = c.height = size;
  const ctx = c.getContext('2d');
  ctx.fillStyle = 'rgba(255, 255, 255, 0.32)';
  ctx.fillRect(0, 0, 5, 1);
  ctx.fillRect(size - 4, 0, 4, 1);
  ctx.fillRect(0, 0, 1, 5);
  ctx.fillRect(0, size - 4, 1, 4);
  root.style.setProperty('--th-reg', `url("${c.toDataURL('image/png')}")`);
}

// ── Titre : réduit par pas de 4 px jusqu'à tenir en 3 lignes (16:9) ou 2 (9:16) ──
function fitTitle() {
  const t = document.querySelector('.scr .title');
  if (!t) return;
  root.style.removeProperty('--th-title');
  const rem = parseFloat(getComputedStyle(root).fontSize) || 1;
  const max = portrait() ? 2 : 3;
  let size = parseFloat(getComputedStyle(t).fontSize) / rem;
  const lines = () => Math.round(t.offsetHeight / (parseFloat(getComputedStyle(t).lineHeight) || 1));
  while (lines() > max && size > 6.4) {
    size = Math.round((size - 0.4) * 10) / 10;
    root.style.setProperty('--th-title', `${size}rem`);
  }
}

// ── Cadre webcam : statut du micro ─────────────────────────────────────────────
function micStatus() {
  const label = document.querySelector('[data-mic-label]');
  if (!label || !api) return;
  const show = (mic) => {
    const s = mic === true ? 'on' : mic === false ? 'off' : 'unknown';
    document.body.setAttribute('data-mic', s);
    label.textContent = s === 'on' ? 'Mic on' : s === 'off' ? 'Mic off' : 'Mic';
  };
  api.on('state', ({ state }) => { if ('mic' in state) show(state.mic); });
  show(api.state.mic);
}

function start() {
  try { localStorage.removeItem('livesetup:last-alert'); } catch (e) { /* stockage indisponible */ }
  trackLive();
  if (element === 'chat') measureChat();
  if (element === 'alerts') watchAlerts();
  if (element === 'webcam_frame') micStatus();
  telemetry();
  renderRate();

  const scr = document.body.classList.contains('scr');
  const screen = scr && !document.body.classList.contains('bd');
  if (scr) {
    const layout = () => { fitTitle(); rulers(); };
    (document.fonts ? document.fonts.ready : Promise.resolve()).then(layout);
    addEventListener('resize', debounce(layout, 120));
  }
  if (screen || element === 'info_bar') {
    // OBS relance la source à l'activation de la scène : glitch d'arrivée, puis au changement.
    setTimeout(() => glitch(), 60);
    if (api) api.on('state', ({ state, prev }) => { if (prev.scene && state.scene !== prev.scene) glitch(); });
  }
  if (screen) {
    new MutationObserver(() => { if (document.body.classList.contains('is-done')) glitch(); })
      .observe(document.body, { attributes: true, attributeFilter: ['class'] });
  }
}

try {
  start();
} catch (e) {
  console.warn('[LiveSetup] FPS Tryhard : ' + e);
}
