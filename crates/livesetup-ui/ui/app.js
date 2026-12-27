// LiveSetup — interface. Vanilla JS, aucune dépendance, aucun appel réseau externe.
// Toute opération passe par les commandes Rust (window.__TAURI__.core.invoke) ; les aperçus
// d'overlays sont servis par le protocole local `overlay` (http://overlay.localhost/…).
'use strict';

const T = window.__TAURI__;
const invoke = (cmd, args, options) => T.core.invoke(cmd, args, options);
const $ = (s, root = document) => root.querySelector(s);
const $$ = (s, root = document) => [...root.querySelectorAll(s)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const OV = 'http://overlay.localhost';

const NETWORKS = [['twitch', 'Twitch'], ['youtube', 'YouTube'], ['kick', 'Kick'], ['tiktok', 'TikTok'], ['x', 'X'], ['instagram', 'Instagram'], ['discord', 'Discord'], ['web', 'Site web']];
const ENCODERS = { nvenc: 'NVIDIA NVENC', jim_nvenc: 'NVIDIA NVENC', amd: 'AMD AMF', qsv: 'Intel Quick Sync', x264: 'x264 (processeur)' };
const ICONS = {
  'fps-competitif': '<svg viewBox="0 0 24 24"><path d="M11 2h2v3.1A7 7 0 0 1 18.9 11H22v2h-3.1A7 7 0 0 1 13 18.9V22h-2v-3.1A7 7 0 0 1 5.1 13H2v-2h3.1A7 7 0 0 1 11 5.1zm1 5a5 5 0 1 0 0 10 5 5 0 0 0 0-10zm0 3a2 2 0 1 1 0 4 2 2 0 0 1 0-4z"/></svg>',
  'just-chatting': '<svg viewBox="0 0 24 24"><path d="M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H9l-5 4v-4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm3 6.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zm5 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zm5 0a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3z"/></svg>',
  'lets-play': '<svg viewBox="0 0 24 24"><path d="M7 6h10a5 5 0 0 1 4.9 6l-1 5.2a2.5 2.5 0 0 1-4.3 1.2L14.3 16H9.7l-2.3 2.4a2.5 2.5 0 0 1-4.3-1.2L2.1 12A5 5 0 0 1 7 6zm0 3v1.5H5.5v2H7V14h2v-1.5h1.5v-2H9V9zm9 0a1.2 1.2 0 1 0 0 2.4A1.2 1.2 0 0 0 16 9zm2 2.6a1.2 1.2 0 1 0 0 2.4 1.2 1.2 0 0 0 0-2.4z"/></svg>',
  'live-irl': '<svg viewBox="0 0 24 24"><path d="M12 2a7 7 0 0 1 7 7c0 5.2-7 13-7 13S5 14.2 5 9a7 7 0 0 1 7-7zm0 4a3 3 0 1 0 0 6 3 3 0 0 0 0-6z"/></svg>',
  _: '<svg viewBox="0 0 24 24"><path d="M12 2l2.4 6.6L21 11l-6.6 2.4L12 20l-2.4-6.6L3 11l6.6-2.4z"/></svg>',
};
const CHECK_ICONS = {
  ok: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm4.3 6.3L10.5 14l-2.8-2.8-1.4 1.4 4.2 4.2 7.2-7.1z"/></svg>',
  info: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm1 8h-2v7h2zm0-4h-2v2h2z"/></svg>',
  warn: '<svg viewBox="0 0 24 24"><path d="M12 2l11 19H1zm1 13h-2v2h2zm0-6h-2v5h2z"/></svg>',
  fail: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm3.5 5.1L12 10.6 8.5 7.1 7.1 8.5l3.5 3.5-3.5 3.5 1.4 1.4 3.5-3.5 3.5 3.5 1.4-1.4-3.5-3.5 3.5-3.5z"/></svg>',
};
const OVERLAY_LABELS = { goal: 'Barre d\'objectif', starting_soon: 'Écran Starting Soon', brb: 'Écran Pause', ending: 'Écran de fin', webcam_frame: 'Cadre webcam', info_bar: 'Bandeau infos', chat: 'Chat Twitch', alerts: 'Alertes (follows, subs, raids, bits)', backdrop: 'Fond vertical', just_chatting: 'Décor Just Chatting' };
const baseId = (id) => String(id ?? '').replace(/-vertical$/, '');
// Format de l'aperçu : celui de la destination (Twitch 16:9, TikTok 9:16) ; les deux si Twitch + TikTok.
const vertical = () => S.pvFmt === 'vertical';
const CHECK_SVG ='<svg viewBox="0 0 24 24"><path d="M9 16.2l-3.5-3.5L4 14.2l5 5 11-11-1.5-1.5z"/></svg>';

// Une ligne par style et par look intégrés ; la description complète reste au survol.
const SHORT = {
  'fps-competitif': 'Réactif et ultra-fluide', 'just-chatting': 'Ta webcam en grand', 'lets-play': 'Ton jeu et ta webcam', 'live-irl': 'Dehors, avec ton téléphone',
  'relax-deluxe': 'Nuit bleutée et rubans néon', 'holo-topo': 'Chrome liquide et reflets holo', 'black-white': 'Encre brute, noir et blanc', 'team-ngp': 'Overlay officiel TEAM NGP', 'girly': 'Overlay Officiel de agnesss28',
};
// Mot cliquable d'une description : ouvre la chaîne dans le navigateur (liste fermée, easy.rs).
const CREDITS = { girly: 'agnesss28' };
const credit = (id, text) => (CREDITS[id] ? esc(text).replace(CREDITS[id], (n) => `<span class="credit" role="link" tabindex="0" data-credit="${n}" title="twitch.tv/${n}">${n}</span>`) : esc(text));
const CALM = matchMedia('(prefers-reduced-motion: reduce)');
const EASE = 'cubic-bezier(.16, 1, .3, 1)';

const S = {
  info: null, status: null, det: null, cfg: null, presets: [], themes: [],
  preset: null, step: 1, plan: null, busy: false, pvEl: 'scene', pvVer: 0, thumbVer: 0,
  dest: 'twitch', pvFmt: 'horizontal', easy: null,
};
// Hooks du parcours débutant (easy.js).
const Easy = window.Easy = {};

// ── Utilitaires d'interface ───────────────────────────────────────────────
let toastTimer;
function toast(msg, kind = '') {
  const t = $('#toast');
  t.textContent = msg;
  t.className = `toast on ${kind}`;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove('on'), kind === 'bad' ? 7000 : 3500);
}

function confirmBox(title, text, yes = 'Confirmer') {
  return new Promise((resolve) => {
    $('#modal-title').textContent = title;
    $('#modal-text').textContent = text;
    $('#modal-yes').textContent = yes;
    $('#modal').hidden = false;
    $('#modal-yes').focus();
    const done = (v) => { $('#modal').hidden = true; $('#modal-yes').onclick = $('#modal-no').onclick = null; resolve(v); };
    $('#modal-yes').onclick = () => done(true);
    $('#modal-no').onclick = () => done(false);
  });
}

let drawerClose = null;
function openDrawer(title, render, opts = {}) {
  if (drawerClose) { drawerClose(); drawerClose = null; }
  $('#drawer').classList.toggle('wide', !!opts.wide);
  $('#drawer-title').textContent = title;
  $('#scrim').hidden = false;
  $('#drawer').classList.add('on');
  $('#drawer').setAttribute('aria-hidden', 'false');
  // Le même corps sert à tous les panneaux : les gestionnaires du précédent ne doivent pas rester
  // (un clic exécuterait deux fois l'action, ou celle d'un autre panneau).
  const body = $('#drawer-body');
  body.onclick = body.onchange = null;
  render(body);
}
function closeDrawer() {
  if (drawerClose) { drawerClose(); drawerClose = null; }
  $('#scrim').hidden = true;
  $('#drawer').classList.remove('on');
  $('#drawer').setAttribute('aria-hidden', 'true');
}
$('#drawer-close').addEventListener('click', closeDrawer);
$('#scrim').addEventListener('click', closeDrawer);
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  if (!$('#modal').hidden) $('#modal-no').click();
  else if (!$('#repair').hidden) { if (!$('#repair-no').disabled) $('#repair-no').click(); }
  else closeDrawer();
});
// Tab reste dans la fenêtre ouverte (sinon le focus part derrière le voile).
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Tab') return;
  const box = $$('.modal').find((m) => !m.hidden) ?? ($('#drawer').classList.contains('on') ? $('#drawer') : null);
  if (!box) return;
  const items = $$('button, input, select, textarea, summary, a[href]', box).filter((x) => !x.disabled && x.offsetParent);
  if (!items.length) return;
  const first = items[0], last = items[items.length - 1], cur = document.activeElement;
  if (!box.contains(cur)) { e.preventDefault(); first.focus(); }
  else if (e.shiftKey && cur === first) { e.preventDefault(); last.focus(); }
  else if (!e.shiftKey && cur === last) { e.preventDefault(); first.focus(); }
});

// Les overlays sont rendus en taille réelle (1920×1080…) puis réduits à la taille du cadre.
function fitFrames(root) {
  const w = root.clientWidth;
  if (!w) return;
  const s = w / (+root.dataset.base || 1920);
  $$('iframe', root).forEach((f) => {
    f.style.width = f.dataset.w + 'px';
    f.style.height = f.dataset.h + 'px';
    f.style.transform = `scale(${s})`;
  });
}
const ro = new ResizeObserver((entries) => entries.forEach((e) => fitFrames(e.target)));

