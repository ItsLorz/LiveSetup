// LiveSetup — galerie d'aperçu des overlays (voir preview-gallery.html).
'use strict';
const OV = 'http://overlay.localhost';
const LOOKS = [['relax-deluxe', 'Relax Deluxe'], ['holo-topo', 'HOLO VIP'], ['black-white', 'Black and White'], ['team-ngp', 'Team NGP'], ['girly', 'Girly']];
const SCENES = [['starting', 'Starting Soon'], ['game', 'Jeu'], ['talk', 'Just Chatting'], ['brb', 'Pause'], ['ending', 'Fin'], ['webcam', 'Webcam'], ['chat', 'Chat'], ['alerts', 'Alertes']];
// Mêmes rectangles que l'injection (crates/livesetup-core/src/layout.rs) : [x, y, w, h] en fraction du canvas.
const LAYOUT = {
  h: { cam: [0.80, 0.735, 0.185, 0.235], bar: [0, 0, 1, 0.045], chat: [0.012, 0.38, 0.22, 0.52], alerts: [0.30, 0.07, 0.40, 0.26] },
  hud: { cam: [0.815, 0.34, 0.17, 0.216], bar: [0.815, 0.566, 0.17, 0.07], chat: [0.012, 0.42, 0.2, 0.40], alerts: [0.33, 0.12, 0.34, 0.17] },
  v: { cam: [0, 0.09, 1, 0.30], game: [0, 0.40, 1, 0.3164], bar: [0, 0.7245, 1, 0.032], chat: [0.03, 0.765, 0.62, 0.165], alerts: [0.06, 0.4, 0.88, 0.145] },
};
const BIG_CAM = { h: [0.2135, 0.136, 0.573, 0.729], v: [0.04, 0.3, 0.92, 0.36] };
// Scène Just Chatting (layout.rs, TALK_*) : écran et caméra visibles ensemble.
const TALK = {
  h: { screen: [40 / 1920, 40 / 1080, 1088 / 1920, 612 / 1080], cam: [1160 / 1920, 40 / 1080, 720 / 1920, 405 / 1080], chat: [1160 / 1920, 480 / 1080, 0.22, 0.52] },
  v: { screen: [40 / 1080, 787 / 1920, 1000 / 1080, 562 / 1920], cam: [40 / 1080, 185 / 1920, 1000 / 1080, 562 / 1920], chat: [0.03, 0.765, 0.62, 0.165] },
};
// Black and White, Team NGP et Girly : écran à gauche, caméra et chat encadré à droite (layout.rs, INK_TALK_*).
const INK_TALK = { screen: [56 / 1920, 60 / 1080, 1248 / 1920, 702 / 1080], cam: [1368 / 1920, 60 / 1080, 512 / 1920, 288 / 1080], chat: [1432 / 1920, 534 / 1080, 0.2, 0.40] };
// Relax Deluxe : écran, caméra et chat dans le grand cadre ; barre d'objectif (layout.rs, RELAX_*, GOAL_*).
const RELAX_TALK = { screen: [524 / 1920, 52 / 1080, 1200 / 1920, 675 / 1080], cam: [524 / 1920, 750 / 1080, 496 / 1920, 279 / 1080], chat: [62 / 1920, 200 / 1080, 0.22, 0.52] };
const GOAL = { h: [0.985 - 400 / 1920, 0.735 - 90 / 1080, 400 / 1920, 80 / 1080], hud: [0.985 - 400 / 1920, 0.636 + 10 / 1080, 400 / 1920, 80 / 1080], talk: [1444 / 1920, 949 / 1080, 400 / 1920, 80 / 1080], holo: [728 / 1920, 674 / 1080, 400 / 1920, 80 / 1080], vholo: [0.05, 0.3, 480 / 1080, 96 / 1920], ink: [904 / 1920, 948 / 1080, 400 / 1920, 80 / 1080], v: [0.05, 0.3315, 480 / 1080, 96 / 1920] };
const HUD = [['killfeed', [0.76, 0.04, 0.225, 0.13]]]; // le reste de l'interface est déjà sur l'image
const ALERTS = {
  follow: { kind: 'follow', kicker: 'Nouveau follow', name: 'Lunaa', detail: 'suit la chaîne', test: true },
  sub: { kind: 'sub', kicker: 'Nouveau sub', name: 'Kaelyn', detail: 'Sub Tier 1', test: true },
  gift: { kind: 'gift', kicker: 'Subs offerts', name: 'NoxFR', detail: '5 subs offerts à la commu !', test: true },
  tip: { kind: 'tip', kicker: 'Nouveau don', name: 'Marco', detail: '5 € pour les croquettes !', test: true },
  raid: { kind: 'raid', kicker: 'Raid en approche', name: 'StreamerAmi', detail: '128 raiders débarquent !', test: true },
  bits: { kind: 'bits', kicker: 'Bits', name: 'pixel_tom', detail: '500 bits envoyés', msg: 'Allez on lâche rien !', test: true },
};
const q = new URLSearchParams(location.search);
const S = {
  look: LOOKS.some((l) => l[0] === q.get('look')) ? q.get('look') : 'relax-deluxe',
  fmt: q.get('fmt') === 'v' ? 'v' : 'h',
  scene: SCENES.some((s) => s[0] === q.get('scene')) ? q.get('scene') : 'starting',
  phase: 'live', ver: 0,
};
const $ = (s) => document.querySelector(s);
if (q.get('pal') === '0') $('#pal').checked = false;
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