function frame(src, w, h, style = '') {
  return `<iframe sandbox="allow-scripts" tabindex="-1" aria-hidden="true" loading="lazy" src="${esc(src)}" data-w="${w}" data-h="${h}" style="${style}"></iframe>`;
}

// ── Statut (OBS, Auto-Context) ────────────────────────────────────────────
async function refreshStatus() {
  try { S.status = await invoke('status'); } catch (e) { return; }
  paintStatus();
}
let statusKey = '';
function paintStatus() {
  const st = S.status;
  if (!st) return;
  // Relevé toutes les 6 s : rien n'est redessiné tant que rien n'a changé.
  const k = JSON.stringify([st, S.preset, S.step]);
  if (k === statusKey) return;
  statusKey = k;
  const obs = $('#pill-obs');
  if (!st.obs_installed) {
    obs.innerHTML = '<i class="dot live"></i><span>OBS à installer</span>';
  } else {
    obs.innerHTML = `<i class="dot ${st.obs_running ? 'ok' : ''}"></i><span>OBS ${st.obs_running ? 'ouvert' : 'fermé'}</span>`;
    obs.title = `OBS Studio ${st.obs_version ?? ''}`;
  }
  const [dot, , short] = AC_STATE[acState()];
  $('#pill-ac').innerHTML = `<i class="dot ${dot}"></i><span>Scènes auto : ${short}</span>`;
  $('#opt-ac').checked = !st.scenes_manual;
  // Panneau ouvert et état changé ailleurs (icône de la barre des tâches) : il suit.
  if (acBody && acKey !== acKeyOf()) renderAutoContext(acBody);
  renderInstalledBanner();
  if (window.Guide && S.preset) Guide.sync();
}
// Trois états distincts : le programme de fond peut tourner avec les scènes automatiques en pause.
const AC_STATE = {
  on: ['ok', 'Scènes automatiques actives', 'actives'],
  paused: ['warn', 'Scènes automatiques en pause', 'en pause'],
  off: ['', 'Scènes automatiques arrêtées', 'arrêtées'],
};
const acState = () => (!S.status?.daemon_running ? 'off' : S.status.scenes_manual ? 'paused' : 'on');
let acBody = null, acKey = '';
const acKeyOf = () => [acState(), S.status?.autostart, S.status?.installed_profile].join('|');
async function setAutoScenes(on) {
  try {
    await invoke('set_auto_scenes', { enabled: on });
    toast(on ? (S.status?.installed_profile ? 'Scènes automatiques activées.' : 'Scènes automatiques : actives dès que ton OBS sera préparé.') : 'Scènes automatiques en pause : tu changes de scène toi-même.', 'good');
  } catch (e) { toast(String(e), 'bad'); }
  statusKey = ''; // en cas de refus, l'interrupteur revient à l'état réel
  await refreshStatus();
}
$('#opt-ac').addEventListener('change', (e) => setAutoScenes(e.target.checked));
setInterval(() => { if (document.visibilityState === 'visible' && !S.busy) refreshStatus(); }, 6000);
window.addEventListener('focus', () => { if (!S.busy) refreshStatus(); });

// ── Navigation ────────────────────────────────────────────────────────────
// Hors des étapes 2 et 4, aucun aperçu ne tourne : les iframes (et leur rendu 3D) sont retirées.
// Retirées une par image, après le glissement : détruites d'un bloc, elles le faisaient saccader.
let relTimer = 0;
function releasePreviews(id) {
  clearTimeout(relTimer);
  if (id !== 2) {
    thumbHover = null;
    S.thumbVer++; // arrête le chargement des vignettes encore en attente
    const step = () => {
      const f = $('#themes iframe, #pv-canvas iframe');
      if (f) { f.remove(); relTimer = setTimeout(step, 12); return; }
      $$('.thumb').forEach((el) => ro.unobserve(el));
      $('#themes').innerHTML = $('#pv-canvas').innerHTML = '';
    };
    relTimer = setTimeout(step, 560);
  }
  const st = $('#ac-stage');
  if (id !== 4 && st) { ro.unobserve(st); st.innerHTML = ''; st.hidden = true; }
}

// L'étape sortante s'efface d'un côté, la suivante arrive de l'autre. Rien ne bloque la page.
const ORDER = ['1', '2', '3', '4', 'run', 'done'];
function slide(from, to) {
  if (CALM.matches) return;
  const dir = ORDER.indexOf(to.dataset.view) < ORDER.indexOf(from.dataset.view) ? -1 : 1;
  [from, to].forEach((v) => v.getAnimations().forEach((a) => a.cancel()));
  from.animate([{ opacity: 1, transform: 'none', visibility: 'visible' }, { opacity: 0, transform: `translateX(${-24 * dir}px)`, visibility: 'visible' }], { duration: 140, easing: 'ease-out' });
  to.animate([{ opacity: 0, transform: `translateX(${44 * dir}px)` }, { opacity: 1, transform: 'none' }], { duration: 460, delay: 40, easing: EASE, fill: 'backwards' });
}

function showView(id) {
  releasePreviews(id);
  const from = $('.view.on'), to = $(`.view[data-view="${id}"]`);
  $$('.view').forEach((v) => v.classList.toggle('on', v === to));
  if (from && from !== to) slide(from, to);
  to.scrollTop = 0;
  const wizard = typeof id === 'number';
  $('#nav-btns').style.display = wizard ? '' : 'none';
  $('#stepper').style.visibility = id === 'noobs' || id === 'error' ? 'hidden' : 'visible';
  if (wizard) {
    S.step = id;
    $$('#stepper button').forEach((b) => {
      const n = +b.dataset.step;
      b.classList.toggle('on', n === id);
      b.classList.toggle('done', n < id);
    });
    $$('#stepper .sep').forEach((s, i) => s.classList.toggle('done', i + 1 < id));
    $('#prev').style.visibility = id > 1 ? 'visible' : 'hidden';
    $('#next').hidden = id === 4;
    $('#go').hidden = id !== 4;
    $('#express').hidden = id !== 1;
  }
  $$('#stepper button').forEach((b) => { b.disabled = !wizard || S.busy; });
}

// `force` : réaffiche l'étape même si elle est déjà la dernière visitée (retour de l'écran final).
async function goStep(n, force = false) {
  if (S.busy || (n === S.step && !force)) return;
  if (S.step === 3 && Easy.stopMedia) Easy.stopMedia();
  if (S.step === 1 || S.step === 2 || S.step === 3) {
    readBrand();
    readDevices();
    const linked = linkChannel();
    if (!(await saveCfg())) return;
    if (linked) toast(`Chat et alertes branchés sur twitch.tv/${linked}. Ta chaîne a un autre nom ? Change-la à l'étape 4.`, 'good');
  }
  showView(n);
  if (n === 1 && Easy.enterDest) Easy.enterDest();
  if (n === 2) enterLook();
  if (n === 3) { renderVod(); if (Date.now() - detectedAt > 5000) detectHardware(); }
  if (n === 4 && Easy.enterLaunch) await Easy.enterLaunch();
}
$('#next').addEventListener('click', () => goStep(S.step + 1));
// Un seul clic depuis l'accueil : matériel, look et qualité sont déjà choisis, il ne reste que l'étape 4.
$('#express').addEventListener('click', async (e) => {
  const b = e.currentTarget;
  b.disabled = true;
  try { await detectHardware(); await goStep(4); } finally { b.disabled = false; }
  if (S.step === 4) toast('Look, micro et caméra choisis pour toi. Tu peux tout changer aux étapes 2 et 3.', 'good');
});
$('#prev').addEventListener('click', () => goStep(S.step - 1));
$$('#stepper button').forEach((b) => b.addEventListener('click', () => goStep(+b.dataset.step)));

async function saveCfg() {
  const cfg = structuredClone(S.cfg);
  cfg.branding.socials = cfg.branding.socials.filter((s) => s.handle.trim());
  try { await invoke('save_config', { cfg }); window.Space?.paint(); return true; }
  catch (e) { toast('Impossible d\'enregistrer : ' + e, 'bad'); return false; }
}

// ── 1. Style ──────────────────────────────────────────────────────────────
function renderPresets() {
  $('#presets').innerHTML = S.presets.map((p) => `
    <button class="preset ${p.id === S.preset ? 'sel' : ''}" data-id="${esc(p.id)}" aria-pressed="${p.id === S.preset}" title="${esc(p.description)}">
      <span class="ico">${ICONS[p.id] ?? ICONS._}</span>
      <h2>${esc(p.name)}</h2>
      <p>${esc(SHORT[p.id] ?? p.description)}</p>
      <span class="check">${CHECK_SVG}</span>
    </button>`).join('');
}
$('#presets').addEventListener('click', (e) => {
  const b = e.target.closest('.preset');
  if (!b) return;
  S.preset = b.dataset.id;
  $$('.preset').forEach((x) => { x.classList.toggle('sel', x === b); x.setAttribute('aria-pressed', x === b); });
  if (Easy.refresh) Easy.refresh(); // le débit dépend du style
});
$('#presets').addEventListener('dblclick', (e) => { if (e.target.closest('.preset')) goStep(2); });

// Plateforme pour laquelle OBS a été préparé : notée à chaque « Préparer et lancer » (easy.js). Configuration
// plus ancienne : le format dit si c'est TikTok seul, sinon c'est la destination enregistrée à l'ouverture.
const PREPARED = 'livesetup.prepare-pour';
function preparedFor(dest) {
  const vert = /-vertical$/.test(S.status?.installed_preset || '');
  try {
    if (dest) localStorage.setItem(PREPARED, dest);
    const d = localStorage.getItem(PREPARED);
    if (d && (d === 'tiktok') === vert) return d;
  } catch { /* stockage indisponible */ }
  return vert ? 'tiktok' : S.openedFor === 'both' ? 'both' : 'twitch';
}
function renderInstalledBanner() {
  const st = S.status, b = $('#installed-banner');
  const p = st && S.presets.find((x) => x.id === baseId(st.installed_preset));
  if (!p) { b.hidden = true; return; }
  b.hidden = false;
  b.classList.remove('hero');
  const fmt = /-vertical$/.test(st.installed_preset) ? ' (vertical)' : '';
  if (st.overlays_outdated) {
    b.innerHTML = `${CHECK_ICONS.warn}<span><b>LiveSetup a été mis à jour.</b> Clique sur « Préparer et lancer mon OBS » à l'étape 4 pour mettre OBS à jour aussi.</span>`;
    return;
  }
  // Déjà préparé pour cette destination : le live est à un clic, sans repasser par les étapes.
  if (preparedFor() !== S.dest) {
    b.innerHTML = `${CHECK_ICONS.ok}<span>OBS est prêt avec <b>${esc(p.name)}${fmt}</b>. Pour changer de plateforme, continue jusqu'à l'étape 4.</span>`;
    return;
  }
  b.classList.add('hero');
  const where = { twitch: 'Twitch', tiktok: 'TikTok', both: 'Twitch + TikTok' }[S.dest];
  b.innerHTML = `<span><b>Ton stream est prêt</b><small>${esc(`${where} · ${p.name}`)}</small></span><button type="button" class="btn primary big" data-golive><svg viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>Lancer mon live</button>`;
}

// ── 2. Look ───────────────────────────────────────────────────────────────
const BRAND_TEXT = ['pseudo', 'starting_title', 'starting_subtitle', 'brb_title', 'brb_subtitle', 'ending_title', 'ending_subtitle', 'font'];
const LOOK_TEXTS = BRAND_TEXT.slice(1, 7); // même ordre que ThemeInfo.texts
const BRAND_COLORS = ['accent', 'accent2', 'background'];

// Barre d'objectif, puis réglages propres au look : effets d'alerte, transition et ambiances.
const look = () => S.themes.find((x) => x.id === S.cfg.branding.theme) || S.themes[0];
const ALERT_FX = [['bloom', 'Bloom'], ['split', 'Color Split'], ['crt', 'CRT / Scanlines'], ['vhs', 'VHS Slice'], ['ghost', 'Ghost Rift']];
const GOAL_LABELS = { followers: 'Objectif followers', subs: 'Objectif subs' };
const GOAL_FIELDS = ['kind', 'label', 'current', 'target', 'tiktok_current', 'tiktok_target'];
$('#fx-chips').innerHTML = ALERT_FX.map(([id, name]) => `<label class="afx"><input type="checkbox" value="${id}"><span>${name}</span></label>`).join('');
function renderPalettes() {
  const list = look().palettes, b = S.cfg.branding;
  $('#palette-field').hidden = list.length < 2;
  $('#palettes').innerHTML = list.length < 2 ? '' : list.map((p, i) => {
    const on = [b.accent, b.accent2, b.background].every((c, k) => c.toUpperCase() === p.colors[k]);
    return `<button type="button" role="radio" aria-checked="${on}" class="${on ? 'on' : ''}" data-i="${i}"><i style="background:linear-gradient(135deg, ${p.colors[0]} 0 58%, ${p.colors[1]} 58%)"></i>${esc(p.name)}</button>`;
  }).join('');
}
function renderPseudoLink() {
  const t = Twitch.state, p = (S.cfg.branding.pseudo || '').trim().toLowerCase();
  $('#pseudo-twitch').hidden = !t || !t.available || (Twitch.linked() && p === t.login.toLowerCase());
}
$('#pseudo-twitch').addEventListener('click', () => Twitch.takeName());
// Girly : le titre de la pause choisit le chaton (même règle dans girly/theme.js).
const CAT_BACK = /revien|retour|brb/i;
function renderDeluxe() {
  renderPseudoLink();
  const tr = !!look().transition, g = S.cfg.branding.goal;
  $('#tr-field').hidden = $('#act-transition').hidden = !tr;
  $('#fx-field').hidden = !look().alert_fx;
  $('#next-hint').hidden = !['team-ngp', 'girly'].includes(look().id);
  $('#cats-field').hidden = look().id !== 'girly';
  $('#b-cat_box').checked = CAT_BACK.test(S.cfg.branding.brb_title);
  $('#tr-name').textContent = look().transition_name;
  $('#pv-actions [data-act="scene"]').hidden = tr;
  // Twitch et TikTok n'ont pas les mêmes followers : un réglage pour chaque plateforme choisie.
  $('#goal-form').hidden = !g.enabled || S.dest === 'tiktok';
  $('#goal-tiktok').hidden = !g.enabled || S.dest === 'twitch';
  const linked = g.kind === 'followers' && Twitch.linked();
  $('#g-current').disabled = linked;
  $('#g-current-lbl').textContent = linked ? 'En direct de Twitch' : g.kind === 'subs' ? 'Subs au départ' : 'Aujourd\'hui';
  $('#g-hint').innerHTML = g.kind === 'subs' ? 'Chaque sub reçu pendant tes lives s\'ajoute au nombre de départ.'
    : linked ? `Vrai total de <b>twitch.tv/${esc(Twitch.state.login)}</b>, mis à jour à chaque follow.`
    : 'Lie ton compte Twitch pour afficher ton vrai nombre de followers en direct. <button type="button" class="link" id="g-link">Lier mon compte</button>';
}
function fillBrandForm() {
  const b = S.cfg.branding;
  BRAND_TEXT.forEach((f) => { $('#b-' + f).value = b[f]; });
  BRAND_COLORS.forEach((f) => { $('#b-' + f).value = b[f].toLowerCase(); });
  $('#b-countdown').value = Math.min(b.countdown_minutes, 30);
  $('#g-enabled').checked = b.goal.enabled;
  GOAL_FIELDS.forEach((k) => { $('#g-' + k).value = b.goal[k]; });
  $$('#fx-chips input').forEach((i) => { i.checked = b.alert_fx.includes(i.value); });
  $('#b-transition').checked = b.transition;
  $('#b-cam_mascot').checked = b.cam_mascot;
  renderCountdown();
  renderSocials();
  renderPalettes();
  renderDeluxe();
}
function renderCountdown() {
  const v = +$('#b-countdown').value;
  $('#cd-out').textContent = v ? `${v} min` : 'désactivé';
}
function readBrand() {
  if (!S.cfg) return;
  const b = S.cfg.branding;
  BRAND_TEXT.forEach((f) => { b[f] = $('#b-' + f).value; });
  BRAND_COLORS.forEach((f) => { b[f] = $('#b-' + f).value.toUpperCase(); });
  b.countdown_minutes = +$('#b-countdown').value;
  b.pseudo = b.pseudo.trim();
  const int = (id, min) => Math.min(9999999, Math.max(min, Math.round(+$(id).value) || 0));
  b.goal = { enabled: $('#g-enabled').checked, kind: $('#g-kind').value, label: $('#g-label').value.trim() || GOAL_LABELS[$('#g-kind').value], current: int('#g-current', 0), target: int('#g-target', 1), tiktok_current: int('#g-tiktok_current', 0), tiktok_target: int('#g-tiktok_target', 1) };
  b.alert_fx = $$('#fx-chips input').filter((i) => i.checked).map((i) => i.value);
  b.transition = $('#b-transition').checked;
  b.cam_mascot = $('#b-cam_mascot').checked;
}
function renderSocials() {
  const list = S.cfg.branding.socials;
  $('#socials').innerHTML = list.map((s, i) => `
    <div class="social-row">
      <select data-i="${i}" data-k="network" aria-label="Réseau">${NETWORKS.map(([id, name]) => `<option value="${id}" ${id === s.network ? 'selected' : ''}>${name}</option>`).join('')}</select>
      <input data-i="${i}" data-k="handle" value="${esc(s.handle)}" placeholder="${s.network === 'web' ? 'monsite.fr' : 'identifiant'}" maxlength="60" spellcheck="false" aria-label="Identifiant">
      <button type="button" data-del="${i}" title="Retirer" aria-label="Retirer">✕</button>
    </div>`).join('');
  $('#add-social').hidden = list.length >= 6;
}