function seg(id, items, key) {
  const box = $(id);
  box.innerHTML = items.map(([v, n]) => `<button data-v="${v}">${esc(n)}</button>`).join('');
  box.addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    S[key] = b.dataset.v;
    render();
  });
}
seg('#look', LOOKS, 'look');
seg('#scene', SCENES, 'scene');
$('#fmt').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) { S.fmt = b.dataset.v; render(); } });
$('#safe').addEventListener('change', () => call('setSafeZones', [$('#safe').checked]));
$('#pal').addEventListener('change', render);
$('#alert').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (b) call('triggerAlert', [ALERTS[b.dataset.v]], 'alerts');
});
$('#cd-go').addEventListener('click', () => call('setCountdown', [+$('#cd').value || 0], 'starting_soon'));
$('#phase').addEventListener('click', (e) => {
  const b = e.target.closest('button');
  if (!b) return;
  S.phase = b.dataset.v;
  sync();
  call('setState', [S.phase]);
});
if (window.parent !== window) {
  $('#close').hidden = false;
  $('#close').addEventListener('click', () => window.parent.postMessage({ gallery: 'close' }, '*'));
}

// Appel du contrat LiveSetupOverlay dans les pages affichées (toutes, ou un seul élément).
function call(method, args, only) {
  document.querySelectorAll('#canvas iframe').forEach((f) => {
    if (only && f.dataset.el !== only) return;
    f.contentWindow.postMessage({ livesetup: { method, args } }, '*');
  });
}

function sync() {
  for (const [id, v] of [['#look', S.look], ['#fmt', S.fmt], ['#scene', S.scene], ['#phase', S.phase]]) {
    document.querySelectorAll(`${id} button`).forEach((b) => b.classList.toggle('on', b.dataset.v === v));
  }
}