// Vignettes : rendu réduit (`?thumb` : décor à ~0,4 px/px, 24 i/s) et **une seule vignette animée à
// la fois** (celle survolée) ; les autres s'arrêtent sur leur image après l'entrée (setPaused).
// Trois écrans animés en 1920×1080 en plus de l'aperçu chargeraient la carte graphique pour rien
// quand un jeu tourne.
const THUMB_SETTLE_MS = 2600; // durée de l'animation d'entrée avant la pause
let thumbHover = null;
function thumbPause(btn, paused) {
  const f = $('iframe', btn);
  if (f && f.contentWindow) f.contentWindow.postMessage({ livesetup: { method: 'setPaused', args: [paused] } }, '*');
}
function renderThemes() {
  if (S.step !== 2) return; // rendu différé arrivé après un changement d'étape
  $$('.thumb').forEach((el) => ro.unobserve(el));
  S.thumbVer++;
  $('#themes').innerHTML = S.themes.map((t) => `
    <button class="theme ${t.id === S.cfg.branding.theme ? 'sel' : ''}" data-id="${t.id}" aria-pressed="${t.id === S.cfg.branding.theme}" title="${esc(t.description)}">
      <div class="thumb"></div>
      <div class="theme-info"><span><b>${esc(t.name)}</b><small>${credit(t.id, SHORT[t.id] ?? t.description)}</small></span>
        <span class="swatches">${t.palettes[0].colors.map((c) => `<i style="background:${c}"></i>`).join('')}</span></div>
    </button>`).join('');
  // Une vignette après l'autre, une fois l'étape en place : le grand aperçu passe avant.
  const ver = S.thumbVer, all = $$('.thumb');
  const next = (i) => {
    const el = all[i];
    if (!el || ver !== S.thumbVer) return;
    const btn = el.closest('.theme');
    el.innerHTML = frame(`${OV}/${btn.dataset.id}/palette/starting_soon.html?thumb&v=${ver}`, 1920, 1080);
    ro.observe(el);
    fitFrames(el);
    const go = setTimeout(() => next(i + 1), 900); // vignette hors de l'écran : son chargement attend, pas les autres
    $('iframe', el).addEventListener('load', () => {
      clearTimeout(go);
      setTimeout(() => next(i + 1), 60);
      setTimeout(() => { if (thumbHover !== btn) thumbPause(btn, true); }, THUMB_SETTLE_MS);
    }, { once: true });
  };
  setTimeout(() => next(0), CALM.matches ? 0 : 380);
}
$('#themes').addEventListener('pointerover', (e) => {
  const b = e.target.closest('.theme');
  if (!b || b === thumbHover) return;
  if (thumbHover) thumbPause(thumbHover, true);
  thumbHover = b;
  thumbPause(b, false);
});
$('#themes').addEventListener('pointerleave', () => { if (thumbHover) thumbPause(thumbHover, true); thumbHover = null; });
// Le lien ne choisit pas le look ; au clavier, Entrée l'ouvre aussi.
function openCredit(e) {
  const l = e.target.closest('[data-credit]');
  if (!l || (e.type === 'keydown' && e.key !== 'Enter')) return false;
  e.preventDefault();
  invoke('easy_open_help', { which: l.dataset.credit }).catch((err) => toast(String(err), 'bad'));
  return true;
}
$('#themes').addEventListener('keydown', openCredit);
$('#themes').addEventListener('click', (e) => {
  if (openCredit(e)) return;
  const b = e.target.closest('.theme');
  if (!b || b.dataset.id === S.cfg.branding.theme) return;
  readBrand();
  const before = look().texts;
  S.cfg.branding.theme = b.dataset.id;
  // Textes jamais personnalisés : ceux du nouveau look. Les tiens ne bougent pas.
  LOOK_TEXTS.forEach((f, i) => { if (S.cfg.branding[f].trim() === before[i]) S.cfg.branding[f] = look().texts[i]; });
  LOOK_TEXTS.forEach((f) => { $('#b-' + f).value = S.cfg.branding[f]; });
  renderDeluxe();
  applyPalette();
  $$('.theme').forEach((x) => { x.classList.toggle('sel', x === b); x.setAttribute('aria-pressed', x === b); });
  pushPreview(true);
});
function applyPalette(i = 0) {
  [S.cfg.branding.accent, S.cfg.branding.accent2, S.cfg.branding.background] = look().palettes[i].colors;
  BRAND_COLORS.forEach((f) => { $('#b-' + f).value = S.cfg.branding[f].toLowerCase(); });
  renderPalettes();
}
$('#palettes').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  applyPalette(+b.dataset.i);
  liveColors();
});
// Couleurs appliquées à chaud (setTheme) : l'aperçu ne se recharge pas.
function liveColors() {
  const b = S.cfg.branding;
  pvCall('setTheme', [{ accent: b.accent, accent2: b.accent2, bg: b.background }]);
  pushPreview(false, false, false);
}
$('#reset-palette').addEventListener('click', () => { applyPalette(); pushPreview(true); });

// Rectangle [x, y, w, h] en fraction du canvas → style CSS + taille en pixels de la source.
function place(r, cw, ch) {
  return { style: `left:${r[0] * 100}%;top:${r[1] * 100}%`, mock: `left:${r[0] * 100}%;top:${r[1] * 100}%;width:${r[2] * 100}%;height:${r[3] * 100}%`, w: Math.round(r[2] * cw), h: Math.round(r[3] * ch) };
}
// Caméra factice dans la fenêtre du cadre : position et découpe identiques à OBS (cam-shape.js).
function camMock(r, cw, ch) {
  const w = Math.round(r[2] * cw), h = Math.round(r[3] * ch), c = window.camWindow(S.cfg.branding.theme, w, h);
  const pc = (v, t) => (v / t) * 100 + '%';
  return `<div class="cam-mock" style="left:${pc(Math.round(r[0] * cw) + c.x, cw)};top:${pc(Math.round(r[1] * ch) + c.y, ch)};width:${pc(c.w, cw)};height:${pc(c.h, ch)};clip-path:${c.clip}"></div>`;
}
// Positions calculées par le même code que l'injection (layout::adapt), pour le style, le format et
// le look choisis : l'aperçu ne peut pas s'écarter d'OBS. Clé → positions (null : échec).
const LAYOUTS = {};
let layoutPending = '';
function layoutFor(theme, fmt) {
  const goal = S.cfg.branding.goal.enabled, key = [S.preset, fmt, theme, goal].join('|');
  if (LAYOUTS[key]) return LAYOUTS[key];
  if (layoutPending !== key) {
    layoutPending = key;
    invoke('preview_layout', { presetId: S.preset || '', format: fmt, theme, goal })
      .then((l) => { LAYOUTS[key] = l; if (layoutPending === key) { layoutPending = ''; if (l) renderPreview(); } })
      .catch((e) => { layoutPending = ''; $('#brand-err').textContent = 'Aperçu indisponible : ' + e; });
  }
  return null;
}

// L'image de jeu montre minimap, score, vie et munitions ; le killfeed, absent, est indiqué en pointillés.
const HUD_GHOSTS = [['killfeed', [0.76, 0.04, 0.225, 0.13]]]
  .map(([n, r]) => `<i class="ghost" style="left:${r[0] * 100}%;top:${r[1] * 100}%;width:${r[2] * 100}%;height:${r[3] * 100}%">${n}</i>`).join('');

function renderPreview() {
  if (S.step !== 2) return; // rendu différé arrivé après un changement d'étape
  const th = S.cfg.branding.theme, v = ++S.pvVer, c = $('#pv-canvas'), vert = vertical();
  const [cw, ch] = vert ? [1080, 1920] : [1920, 1080];
  const src = (f, demo) => `${OV}/${th}/${f}.html?v=${v}${demo ? '&demo' : ''}${vert ? '&fmt=v' : ''}`;
  const at = (el, r, demo) => { const p = place(r, cw, ch); return frame(src(el, demo), p.w, p.h, p.style); };
  c.dataset.base = cw;
  $('#stage').classList.toggle('portrait', vert);
  $('#safe-toggle').hidden = !vert;
  $('#pv-fmt').hidden = S.dest !== 'both';
  $$('#pv-fmt button').forEach((b) => b.classList.toggle('on', b.dataset.fmt === S.pvFmt));
  $('#pv-hint').textContent = vert
    ? 'Zones hachurées : cachées par TikTok.'
    : 'Exactement ce que verront tes viewers.';
  const scenes = layoutFor(th, vert ? 'vertical' : 'horizontal');
  const L = scenes && (S.pvEl === 'talk' ? scenes.find((x) => x.talk) || scenes[0] : scenes[0]);
  if (scenes) $('#pv-tabs [data-el="talk"]').hidden = !scenes.some((x) => x.talk);
  if (scenes) $('#pv-tabs [data-el="scene"]').textContent = scenes[0].scene === 'Jeu' ? 'Scène de jeu' : 'Scène ' + scenes[0].scene;
  let html;
  if (S.pvEl === 'scene' || S.pvEl === 'talk') {
    if (!L) return; // positions demandées à Rust : l'aperçu se dessine à leur arrivée
    // Reproduit la scène principale du style : image (jeu, webcam plein écran, flux), webcam +
    // cadre, bandeau, chat et alertes. Un élément absent de la scène n'est pas montré.
    const box = (cls, r, inner = '') => `<div class="${cls}" style="${place(r, cw, ch).mock}">${inner}</div>`;
    const FULL = [0, 0, 1, 1];
    html = (L.backdrop ? frame(src('backdrop'), cw, ch) : '') + (L.talk ? frame(src('just_chatting'), cw, ch) : '')
      + (L.cam_full ? box('cam-mock', FULL) : box('game' + (L.hud ? ' hud' : ''), L.game || FULL, L.hud ? HUD_GHOSTS : ''))
      + (L.cam ? camMock(L.cam, cw, ch) : '')
      + (L.frame ? at('webcam_frame', L.frame) : '')
      + (L.bar ? at('info_bar', L.bar) : '')
      + (L.goal ? at('goal', L.goal) : '')
      + (L.chat ? at('chat', L.chat, true) : '')
      + (L.alerts ? at('alerts', L.alerts, true) : '');
  } else if (S.pvEl === 'webcam_frame') {
    const r = vert ? [0.04, 0.3, 0.92, 0.36] : [0.2135, 0.136, 0.573, 0.729];
    html = camMock(r, cw, ch) + at('webcam_frame', r);
  } else {
    html = frame(src(S.pvEl), cw, ch);
  }
  if (vert && $('#opt-safe').checked) {
    html += '<div class="safe top">En-tête TikTok</div><div class="safe right">Boutons</div><div class="safe bottom">Commentaires · saisie</div>';
  }
  // Pendant une transition, la nouvelle scène se charge dessous et n'apparaît qu'au point de coupure.
  const layer = document.createElement('div'), hold = pvTr && !pvTr.covered;
  layer.className = 'pv-layer' + (hold ? ' wait' : '');
  layer.innerHTML = html;
  $$(hold ? '.pv-layer.wait' : '.pv-layer', c).forEach((x) => x.remove());
  c.prepend(layer);
  // Couleurs changées pendant que les pages se chargeaient : appliquées dès leur arrivée.
  const colors = () => { const b = S.cfg.branding; return { accent: b.accent, accent2: b.accent2, bg: b.background }; }, drawn = JSON.stringify(colors());
  $$('iframe', layer).forEach((f) => f.addEventListener('load', () => {
    if (f.contentWindow && JSON.stringify(colors()) !== drawn) f.contentWindow.postMessage({ livesetup: { method: 'setTheme', args: [colors()] } }, '*');
  }, { once: true }));
  fitFrames(c);
  syncPvActions();
}
$('#opt-safe').addEventListener('change', () => renderPreview());