function render() {
  sync();
  const v = ++S.ver, vert = S.fmt === 'v';
  const [cw, ch] = vert ? [1080, 1920] : [1920, 1080];
  const base = `${OV}/${S.look}/${$('#pal').checked ? 'palette/' : ''}`;
  const px = (r) => ({ x: Math.round(r[0] * cw), y: Math.round(r[1] * ch), w: Math.round(r[2] * cw), h: Math.round(r[3] * ch) });
  const box = (r) => { const p = px(r); return `left:${p.x}px;top:${p.y}px;width:${p.w}px;height:${p.h}px`; };
  const frame = (el, r, demo) => {
    const p = px(r);
    const extra = (demo ? '&demo' : '') + ($('#safe').checked ? '&safe' : '') + (vert ? '&fmt=v' : '');
    return `<iframe data-el="${el}" src="${base}${el}.html?v=${v}${extra}" style="${box(r)}" width="${p.w}" height="${p.h}" scrolling="no"></iframe>`;
  };
  // Caméra factice : dans la fenêtre du cadre, découpée comme dans OBS (cam-shape.js).
  const cam = (r) => { const p = px(r), c = camWindow(S.look, p.w, p.h); return `<div class="cam" style="left:${p.x + c.x}px;top:${p.y + c.y}px;width:${c.w}px;height:${c.h}px;clip-path:${c.clip}"></div>`; };
  const full = [0, 0, 1, 1];
  const ink = S.look === 'black-white' || S.look === 'team-ngp' || S.look === 'girly', hud = !vert && ink, relax = S.look === 'relax-deluxe', goalV = S.look === 'holo-topo' ? GOAL.vholo : GOAL.v;
  const L = { ...LAYOUT[vert ? 'v' : hud ? 'hud' : 'h'] };
  if (hud && S.look === 'girly') L.alerts = [0.27, 0.10, 0.425, 0.28]; // layout.rs, ALERTS_GIRLY
  let html = '', note = '';
  switch (S.scene) {
    case 'starting': html = frame('starting_soon', full); note = 'Source plein cadre · compte à rebours piloté par setCountdown'; break;
    case 'brb': html = frame('brb', full); note = 'Source plein cadre · chrono de pause'; break;
    case 'ending': html = frame('ending', full); note = 'Source plein cadre'; break;
    case 'game':
      html = vert
        ? frame('backdrop', full) + `<div class="game" style="${box(L.game)}"></div>`
        : `<div class="game hud" style="${box(full)}">${hud ? HUD.map(([n, r]) => `<i style="${box(r)}">${n}</i>`).join('') : ''}</div>`;
      html += cam(L.cam) + frame('webcam_frame', L.cam) + frame('info_bar', L.bar)
        + frame('goal', vert ? goalV : hud ? GOAL.hud : GOAL.h) + frame('chat', L.chat, true) + frame('alerts', L.alerts, true);
      note = hud ? 'Jeu · placement « hors interface FPS » (minimap, killfeed, score, munitions dégagés)' : 'Jeu · image et webcam fictives';
      break;
    case 'talk': {
      const t = vert ? TALK.v : relax ? RELAX_TALK : ink ? INK_TALK : TALK.h, chat = t.chat;
      html = frame('just_chatting', full) + `<div class="game" style="${box(t.screen)}"></div>` + cam(t.cam) + frame('webcam_frame', t.cam)
        + (vert ? frame('info_bar', L.bar) : '') + frame('goal', vert ? goalV : ink ? GOAL.ink : relax ? GOAL.talk : GOAL.holo) + frame('chat', chat, true) + (vert ? frame('alerts', L.alerts, true) : '');
      note = 'Just Chatting · caméra et écran visibles ensemble';
      break;
    }
    case 'webcam': {
      const r = BIG_CAM[S.fmt];
      html = (vert ? frame('backdrop', full) : `<div class="game" style="${box(full)};filter:blur(18px) brightness(.55)"></div>`)
        + cam(r) + frame('webcam_frame', r) + frame('info_bar', L.bar) + frame('chat', L.chat, true);
      note = 'Webcam en grand (discussion)';
      break;
    }
    case 'chat':
      html = `<div class="game" style="${box(full)}"></div>` + frame('chat', vert ? [0.05, 0.4, 0.9, 0.45] : [0.3, 0.1, 0.4, 0.8], true);
      note = 'Chat en démo (messages fictifs)';
      break;
    case 'alerts':
      html = `<div class="game" style="${box(full)}"></div>` + frame('alerts', L.alerts);
      note = 'Alertes · boutons « Alerte » ci-dessus';
      setTimeout(() => call('triggerAlert', [ALERTS.sub], 'alerts'), 900);
      break;
  }
  const c = $('#canvas');
  c.style.width = cw + 'px';
  c.style.height = ch + 'px';
  c.innerHTML = html;
  $('#note').textContent = `${cw}×${ch} · ${note}`;
  fit();
  // État courant transmis aux pages fraîchement chargées.
  if (S.phase !== 'live') c.querySelectorAll('iframe').forEach((f) => f.addEventListener('load', () => f.contentWindow.postMessage({ livesetup: { method: 'setState', args: [S.phase] } }, '*')));
}

function fit() {
  const c = $('#canvas'), m = $('#main');
  const cw = parseFloat(c.style.width), ch = parseFloat(c.style.height);
  const s = Math.min((m.clientWidth - 40) / cw, (m.clientHeight - 56) / ch);
  c.style.transform = `scale(${s})`;
  $('#wrap').style.width = cw * s + 'px';
  $('#wrap').style.height = ch * s + 'px';
}
addEventListener('resize', fit);
render();