// ── Transition de scène dans l'aperçu : même dessin et même point de coupure que le Stinger d'OBS ──
let pvTr = null;
function pvStop() { if (pvTr) pvTr.stop(); }
function pvTransition(el) {
  pvStop();
  const c = $('#pv-canvas'), canvas = document.createElement('canvas'), b = S.cfg.branding;
  const tr = { covered: false, stop: () => {} };
  canvas.className = 'pv-tr';
  c.append(canvas);
  pvTr = tr;
  showTab(el);
  pvCall('setState', [{ scene: 'LiveSetup:' + el }]);
  tr.stop = Stinger.play(look().transition, canvas, { accent: b.accent, accent2: b.accent2, bg: b.background }, () => {
    tr.covered = true;
    const next = $('.pv-layer.wait', c);
    if (!next) return; // positions pas encore reçues : renderPreview() remplacera la scène
    $$('.pv-layer:not(.wait)', c).forEach((x) => x.remove());
    next.classList.remove('wait');
  }, () => { canvas.remove(); if (pvTr === tr) pvTr = null; });
}
// Change l'élément affiché : onglet, scène, puis dessin.
function showTab(el) {
  S.pvEl = el;
  $$('#pv-tabs button').forEach((x) => x.classList.toggle('on', x.dataset.el === el));
  renderPreview();
}
const nextScene = () => {
  const list = ['starting_soon', 'scene', 'talk', 'brb', 'ending'].filter((el) => !$(`#pv-tabs [data-el="${el}"]`).hidden);
  return list[(list.indexOf(S.pvEl) + 1) % list.length];
};

// ── Format de l'aperçu (Twitch + TikTok : bascule 16:9 / 9:16) ──
$('#pv-fmt').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b || b.dataset.fmt === S.pvFmt) return;
  S.pvFmt = b.dataset.fmt;
  renderPreview();
});

// Cliquer dans les textes d'un écran affiche cet écran dans l'aperçu.
$$('.txt-group').forEach((g) => g.addEventListener('focusin', () => {
  if (S.pvEl === g.dataset.pv) return;
  pvStop();
  showTab(g.dataset.pv);
}));

// ── Chat & alertes ──
function twitchChannel() {
  const s = S.cfg.branding.socials.find((x) => x.network === 'twitch' && x.handle.trim());
  if (!s) return '';
  const h = s.handle.trim().toLowerCase().replace(/\/+$/, '').split('/').pop().replace(/^@/, '');
  return /^[a-z0-9_]{2,25}$/.test(h) ? h : '';
}
// Pseudo utilisable tel quel comme chaîne Twitch (2 à 25 lettres, chiffres ou _).
function pseudoAsChannel() {
  const p = (S.cfg.branding.pseudo || '').trim();
  return /^[A-Za-z0-9_]{2,25}$/.test(p) && p !== 'MonPseudo' ? p : '';
}
// Réseau Twitch retiré à la main : on ne le remet pas tout seul.
const NO_CHANNEL = 'livesetup.sans-chaine';
function noChannel(on) {
  try {
    if (on === undefined) return localStorage.getItem(NO_CHANNEL) === '1';
    if (on) localStorage.setItem(NO_CHANNEL, '1'); else localStorage.removeItem(NO_CHANNEL);
  } catch { /* stockage indisponible */ }
  return false;
}
// Sans chaîne, le chat et les alertes restent vides : le pseudo sert de chaîne par défaut dès qu'on
// streame sur Twitch (visible et modifiable aux étapes 2 et 4). Renvoie la chaîne ajoutée, sinon ''.
function linkChannel() {
  const other = S.cfg.branding.socials.some((x) => ['kick', 'youtube'].includes(x.network) && x.handle.trim());
  const p = pseudoAsChannel();
  if (S.dest === 'tiktok' || twitchChannel() || other || noChannel() || !p) return '';
  useChannel(p);
  return p.toLowerCase();
}
// « Zéro doublon » : le pseudo saisi au-dessus devient la chaîne Twitch.
function useChannel(handle) {
  noChannel(false);
  const list = S.cfg.branding.socials;
  const tw = list.find((x) => x.network === 'twitch');
  if (tw) tw.handle = handle; else list.unshift({ network: 'twitch', handle });
  if ($('#socials')) renderSocials();
  renderChatStatus();
}
window.useChannel = useChannel;
window.pseudoAsChannel = pseudoAsChannel;
function renderChatStatus() {
  const ch = twitchChannel(), el = $('#chat-status');
  if (S.dest === 'tiktok' && !ch) {
    el.className = 'chat-status ok';
    el.innerHTML = `${CHECK_ICONS.info}<span>TikTok affiche déjà tes commentaires.</span>`;
    return;
  }
  const p = pseudoAsChannel();
  el.className = 'chat-status ' + (ch ? 'ok' : 'warn');
  el.innerHTML = ch
    ? `${CHECK_ICONS.ok}<span>Chat et alertes de <b>twitch.tv/${esc(ch)}</b></span>`
    : p
      ? `${CHECK_ICONS.warn}<span>Ta chaîne Twitch, c'est <b>${esc(p)}</b> ? <button type="button" class="btn small" id="use-pseudo">Utiliser ${esc(p)}</button></span>`
      : `${CHECK_ICONS.warn}<span>Ajoute ton <b>Twitch</b> au-dessus pour afficher ton chat.</span>`;
}
$('#chat-status').addEventListener('click', (e) => {
  if (!e.target.closest('#use-pseudo')) return;
  const p = pseudoAsChannel();
  if (!p) return;
  useChannel(p);
  pushPreview();
  toast(`Chat et alertes branchés sur twitch.tv/${p.toLowerCase()}.`, 'good');
});
ro.observe($('#pv-canvas'));
$('#pv-tabs').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b || b.dataset.el === S.pvEl) return;
  // Changer de scène joue la transition, comme dans OBS (la webcam seule n'est pas une scène).
  const plays = look().transition && S.cfg.branding.transition && !Stinger.reduced() && ![S.pvEl, b.dataset.el].includes('webcam_frame');
  if (plays) return pvTransition(b.dataset.el);
  pvStop();
  showTab(b.dataset.el);
});

// ── Contrat des overlays dans l'aperçu ──────────────────────────────────────
// Mêmes appels que dans OBS (templates/overlays/_base/overlay-api.js) : postMessage vers chaque
// iframe d'aperçu (accepté uniquement depuis la fenêtre parente). `only` : élément ciblé.
function pvCall(method, args, only) {
  $$('#pv-canvas iframe').forEach((f) => {
    if (only && !new URL(f.src).pathname.endsWith(`/${only}.html`)) return;
    f.contentWindow && f.contentWindow.postMessage({ livesetup: { method, args } }, '*');
  });
}
// Alertes de démonstration : les 6 types, à tour de rôle.
const DEMO_ALERTS = [
  { kind: 'follow', kicker: 'Nouveau follow', name: 'Lunaa', detail: 'Merci pour le follow !', test: true },
  { kind: 'sub', kicker: 'Nouveau sub', name: 'Kaelyn', detail: 'Sub Tier 1', test: true },
  { kind: 'gift', kicker: 'Subs offerts', name: 'NoxFR', detail: '5 subs offerts à la commu !', test: true },
  { kind: 'tip', kicker: 'Nouveau don', name: 'Marco', detail: '5 € pour les croquettes !', test: true },
  { kind: 'raid', kicker: 'Raid en approche', name: 'StreamerAmi', detail: '128 raiders débarquent !', test: true },
  { kind: 'bits', kicker: 'Bits', name: 'pixel_tom', detail: '500 bits envoyés', test: true },
];
let demoAlert = 0;
$('#pv-actions').addEventListener('click', (e) => {
  const act = (e.target.closest('button') || {}).dataset?.act;
  if (act === 'alert') {
    const fresh = S.pvEl !== 'scene' && S.pvEl !== 'talk';
    if (fresh) { pvStop(); showTab('scene'); }
    // Laisse le temps aux iframes rechargées de brancher le contrat.
    setTimeout(() => pvCall('triggerAlert', [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]], 'alerts'), fresh ? 900 : 0);
  } else if (act === 'transition') {
    pvTransition(nextScene());
  } else if (act === 'scene') {
    // Comme OBS : la page reçoit le changement de scène (sortie, glitch…), puis la source de la
    // scène suivante redémarre (`restart_when_active`) et rejoue son entrée.
    pvCall('setState', [{ scene: 'LiveSetup:aperçu-' + Date.now() }]);
    setTimeout(renderPreview, 900);
  } else if (act === 'countdown') {
    if (S.pvEl !== 'starting_soon') { pvStop(); showTab('starting_soon'); setTimeout(() => pvCall('setCountdown', [10]), 1200); }
    else pvCall('setCountdown', [10]);
  }
});
function syncPvActions() {
  const fullScreen = ['starting_soon', 'brb', 'ending'].includes(S.pvEl);
  $('#pv-actions [data-act="scene"]').disabled = !(fullScreen || S.pvEl === 'scene' || S.pvEl === 'talk');
}

let pvTimer;
// `reload` faux : la marque est seulement transmise au backend (prochains rendus) ; l'aperçu
// courant a déjà été mis à jour à chaud par le contrat (couleurs).
function pushPreview(now = false, thumbs = false, reload = true) {
  clearTimeout(pvTimer);
  pvTimer = setTimeout(async () => {
    readBrand();
    const b = structuredClone(S.cfg.branding);
    b.socials = b.socials.filter((s) => s.handle.trim());
    try {
      await invoke('set_preview_branding', { branding: b });
      $('#brand-err').textContent = '';
      if (reload) renderPreview();
      if (thumbs) renderThemes();
    } catch (e) { $('#brand-err').textContent = String(e); }
  }, now ? 0 : 350);
}

// Total de followers relu chez Twitch : formulaire, aperçu et prochaine préparation d'OBS suivent.
async function setFollowers(n) {
  const g = S.cfg?.branding.goal;
  if (!g || g.kind !== 'followers' || n == null || g.current === n) return;
  g.current = n;
  $('#g-current').value = n;
  await saveCfg();
  if (S.step === 2) pushPreview();
}
// Followers TikTok : enregistrés, puis envoyés aux pages 9:16 déjà ouvertes dans OBS.
async function setTiktok(n) {
  n = Math.min(9999999, Math.max(0, Math.round(+n) || 0));
  S.cfg.branding.goal.tiktok_current = n;
  $('#g-tiktok_current').value = n;
  if (!(await saveCfg())) return false;
  if (S.status?.obs_running) await invoke('obs_overlay', { method: 'setGoal', args: [{ tiktok: n }] }).catch(() => {});
  return true;
}
$('#g-tiktok_current').addEventListener('change', (e) => setTiktok(e.target.value));
$('#g-hint').addEventListener('click', (e) => { if (e.target.closest('#g-link')) { Space.open(); Twitch.connect(); } });

$('#brand-form').addEventListener('submit', (e) => e.preventDefault());
$('#brand-form').addEventListener('input', (e) => {
  const t = e.target;
  if (t.dataset.k) {
    S.cfg.branding.socials[+t.dataset.i][t.dataset.k] = t.value;
    if (t.dataset.k === 'network') renderSocials();
  }
  if (t.id === 'b-countdown') renderCountdown();
  if (t.id === 'b-cat_box') {
    [$('#b-brb_title').value, $('#b-brb_subtitle').value] = t.checked ? ['Je / reviens', 'Petite pause'] : look().texts.slice(2, 4);
    if (S.pvEl !== 'brb') { readBrand(); pvStop(); showTab('brb'); }
  }
  if (t.id === 'b-brb_title') $('#b-cat_box').checked = CAT_BACK.test(t.value);
  if (t.id === 'g-kind' && Object.values(GOAL_LABELS).includes($('#g-label').value.trim())) $('#g-label').value = GOAL_LABELS[t.value];
  // Des followers ne sont pas des subs : le nombre affiché ne passe pas de l'un à l'autre.
  if (t.id === 'g-kind') $('#g-current').value = (t.value === 'followers' && Twitch.linked() && Twitch.state.followers) || 0;
  if (t.id.startsWith('g-')) { readBrand(); renderDeluxe(); }
  // La transition ne change rien aux pages : inutile de les recharger.
  if (t.id === 'b-transition') return pushPreview(false, false, false);
  if (t.dataset.k) renderChatStatus();
  // Couleurs : appliquées à chaud, sans rechargement ni clignotement.
  if (BRAND_COLORS.some((c) => t.id === 'b-' + c)) {
    readBrand();
    const b = S.cfg.branding;
    renderPalettes();
    if ([b.accent, b.accent2, b.background].every((c) => /^#[0-9A-F]{6}$/.test(c))) return liveColors();
  }
  // Pseudo : mis à jour à chaud partout (vignettes comprises), sans recharger aucune page.
  if (t.id === 'b-pseudo') {
    readBrand();
    renderChatStatus();
    renderPseudoLink();
    const msg = { livesetup: { method: 'setTheme', args: [{ pseudo: S.cfg.branding.pseudo }] } };
    $$('#themes iframe, #pv-canvas iframe').forEach((f) => f.contentWindow && f.contentWindow.postMessage(msg, '*'));
    return pushPreview(false, false, false);
  }
  pushPreview();
});
$('#fx-test').addEventListener('click', () => $('#pv-actions [data-act="alert"]').click());
$('#socials').addEventListener('click', (e) => {
  if (e.target.dataset.del === undefined) return;
  const [gone] = S.cfg.branding.socials.splice(+e.target.dataset.del, 1);
  if (gone && gone.network === 'twitch') noChannel(true);
  renderSocials();
  renderChatStatus();
  pushPreview();
});
$('#add-social').addEventListener('click', () => {
  const used = new Set(S.cfg.branding.socials.map((s) => s.network));
  const net = (NETWORKS.find(([id]) => !used.has(id)) ?? NETWORKS[0])[0];
  S.cfg.branding.socials.push({ network: net, handle: '' });
  renderSocials();
  $('#socials .social-row:last-child input').focus();
});

async function enterLook() {
  fillBrandForm();
  readBrand();
  if (S.dest !== 'both') S.pvFmt = S.dest === 'tiktok' ? 'vertical' : 'horizontal';
  renderChatStatus();
  const b = structuredClone(S.cfg.branding);
  b.socials = b.socials.filter((s) => s.handle.trim());
  try { await invoke('set_preview_branding', { branding: b }); } catch (e) { $('#brand-err').textContent = String(e); }
  renderThemes();
  renderPreview();
}

// ── 3. Matériel ───────────────────────────────────────────────────────────
function fillAudio(sel, devices, saved) {
  const def = devices.find((d) => d.is_default);
  // Appareil enregistré mais débranché : il reste choisi (OBS le reprendra tout seul une fois
  // rebranché), au lieu d'être remplacé en silence par celui de Windows.
  const gone = saved && saved.id && !devices.some((d) => d.id === saved.id);
  sel.innerHTML = `<option value="">${def ? esc(def.name) + ' (par défaut)' : 'Par défaut de Windows'}</option>`
    + (gone ? `<option value="${esc(saved.id)}" selected>${esc(saved.name || 'Appareil enregistré')} (débranché)</option>` : '')
    + devices.map((d) => `<option value="${esc(d.id)}" ${saved && saved.id === d.id ? 'selected' : ''}>${esc(d.name)}</option>`).join('');
}
function renderHardware() {
  const d = S.det;
  if (!d) return;
  const gpu = d.gpus[0];
  const enc = d.encoders[0];
  const cards = [
    ['OBS Studio', d.obs ? 'Installé' : 'À installer', d.obs ? `Version ${d.obs.version ?? '?'}` : 'obsproject.com'],
    ['Carte graphique', gpu ? gpu.name : 'Non détectée', gpu ? `${(gpu.dedicated_vram_mb / 1024).toFixed(gpu.dedicated_vram_mb >= 10240 ? 0 : 1)} Go de mémoire vidéo` : ''],
    ['Vidéo encodée par', enc && enc !== 'x264' ? 'Ta carte graphique' : 'Ton processeur', enc && enc !== 'x264' ? 'Zéro impact sur tes FPS' : 'Garde des réglages légers'],
  ];
  $('#hw-screens').innerHTML = screenCard(d);
  $('#hw-summary').innerHTML = cards.map(([k, v, s]) => `<div class="hw-card"><small>${k}</small><b title="${esc(v)}">${esc(v)}</b><em>${esc(s)}</em></div>`).join('');
  renderVod();

  const m = S.cfg.audio_mapping;
  fillAudio($('#map-mic'), d.audio.inputs, m.mic);
  fillAudio($('#map-game'), d.audio.outputs, m.game);
  fillAudio($('#map-monitoring'), d.audio.outputs, m.monitoring);

  // Caméras branchées en ce moment (physiques d'abord) ; une caméra enregistrée mais
  // débranchée reste listée, marquée, pour ne pas perdre le choix de l'utilisateur.
  const camName = (id) => (id.split(':')[0] || '').replace(/#3A/g, ':').replace(/#22/g, '#');
  const cams = d.webcams ?? [];
  const saved = S.cfg.devices.webcam_device_id;
  const match = (id) => cams.find((c) => c.obs_id.toLowerCase() === String(id).toLowerCase() || c.name === camName(id));
  const camSel = $('#map-webcam');
  const opts = cams.map((c) => [c.obs_id, c.name + (c.is_virtual ? ' (virtuelle)' : '')]);
  if (saved && !match(saved)) opts.push([saved, camName(saved) + ' (débranchée)']);
  if (opts.length) {
    camSel.disabled = false;
    camSel.innerHTML = '<option value="">Je la choisirai dans OBS</option>'
      + opts.map(([id, label]) => `<option value="${esc(id)}">${esc(label)}</option>`).join('');
    const physical = cams.find((c) => !c.is_virtual);
    camSel.value = saved ? (match(saved)?.obs_id ?? saved) : (physical?.obs_id ?? '');
    const n = cams.filter((c) => !c.is_virtual).length;
    $('#cam-hint').textContent = n
      ? (n > 1 ? `${n} caméras trouvées` : 'Trouvée')
      : 'Débranchée : branche-la, elle apparaîtra ici';
  } else {
    camSel.disabled = true;
    camSel.innerHTML = '<option value="">Aucune caméra détectée</option>';
    $('#cam-hint').textContent = 'Branche-la, elle apparaîtra ici';
  }
  $('#hw-warns').innerHTML = d.warnings.map((w) => `<div class="warn-line">${esc(w)}</div>`).join('');
}
// Détection (≈ 1 s) : au démarrage, en revenant à l'étape 3, et quand un appareil est branché ou
// débranché pendant qu'elle est affichée.
let detecting = null, detectedAt = 0, plugTimer = 0;
const hwKey = (d) => JSON.stringify([d.audio, d.webcams, d.displays, d.gpus, d.encoders, d.obs, d.warnings]);
function detectHardware() {
  if (detecting) return detecting;
  detecting = invoke('detect_all').then((d) => {
    if (S.det && hwKey(S.det) === hwKey(d)) return;
    if (S.det && S.step === 3) readDevices(); // garde les choix en cours avant de réafficher
    S.det = d;
    renderHardware();
  }).catch(() => {
    if (S.det) return;
    $('#hw-warns').innerHTML = '<div class="warn-line">Ton matériel n\'a pas pu être lu. <button type="button" class="btn small" id="hw-retry">Réessayer</button></div>';
  }).finally(() => { detecting = null; detectedAt = Date.now(); });
  return detecting;
}
$('#hw-warns').addEventListener('click', (e) => { if (e.target.closest('#hw-retry')) detectHardware(); });
if (navigator.mediaDevices) {
  navigator.mediaDevices.addEventListener('devicechange', () => {
    clearTimeout(plugTimer);
    plugTimer = setTimeout(() => { if (S.step === 3 && !S.busy) detectHardware(); }, 800);
  });
}
// Écrans de gauche à droite, numérotés comme Windows les dispose. Le choix est enregistré dans
// la config (devices.monitor_id) : capture d'écran ET taille de l'image du stream suivent cet écran.
function sortedDisplays(d) {
  return [...(d.displays ?? [])].sort((a, b) => a.x - b.x || a.y - b.y);
}
function chosenDisplay(d) {
  const list = sortedDisplays(d), id = S.cfg.devices.monitor_id;
  return list.find((x) => id && x.monitor_id === id) ?? list.find((x) => x.primary) ?? list[0];
}
function screenCard(d) {
  const list = sortedDisplays(d), cur = chosenDisplay(d);
  if (!cur) return '<p class="mini">Aucun écran détecté</p>';
  if (list.length < 2) return `<div class="scr-one" title="${cur.width}×${cur.height} à ${cur.refresh_hz} Hz">Ton écran</div>`;
  return `<div class="scr-list" role="radiogroup" aria-label="Écran à capturer">${list.map((x, i) => `
      <button type="button" role="radio" class="scr-btn ${x === cur ? 'on' : ''}" title="${x.monitor_id ? (x.primary ? 'Écran principal de Windows · ' : '') + `${x.width}×${x.height} à ${x.refresh_hz} Hz` : 'Écran non reconnu par Windows : OBS prendra l\'écran principal'}" aria-checked="${x === cur}" data-mon="${esc(x.monitor_id ?? '')}" ${x.monitor_id ? '' : 'disabled'}>
        <b>Écran ${i + 1}</b><span>${x.primary ? 'principal' : `${x.width}×${x.height}`}</span></button>`).join('')}
    </div>`;
}
$('#hw-screens').addEventListener('click', (e) => {
  const b = e.target.closest('.scr-btn');
  if (!b || b.disabled || !S.det) return;
  S.cfg.devices.monitor_id = b.dataset.mon || null;
  $$('.scr-btn').forEach((x) => { x.classList.toggle('on', x === b); x.setAttribute('aria-checked', x === b); });
  toast(`${$('b', b).textContent} sera montré à tes viewers.`, 'good');
});

// ── Rediffusion Twitch sans musique (piste VOD) ──
function renderVod() {
  const show = S.dest !== 'tiktok';
  $('#vod-row').hidden = !show;
  $('#opt-vod').checked = !!S.cfg.vod_safe;
  $('#vod-tip').hidden = !S.cfg.vod_safe;
  $('#chat-row').hidden = !show;
  $('#opt-chat').checked = !S.cfg.hide_chat_dock;
}
$('#opt-chat').addEventListener('change', (e) => { S.cfg.hide_chat_dock = !e.target.checked; });
$('#opt-vod').addEventListener('change', (e) => {
  S.cfg.vod_safe = e.target.checked;
  renderVod();
});
$('#vod-mixer').addEventListener('click', () => invoke('easy_open_help', { which: 'volume-mixer' }).catch((err) => toast(String(err), 'bad')));

function readDevices() {
  if (!S.det || !S.cfg) return;
  const pick = (role, sel, list) => {
    const id = $(sel).value;
    if (!id) { delete S.cfg.audio_mapping[role]; return; }
    const dv = list.find((x) => x.id === id);
    const old = S.cfg.audio_mapping[role];
    S.cfg.audio_mapping[role] = { id, name: dv ? dv.name : old && old.id === id ? old.name : id };
  };
  pick('mic', '#map-mic', S.det.audio.inputs);
  pick('game', '#map-game', S.det.audio.outputs);
  pick('monitoring', '#map-monitoring', S.det.audio.outputs);
  S.cfg.devices.webcam_device_id = $('#map-webcam').value || null;
  S.cfg.calibrated = true;
}

// Transition d'OBS : fabriquée ici (≈ 10 s, une fois par couleurs et format), puis gardée par Rust.
// Un échec ne bloque jamais le lancement : OBS garde alors son fondu.
async function buildTransition(vert, onStart) {
  try {
    const want = await invoke('transition_wanted', { presetId: S.preset || '', vertical: vert });
    if (!want) return true;
    if (onStart) onStart();
    const bytes = await new Promise((ok, ko) => {
      const w = new Worker('transition-worker.js');
      const end = (f, v) => { clearTimeout(timer); w.terminate(); f(v); };
      const timer = setTimeout(() => end(ko, new Error('fabrication trop longue')), 120000);
      w.onmessage = (e) => (e.data.bytes ? end(ok, e.data.bytes) : end(ko, new Error(e.data.error)));
      w.onerror = (e) => end(ko, new Error(e.message || 'fabrication impossible'));
      w.postMessage({ id: want.id, w: want.w, h: want.h, colors: { accent: want.accent, accent2: want.accent2, bg: want.bg } });
    });
    await invoke('transition_store', bytes, { headers: { 'x-key': want.key } });
    return true;
  } catch (e) {
    console.error('transition', e);
    toast('La transition animée n\'a pas pu être créée : OBS gardera son fondu.', 'bad');
    return false;
  }
}
window.buildTransition = buildTransition;

// ── 4. Lancement : voir easy.js (checklist, clés, « Préparer et lancer mon OBS », écran final) ──
$('#obs-test').addEventListener('click', async (e) => {
  const btn = e.target.closest('button');
  const k = btn && btn.dataset.obs;
  if (!k) return;
  // Zones sûres : bascule (contrôle QA du 9:16), affichée sur les écrans plein cadre d'OBS.
  const safe = k === 'safe' ? btn.getAttribute('aria-pressed') !== 'true' : null;
  const [method, args] = k === 'alert'
    ? ['triggerAlert', [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]]]
    : k === 'safe' ? ['setSafeZones', [safe]]
    : ['setCountdown', [Math.max(1, S.cfg.branding.countdown_minutes || 5) * 60]];
  try {
    await invoke('obs_overlay', { method, args });
    if (k === 'safe') {
      btn.setAttribute('aria-pressed', String(safe));
      btn.textContent = safe ? 'Masquer les zones sûres' : 'Afficher les zones sûres';
    }
    toast(k === 'alert' ? 'Alerte envoyée : regarde OBS.'
      : k === 'safe' ? (safe ? 'Zones sûres affichées sur les écrans plein cadre.' : 'Zones sûres masquées.')
      : 'Compte à rebours relancé (scène « Starting Soon »).', 'good');
  } catch (err) { toast(String(err), 'bad'); }
});
// ── Historique ────────────────────────────────────────────────────────────
function fmtDate(utc) {
  const d = new Date(utc);
  return isNaN(d) ? utc : d.toLocaleString('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
}
async function renderHistory(body) {
  body.innerHTML = '<div class="skeleton"></div><div class="skeleton"></div>';
  let snaps = [];
  try { snaps = await invoke('list_snapshots'); } catch (e) {
    body.innerHTML = '<div class="warn-line">Tes sauvegardes n\'ont pas pu être lues. <button type="button" class="btn small" id="hist-retry">Réessayer</button></div>';
    $('#hist-retry', body).onclick = () => renderHistory(body);
    return;
  }
  body.innerHTML = '<p>Avant chaque modification, LiveSetup sauvegarde tes profils et scènes OBS. Restaurer remet OBS exactement dans cet état.</p>'
    + (snaps.length ? snaps.map((s) => `
      <div class="snap"><b>${esc(s.label)}</b><button class="btn small" data-rb="${esc(s.id)}">Restaurer</button>
      <small>${esc(fmtDate(s.created_utc))} · ${(s.total_bytes / 1024).toFixed(0)} Ko${s.obs_version ? ' · OBS ' + esc(s.obs_version) : ''}</small></div>`).join('')
      : '<div class="empty">Aucune sauvegarde pour l\'instant.</div>');
  body.onclick = async (e) => {
    const id = e.target.dataset.rb;
    if (!id) return;
    if (!(await confirmBox('Restaurer cette sauvegarde ?', 'OBS sera fermé proprement s\'il est ouvert. L\'état actuel est lui-même sauvegardé avant : tu peux revenir en arrière.', 'Restaurer'))) return;
    e.target.disabled = true;
    try {
      await invoke('rollback', { id, closeObs: true });
      toast('C\'est fait : OBS est revenu à cette sauvegarde. L\'état d\'avant est gardé dans la liste.', 'good');
      renderHistory(body);
      refreshStatus();
    } catch (err) { toast(String(err), 'bad'); e.target.disabled = false; }
  };
}
$('#btn-history').addEventListener('click', () => openDrawer('Historique', renderHistory));

// ── Auto-Context ──────────────────────────────────────────────────────────
function renderAutoContext(body) {
  const st = S.status ?? {};
  const avail = S.info?.daemon_available;
  const state = acState(), [dot, title] = AC_STATE[state];
  acBody = body;
  acKey = acKeyOf();
  body.innerHTML = `
    <div class="ac-state"><i class="dot ${dot}"></i>
      <span><b>${title}</b>
      <small>${st.installed_profile ? 'Configuration : ' + esc(st.installed_profile) : 'Configure OBS d\'abord (étape 4)'}</small></span></div>
    <p>LiveSetup passe sur ta scène de jeu quand tu lances une partie, et la quitte quand tu fermes le jeu. Si tu choisis toi-même une autre scène, il la garde. Il ne fait rien tant qu'OBS est fermé.</p>
    ${avail ? '' : '<div class="warn-line">Un fichier de LiveSetup manque : réinstalle LiveSetup pour activer les scènes automatiques.</div>'}
    <div class="row" style="justify-content:flex-start">
      <button class="btn ${state === 'on' ? '' : 'primary'}" id="ac-toggle" ${avail && st.installed_profile ? '' : 'disabled'}>${{ on: 'Mettre en pause', paused: 'Réactiver', off: 'Démarrer' }[state]}</button>
      ${st.daemon_running ? '<button class="btn ghost" id="ac-quit">Arrêter LiveSetup en arrière-plan</button>' : ''}
    </div>
    ${st.daemon_running ? '<p class="mini">En pause, les raccourcis clavier, la santé du live et le statut du micro continuent. Arrêter LiveSetup en arrière-plan les coupe aussi.</p>' : ''}
    <label class="switch"><input type="checkbox" id="ac-boot" ${st.autostart ? 'checked' : ''} ${avail ? '' : 'disabled'}><i></i>
      <span><b>Lancer avec Windows</b><small>Démarre les scènes automatiques avec ta session Windows (désactivable ici).</small></span></label>`;
  $('#ac-toggle', body).onclick = async () => {
    await setAutoScenes(state !== 'on');
    if (acBody) renderAutoContext(body);
  };
  const quit = $('#ac-quit', body);
  if (quit) quit.onclick = async () => {
    try {
      await invoke('daemon', { action: 'stop' });
      toast('LiveSetup ne tourne plus en arrière-plan.', 'good');
    } catch (e) { toast(String(e), 'bad'); }
    await refreshStatus();
    if (acBody) renderAutoContext(body);
  };
  $('#ac-boot', body).onchange = async (e) => {
    try { const on = await invoke('set_autostart', { enabled: e.target.checked }); e.target.checked = on; toast(on ? 'Lancement avec Windows activé.' : 'Lancement avec Windows désactivé.', 'good'); }
    catch (err) { toast(String(err), 'bad'); e.target.checked = !e.target.checked; }
    refreshStatus();
  };
}
$('#pill-ac').addEventListener('click', () => {
  openDrawer('Scènes automatiques', renderAutoContext);
  drawerClose = () => { acBody = null; };
});

// ── Pied de page : Discord ────────────────────────────────────────────────
// L'adresse est écrite en dur côté Rust (easy_open_help) : la page ne transmet qu'un nom, et le lien
// s'ouvre dans le navigateur par défaut, jamais dans la fenêtre de LiveSetup.
$('#btn-discord').addEventListener('click', () => invoke('easy_open_help', { which: 'discord' }).catch((e) => toast(String(e), 'bad')));

// ── Pied de page : mises à jour ───────────────────────────────────────────
// GitHub n'est contacté que sur ce clic. Côté Rust : empreinte vérifiée, puis installation par-dessus.
$('#btn-update').addEventListener('click', async () => {
  const b = $('#btn-update'), txt = $('#upd-txt'), label = txt.textContent;
  if (S.busy) return toast('Attends la fin de la préparation d\'OBS.', 'bad');
  if (b.disabled) return;
  b.disabled = true;
  b.classList.add('busy');
  let unlisten = null;
  try {
    txt.textContent = 'Vérification…';
    const u = await invoke('update_check');
    if (!u.newer) { toast(`Tu es à jour : LiveSetup v${u.current} est la dernière version.`, 'good'); return; }
    const ok = u.portable
      ? await confirmBox(`LiveSetup v${u.latest} est disponible`, `Tu as la v${u.current} en version portable (.zip). La page de téléchargement va s'ouvrir : remplace ton dossier par le nouveau.`, 'Ouvrir la page')
      : await confirmBox(`LiveSetup v${u.latest} est disponible`, `Tu as la v${u.current}. LiveSetup télécharge la nouvelle version, se ferme, l'installe et se rouvre tout seul. Tes réglages sont gardés.`, 'Installer');
    if (!ok || S.busy) return;
    S.busy = true;
    if (!u.portable) {
      txt.textContent = 'Téléchargement…';
      unlisten = await T.event.listen('update-progress', (e) => { txt.textContent = e.payload < 100 ? `Téléchargement ${e.payload} %` : 'Installation…'; });
    }
    await invoke('update_install');
  } catch (err) {
    toast(String(err), 'bad');
  } finally {
    if (unlisten) unlisten();
    S.busy = false;
    b.disabled = false;
    b.classList.remove('busy');
    txt.textContent = label;
  }
});

// ── Démarrage ─────────────────────────────────────────────────────────────
async function boot() {
  // Tout est demandé d'un coup : l'attente est celle de la réponse la plus lente, pas de leur somme.
  const [info, presets, themes, cfg, status] = await Promise.all([invoke('app_info'), invoke('list_presets'), invoke('list_themes'), invoke('get_config'), invoke('status').catch(() => null), Space.load()]);
  Object.assign(S, { info, presets, themes, cfg, status });
  fillBrandForm(); // le formulaire est la source lue à chaque changement d'étape
  $('#ver').textContent = 'v' + info.version;
  Space.paint();
  paintStatus();
  if (S.status && !S.status.obs_installed) { showView('noobs'); Opening.leave(); return; }
  const inst = baseId(S.status?.installed_preset);
  S.preset = presets.some((p) => p.id === inst) ? inst : presets[0]?.id;
  // Ancienne config (sans destination) : 9:16 ⇒ TikTok, sinon Twitch.
  S.dest = ['twitch', 'tiktok', 'both'].includes(cfg.destination) ? cfg.destination : (cfg.format === 'vertical' ? 'tiktok' : 'twitch');
  S.openedFor = S.dest;
  S.pvFmt = S.dest === 'tiktok' ? 'vertical' : 'horizontal';
  renderDeluxe();
  renderPresets();
  renderInstalledBanner();
  if (window.Guide) Guide.sync();
  showView(1);
  if (Easy.enterDest) Easy.enterDest();
  if (info.open === 'multistream' && window.openMultistream) window.openMultistream();
  if (info.open === 'live' && window.Live) Live.open();
  // Ouvert sur un panneau précis (icône près de l'horloge) : on y va directement, sans accueil.
  if (!info.open) Welcome.start().catch((e) => { console.error(e); Opening.drop(); $('#hello').hidden = true; $('.app').inert = false; });
  if (info.notice) toast(info.notice, 'bad');
  Twitch.sync(); // vrai nombre de followers, sans retarder l'ouverture
  // Détection matérielle en arrière-plan : l'étape 3 affiche un squelette d'ici là.
  detectHardware();
}
async function start() {
  try { await boot(); } catch (e) {
    $('#boot-err').textContent = String(e);
    showView('error');
    Opening.leave();
  } finally { document.body.classList.remove('booting'); }
}
$('#recheck').addEventListener('click', start);
$('#boot-retry').addEventListener('click', start);
// Les scripts suivants (space, easy, guide…) doivent être chargés avant : boot() s'en sert.
addEventListener('DOMContentLoaded', start, { once: true });
// Première image réellement présentée : la fenêtre, voilée jusque-là, apparaît sans éclair.
new PerformanceObserver((_, o) => { o.disconnect(); invoke('page_ready').catch(() => {}); }).observe({ type: 'paint', buffered: true });

// ── Galerie des looks : 8 scènes, 16:9 / 9:16, aux tailles exactes d'OBS (preview-gallery.html) ──
(function () {
  const modal = $('#gallery-modal'), frameEl = $('#gallery-modal iframe');
  const close = () => { modal.hidden = true; frameEl.src = 'about:blank'; };
  $('#open-gallery').addEventListener('click', () => {
    const look = (S.cfg && S.cfg.branding && S.cfg.branding.theme) || 'relax-deluxe';
    frameEl.src = `preview-gallery.html?look=${encodeURIComponent(look)}&fmt=${vertical() ? 'v' : 'h'}&pal=0`;
    modal.hidden = false;
  });
  addEventListener('message', (e) => { if (e.source === frameEl.contentWindow && e.data && e.data.gallery === 'close') close(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape' && !modal.hidden) close(); });
})();
