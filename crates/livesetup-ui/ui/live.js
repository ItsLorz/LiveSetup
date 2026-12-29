/* LiveSetup — Streamdeck : le live, le micro, la caméra, le délai et les scènes, une touche chacun.
   - Streamdeck : panneau latéral ; relevé `live_state` chaque seconde tant qu'il est ouvert
     (scènes, micro, live, santé, délai). Les raccourcis (F1 à F5, F9, F10 par défaut) sont écoutés par
     le daemon (zone de notification) : ils marchent même quand cette fenêtre est fermée. La touche
     d'un raccourci est captée côté Rust (`live_capture_key`) : la page ne voit ni F13 à F24, ni les
     touches macro.
   Utilise les utilitaires d'app.js ($, $$, invoke, esc, toast, confirmBox, S, Easy, openDrawer…). */
(function () {
  'use strict';

  const REASON = {
    obs_closed: ['OBS n\'est pas ouvert', 'Ouvre OBS : le Streamdeck s\'allume tout seul.'],
    ws_off: ['OBS n\'est pas encore pilotable', 'Ouvre « Aide », puis clique sur « Préparer mon OBS » : LiveSetup active le pilotage.'],
    auth: ['OBS a refusé la connexion', 'Le mot de passe du pilotage a changé dans OBS : ouvre « Aide », puis clique sur « Préparer mon OBS ».'],
    unreachable: ['OBS ne répond pas encore', 'Attends qu\'il soit complètement ouvert…'],
    error: ['LiveSetup n\'arrive pas à lire l\'état d\'OBS', 'Nouvel essai chaque seconde. Si ça dure, ferme puis rouvre LiveSetup.'],
  };
  // Dessin de la touche d'une scène, selon son rôle (celui des raccourcis).
  const SCENE_ICO = {
    starting: 'M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm1 4.500h-2v6.300l4.600 2.700 1-1.700-3.600-2.100z',
    game: 'M7 6h10a5 5 0 0 1 4.900 6l-1 5.200a2.500 2.500 0 0 1-4.300 1.200L14.300 16H9.700l-2.300 2.400a2.500 2.500 0 0 1-4.300-1.200L2.100 12A5 5 0 0 1 7 6zm0 3v1.500H5.500v2H7V14h2v-1.500h1.500v-2H9V9zm9 0a1.200 1.200 0 1 0 0 2.400A1.200 1.200 0 0 0 16 9zm2 2.600a1.200 1.200 0 1 0 0 2.400 1.200 1.200 0 0 0 0-2.400z',
    just_chatting: 'M4 3h16a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2H9l-5 4v-4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zm3 6.500a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3zm5 0a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3zm5 0a1.500 1.500 0 1 0 0 3 1.500 1.500 0 0 0 0-3z',
    pause_scene: 'M4 8h13v2h1.500a3.500 3.500 0 0 1 0 7H17a5 5 0 0 1-5 4H9a5 5 0 0 1-5-5zm13 4v3h1.500a1.500 1.500 0 0 0 0-3zM8 2h2v4H8zm4 0h2v4h-2z',
    ending: 'M5 3h2v18H5zm4 1h11l-3 4.500 3 4.500H9z',
    other: 'M4 4h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-6v2h3v2H7v-2h3v-2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zm0 2v10h16V6z',
  };
  const ico = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  const mb = (k) => (k / 1000).toFixed(1).replace('.', ',') + ' Mb/s';
  const dur = (ms) => {
    const s = Math.floor(ms / 1000), h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
    return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(s % 60).padStart(2, '0');
  };

  let L = null, timer = null, inflight = false, scenesKey = '', delayKey = '', body = null;
  // Capture en cours : { action, n } ; aide affichée sous la ligne ; doublon à confirmer.
  let capturing = null, capN = 0, capHelp = '', dup = null;
  let delayOpen = false; // panneau du délai déplié par sa touche

  // ── Streamdeck ────────────────────────────────────────────────────────────────
  function skeleton() {
    return `<div class="lv">
      <div class="lv-off" id="lv-off" hidden><i class="dot"></i><div><b></b><small></small></div></div>
      <div class="lv-on" id="lv-on" hidden>
        <div class="lv-health" id="lv-health"><i class="dot"></i><div><b></b><small></small></div><span class="lv-meta" id="lv-meta"></span></div>
        <div class="alert" id="lv-vert" hidden></div>
        <div class="alert" id="lv-coach" hidden></div>
        <div class="deck" role="group" aria-label="Commandes du live">
          <button class="key k-live" id="lv-stream"><i class="lv-rec"></i><span></span></button>
          <button class="key" id="lv-mic">${ico('M12 2a3 3 0 0 1 3 3v6a3 3 0 0 1-6 0V5a3 3 0 0 1 3-3zm7 9a7 7 0 0 1-6 6.900V21h-2v-3.100A7 7 0 0 1 5 11h2a5 5 0 0 0 10 0z')}<span></span><kbd data-hk="mute"></kbd></button>
          <button class="key" id="lv-cam">${ico('M4 6h10a2 2 0 0 1 2 2v2.500l5-3.200v9.400l-5-3.200V16a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2z')}<span></span><kbd data-hk="camera"></kbd></button>
          <button class="key" id="lv-delay-key" aria-controls="lv-delay">${ico('M9 1h6v2H9zm3 4a9 9 0 1 1 0 18 9 9 0 0 1 0-18zm1 4h-2v6h2z')}<span></span></button>
        </div>
      </div>
      <div class="lv-delay" id="lv-delay" hidden>
        <h4>Délai (Anti Stream-Hack)</h4>
        <div class="seg" id="lv-delay-steps" role="radiogroup" aria-label="Délai du stream"></div>
        <p class="lv-delay-txt" id="lv-delay-txt" aria-live="polite"></p>
        <button class="btn soft" id="lv-delay-go" hidden></button>
      </div>
      <div class="lv-on" id="lv-on2" hidden>
        <h4>Scènes <small id="lv-coll"></small></h4>
        <div class="deck" id="lv-scenes" role="group" aria-label="Scènes"></div>
      </div>
      <div class="lv-tt" id="lv-tt" hidden>
        <h4>Followers TikTok</h4>
        <div class="lv-count"><button type="button" class="btn small" data-tt="-1" aria-label="Un de moins">−</button>
          <input type="number" id="lv-tt-n" min="0" max="9999999" step="1" aria-label="Nombre de followers TikTok">
          <button type="button" class="btn small" data-tt="1" aria-label="Un de plus">+</button></div>
        <p class="mini">Affiché tout de suite sur ton live TikTok. Sur Twitch, le nombre suit tout seul.</p>
      </div>
      <div id="lv-hk-note"></div>
      <details class="more"><summary>Raccourcis clavier</summary><div class="lv-hk" id="lv-hk"></div></details>
    </div>`;
  }

  function paintOff(reason) {
    const [t, s] = REASON[reason] || REASON.unreachable;
    $('#lv-off', body).hidden = false;
    $('#lv-on', body).hidden = $('#lv-on2', body).hidden = true;
    $('#lv-off b', body).textContent = t;
    $('#lv-off small', body).textContent = s;
  }

  function paint() {
    if (!body || !L) return;
    paintKbd();
    if (!L.connected) { paintOff(L.reason); paintDelay(); paintHotkeys(false); return; }
    $('#lv-off', body).hidden = true;
    $('#lv-on', body).hidden = $('#lv-on2', body).hidden = false;

    // Santé
    const h = L.health, lvl = !L.streaming ? 'idle' : L.reconnecting ? 'live' : ({ ok: 'ok', warn: 'warn', critical: 'live' }[h.level] || 'idle');
    const hb = $('#lv-health', body);
    hb.className = 'lv-health ' + lvl;
    $('i', hb).className = 'dot ' + lvl;
    $('b', hb).textContent = L.reconnecting ? 'Reconnexion à Twitch…' : h.title;
    $('small', hb).textContent = L.reconnecting ? 'OBS relance la connexion tout seul : ne coupe rien.' : h.advice;
    hb.title = h.detail || '';
    $('#lv-meta', body).innerHTML = L.streaming ? `<b class="onair">EN DIRECT</b> ${dur(L.duration_ms)}${L.kbps ? ' · ' + mb(L.kbps) : ''}` : '';

    // Twitch + TikTok : la sortie verticale peut s'arrêter seule. Un écart se voit, et se répare, ici.
    const vt = $('#lv-vert', body), apart = L.studio ? !!Easy.sent && L.streaming && !L.camera : typeof L.vertical === 'boolean' && L.vertical !== L.streaming;
    vt.hidden = !apart;
    if (apart) {
      vt.className = 'alert warn';
      const h2 = L.studio ? ['TikTok ne reçoit plus ton image', 'La caméra virtuelle d\'OBS est arrêtée.', 'camera', 'Renvoyer l\'image']
        : L.streaming ? ['TikTok ne diffuse pas', 'Si ça recommence, ta clé a expiré : reprends-en une dans TikTok LIVE Producer.', 'on', 'Relancer TikTok']
        : ['Seul TikTok diffuse', 'Twitch est arrêté.', 'off', 'Arrêter TikTok'];
      const html = `${CHECK_ICONS.warn}<div><b>${h2[0]}</b><span>${h2[1]}</span><button type="button" class="btn small" data-vert="${h2[2]}">${h2[3]}</button></div>`;
      if (vt.innerHTML !== html) vt.innerHTML = html;
    }

    paintCoach();

    // Boutons principaux
    const sb = $('#lv-stream', body);
    sb.classList.toggle('stop', L.streaming);
    sb.setAttribute('aria-pressed', L.streaming);
    // TikTok LIVE Studio seul : c'est lui qui passe en live, OBS lui envoie l'image.
    const viaStudio = L.studio && S.dest === 'tiktok' && !L.streaming;
    $('span', sb).textContent = L.streaming ? 'Arrêter le live' : viaStudio ? 'Lancer sur TikTok' : 'Démarrer le live';
    const mic = $('#lv-mic', body);
    mic.disabled = !L.mic;
    mic.classList.toggle('muted', L.mic_muted);
    mic.classList.toggle('on', !!L.mic && !L.mic_muted);
    $('span', mic).textContent = !L.mic ? 'Pas de micro' : L.mic_muted ? 'Micro coupé' : 'Micro activé';
    const cam = $('#lv-cam', body), has = typeof L.webcam === 'boolean';
    cam.disabled = !has;
    cam.classList.toggle('muted', has && !L.webcam);
    cam.classList.toggle('on', has && L.webcam);
    $('span', cam).textContent = !has ? 'Pas de caméra' : L.webcam ? 'Caméra activée' : 'Caméra coupée';

    // Scènes (reconstruites seulement si la liste ou la scène active change)
    const roleOf = (s) => L.hotkeys_view.find((r) => r.scene === s && SCENE_ICO[r.action])?.action || 'other';
    const keyOf = (s) => (L.hotkeys.enabled && L.hotkeys_view.find((r) => r.scene === s && r.key)?.key) || '';
    const key = L.scenes.map((s) => s + '\u0003' + keyOf(s)).join('\u0001') + '\u0002' + L.current;
    if (key !== scenesKey) {
      scenesKey = key;
      $('#lv-scenes', body).innerHTML = L.scenes.map((s) => `<button class="key scene${s === L.current ? ' on' : ''}" data-scene="${esc(s)}" aria-pressed="${s === L.current}" title="${esc(s)}">${ico(SCENE_ICO[roleOf(s)])}<span>${esc(s)}</span>${keyOf(s) ? `<kbd>${esc(keyOf(s))}</kbd>` : ''}</button>`).join('')
        || '<p class="mini">Aucune scène dans cette collection.</p>';
    }
    $('#lv-coll', body).textContent = L.managed ? '' : '· collection OBS personnelle';
    $('#lv-coll', body).title = L.managed ? '' : 'Tu n\'es pas sur la collection créée par LiveSetup : les boutons pilotent quand même les scènes affichées.';
    paintDelay();
    paintHotkeys(true);
  }

  // En direct, le seul point qui compte maintenant : micro coupé, ou écran d'attente encore affiché.
  function paintCoach() {
    const el = $('#lv-coach', body), sc = (a) => L.hotkeys_view.find((r) => r.action === a);
    const game = sc('game'), key = L.hotkeys.enabled && game?.key;
    const tip = !L.streaming ? null
      : L.mic && L.mic_muted ? ['warn', 'Ton micro est coupé', 'Tes viewers ne t\'entendent pas.', 'mic', 'Activer mon micro']
      : game?.scene && L.current === sc('starting')?.scene ? ['info', 'Tes viewers voient ton écran d\'attente', `Quand tu veux, affiche ton jeu${key ? ` (touche ${key})` : ''}.`, 'game', `Afficher « ${game.scene} »`] : null;
    el.hidden = !tip;
    if (!tip) return;
    el.className = 'alert ' + tip[0];
    const html = `${CHECK_ICONS[tip[0]]}<div><b>${esc(tip[1])}</b><span>${esc(tip[2])}</span><button type="button" class="btn small primary" data-coach="${tip[3]}">${esc(tip[4])}</button></div>`;
    if (el.dataset.html !== html) { el.dataset.html = html; el.innerHTML = html; }
  }

  // Délai du stream. OBS ne le lit qu'au lancement du live : le texte distingue toujours ce qui est
  // réglé de ce que voient vraiment les viewers.
  const lag = (s) => (s ? `${s} s de délai` : 'aucun délai');
  function paintDelay() {
    const d = L.delay, box = $('#lv-delay', body);
    const dk = $('#lv-delay-key', body);
    // Connecté : le délai se déplie depuis sa touche, et tout seul s'il attend une décision.
    box.hidden = !d || (L.connected && !delayOpen && !d.pending && !d.restarting);
    dk.hidden = !d;
    if (!d) return;
    dk.classList.toggle('on', L.streaming ? d.active > 0 && !d.pending : d.configured > 0);
    dk.classList.toggle('wait', d.pending || d.restarting);
    dk.setAttribute('aria-expanded', !box.hidden);
    $('span', dk).textContent = d.configured ? `Délai ${d.configured} s` : 'Délai désactivé';
    const steps = d.steps.includes(d.configured) ? d.steps : [...d.steps, d.configured].sort((a, b) => a - b);
    const off = d.restarting || d.locked;
    const key = steps.join() + '|' + d.configured + '|' + off;
    if (key !== delayKey) {
      delayKey = key;
      $('#lv-delay-steps', body).innerHTML = steps.map((s) => `<button type="button" role="radio" aria-checked="${s === d.configured}" class="${s === d.configured ? 'on' : ''}" data-delay="${s}" ${off ? 'disabled' : ''}>${s ? s + ' s' : 'Off'}</button>`).join('');
    }
    const on = L.streaming && d.active > 0 && !d.pending;
    const txt = $('#lv-delay-txt', body), go = $('#lv-delay-go', body);
    box.classList.toggle('pending', d.pending || d.restarting);
    box.classList.toggle('active', on && !d.restarting);
    txt.innerHTML = d.locked
      ? `Réglé sur <b>${d.configured ? d.configured + ' s' : 'Off'}</b>. Modifiable dès qu'OBS répond, ou une fois OBS fermé.`
      : d.restarting
      ? '<b>Redémarrage du flux…</b> OBS envoie d\'abord ce qui attend dans l\'ancien délai.'
      : d.pending
        ? `<b>Appliqué au prochain lancement.</b> En ce moment, tes viewers te voient avec ${lag(d.active)}.`
        : on
          ? `<b>Actif :</b> tes viewers te voient avec ${lag(d.active)}. Ton chat te répond avec ce retard.`
          : L.streaming
            ? 'Désactivé : tes viewers te voient en direct.'
            : d.configured
              ? `<b>Appliqué au prochain lancement :</b> tes viewers te verront avec ${lag(d.configured)}.`
              : 'Désactivé. Retarde ce que voient tes viewers pour qu\'ils ne t\'espionnent pas en jeu.';
    if (S.dest === 'both' && (d.configured || d.active)) txt.innerHTML += ' <small class="lv-leak">⚠ TikTok part sans ce délai : règle le même dans OBS, menu Docks → « Vertical » (⚙), sinon on peut t\'y espionner.</small>';
    go.hidden = !d.pending || d.restarting;
    go.textContent = d.configured ? `Redémarrer le flux avec ${d.configured} s de délai` : 'Redémarrer le flux sans délai';
  }

  // TikTok ne donne pas son nombre de followers : il se corrige ici, même en plein live.
  function bindTiktok() {
    const goal = () => S.cfg.branding.goal, n = $('#lv-tt-n', body);
    $('#lv-tt', body).hidden = S.dest === 'twitch' || !goal().enabled;
    n.value = goal().tiktok_current;
    n.onchange = async () => { await setTiktok(n.value); n.value = goal().tiktok_current; };
    $('#lv-tt', body).onclick = (e) => {
      const b = e.target.closest('[data-tt]');
      if (b) { n.value = Math.max(0, (+n.value || 0) + +b.dataset.tt); n.onchange(); }
    };
  }

  function paintKbd() {
    $$('kbd[data-hk]', body).forEach((k) => {
      const v = L?.hotkeys?.enabled ? L.hotkeys_view.find((r) => r.action === k.dataset.hk)?.key : '';
      k.textContent = v || '';
      k.hidden = !v;
    });
  }

  const HK_BADGE = {
    ok: ['ok', 'Actif', 'Marche même en plein jeu'],
    shared: ['ok', 'Actif', 'Un autre logiciel (Discord, NVIDIA…) utilise aussi cette touche : LiveSetup passe en premier'],
    standby: ['info', 'Prêt', 'S\'active tout seul dès qu\'OBS est ouvert. En attendant, la touche garde son rôle habituel'],
    absent: ['warn', 'Clavier débranché', 'Le clavier de cette touche n\'est pas branché'],
    error: ['fail', 'Bloqué', 'Windows refuse l\'écoute du clavier : nouvel essai toutes les 30 s'],
    busy: ['fail', 'Touche déjà prise', 'Une autre application utilise déjà cette touche'],
  };
  function hkBadge(r) {
    if (!r.key) return '<span class="badge">Sans touche</span>';
    if (!L.hotkeys.enabled) return '<span class="badge info">Désactivé</span>';
    if (!L.daemon_running) return '<span class="badge warn">Inactif</span>';
    const b = HK_BADGE[L.hotkeys_status[r.action]] || ['warn', 'À appliquer', 'LiveSetup tourne en arrière-plan mais n\'a pas encore pris cette touche'];
    return `<span class="badge ${b[0]}" title="${esc(b[2])}">${b[1]}</span>`;
  }
  // Daemon lancé avant ce réglage (ou ancienne version) : une touche choisie n'a pas d'état publié.
  const pending = () => L.hotkeys.enabled && L.daemon_running && L.hotkeys_view.some((r) => r.key && !L.hotkeys_status[r.action]);

  function hkRow(r) {
    const cap = capturing === r.action, d = dup?.action === r.action ? dup : null, busy = capturing || dup;
    // Le nom réel de la scène, quand il diffère (« Scène Jeu » → « Discussion »).
    const real = r.scene && r.scene.toLowerCase() !== r.name.toLowerCase() && !(r.action === 'game' && r.scene === 'Jeu') && !(r.action === 'pause_scene' && r.scene === 'Pause');
    const note = d
      ? `<div class="hk-under warn" role="alert"><span><b>${esc(d.label)}</b> sert déjà à « ${esc(d.other)} ».</span><span class="row"><button class="btn small ghost" data-hk-keep>Annuler</button><button class="btn small primary" data-hk-move>L'utiliser ici</button></span></div>`
      : cap && capHelp ? `<div class="hk-under info">${capHelp}</div>`
        : !cap && r.warning && L.hotkeys.enabled ? `<div class="hk-under warn"><span>${esc(r.warning)}</span></div>` : '';
    return `<div class="hk-row${cap ? ' cap' : ''}">
        <span class="hk-name">${esc(r.name)}${real ? `<small>scène « ${esc(r.scene)} »</small>` : ''}</span>
        ${cap ? `<button class="btn small hk-wait" data-hk-stop aria-live="assertive">Appuie sur une touche… <small>(Échap pour annuler)</small></button>`
          : `<kbd class="hk-key${r.key ? '' : ' none'}">${esc(r.key || '—')}</kbd>${hkBadge(r)}
        <button class="btn small ghost" data-hk-edit="${r.action}" ${busy ? 'disabled' : ''}>${r.key ? 'Changer' : 'Choisir'}</button>
        <button class="hk-x" data-hk-clear="${r.action}" title="Effacer la touche" aria-label="Effacer la touche de « ${esc(r.name)} »" ${busy || !r.key ? 'disabled' : ''}>×</button>`}
        ${note}</div>`;
  }

  let hkKey = '';
  function paintHotkeys() {
    if (!L) return;
    const k = JSON.stringify([L.hotkeys, L.hotkeys_view, L.hotkeys_status, L.daemon_running, capturing, capHelp, dup]);
    if (k === hkKey) return;
    hkKey = k;
    const keep = document.activeElement?.closest?.('#lv-hk') ? document.activeElement.id : '';
    const off = L.hotkeys.enabled && !L.daemon_running
      ? `<div class="hk-note warn"><span>Les raccourcis marchent quand LiveSetup tourne en arrière-plan (icône près de l'horloge).</span><button class="btn small primary" data-hk-daemon>Activer</button></div>`
      : pending()
        ? `<div class="hk-note warn"><span>Les raccourcis ne sont pas encore pris en compte par LiveSetup en arrière-plan.</span><button class="btn small primary" data-hk-apply>Appliquer</button></div>`
        : '';
    const same = JSON.stringify({ ...L.hotkeys, enabled: true }) === JSON.stringify(L.hotkeys_default);
    const group = (title, f) => `<h5>${title}</h5>${L.hotkeys_view.filter(f).map(hkRow).join('')}`;
    const toggle = (r) => r.action === 'camera' || r.action === 'mute';
    $('#lv-hk-note', body).innerHTML = off;
    $('#lv-hk', body).innerHTML = `
      <label class="switch"><input type="checkbox" id="hk-on" ${L.hotkeys.enabled ? 'checked' : ''}><i></i>
        <span><b>Raccourcis globaux</b><small>Marchent même en plein jeu, dès qu'OBS est ouvert. OBS fermé, tes touches gardent leur rôle habituel.</small></span></label>
      ${group('Changer de scène', (r) => !toggle(r))}
      ${group('Actions rapides', toggle)}
      <label class="switch"><input type="checkbox" id="hk-consume" ${L.hotkeys.consume ? 'checked' : ''} ${L.hotkeys.enabled ? '' : 'disabled'}><i></i>
        <span><b>Réserver ces touches à LiveSetup</b><small>${L.hotkeys.consume ? 'Le jeu ne les reçoit pas. Désactive si ton jeu en a aussi besoin.' : 'Le jeu reçoit aussi la touche : elle fait les deux actions.'}</small></span></label>
      <div class="hk-foot"><button class="link" id="hk-reset" ${same || capturing ? 'disabled' : ''}>Réinitialiser par défaut</button></div>`;
    if (keep) document.getElementById(keep)?.focus();
  }

  async function poll() {
    if (inflight || !body || document.visibilityState !== 'visible') return;
    inflight = true;
    try { L = await invoke('live_state'); } catch (e) { L = null; }
    finally { inflight = false; }
    if (L) paint(); else if (body) { paintOff('error'); $('#lv-delay', body).hidden = true; }
  }

  async function act(fn, okMsg) {
    try { const r = await fn(); if (okMsg) toast(typeof okMsg === 'function' ? okMsg(r) : okMsg, 'good'); }
    catch (err) { toast(String(err), 'bad'); }
    scenesKey = '';
    poll();
  }

  async function saveHotkeys(h, msg) {
    try {
      const saved = await invoke('live_set_hotkeys', { hotkeys: h });
      S.cfg.hotkeys = saved; // garde la config de la page à jour (un « Enregistrer » plus tard ne l'écrase pas)
      toast(msg || (saved.enabled ? 'Raccourcis enregistrés.' : 'Raccourcis désactivés.'), 'good');
    } catch (err) { toast(String(err), 'bad'); }
    hkKey = '';
    poll();
  }

  // Changement de touche. La capture vit côté Rust ; un numéro écarte la réponse d'une capture
  // abandonnée entre-temps.
  const nameOf = (a) => L?.hotkeys_view.find((r) => r.action === a)?.name || a;
  const repaint = () => { hkKey = ''; if (body) paintHotkeys(); };
  async function startCapture(a) {
    const n = ++capN;
    capturing = a; dup = null; capHelp = '';
    repaint();
    // Clavier Corsair : si rien n'arrive au bout de 3 s, c'est sans doute une touche G que le clavier
    // n'envoie pas.
    invoke('live_key_help').then((icue) => {
      if (icue === null) return;
      setTimeout(() => {
        if (n !== capN || !capturing) return;
        capHelp = `<span><b>Ta touche G ne réagit pas ?</b> ${icue ? 'iCUE la garde sans doute pour lui.' : 'Certains claviers Corsair ne l\'envoient au PC qu\'après un réglage dans iCUE.'} Assigne-la à F13–F18 dans iCUE et LiveSetup la reconnaîtra instantanément.</span>`;
        repaint();
      }, 3000);
    }).catch(() => {});
    let r;
    try { r = await invoke('live_capture_key', { action: a }); } catch (err) { r = { status: 'error', why: String(err) }; }
    if (n !== capN) return;
    capturing = null; capHelp = '';
    if (r.status === 'key' && r.conflict) dup = { action: a, text: r.text, label: r.label, from: r.conflict[0], other: r.conflict[1] };
    repaint();
    if (r.status === 'key' && !r.conflict && L) return saveHotkeys({ ...L.hotkeys, [a]: r.text }, `${nameOf(a)} : ${r.label}`);
    if (r.status === 'timed_out') toast('Aucune touche reçue : clique sur « Changer » pour réessayer.');
    if (r.status === 'error') toast(r.why, 'bad');
  }
  function stopCapture() {
    if (!capturing) return;
    capN++;
    capturing = null; capHelp = '';
    invoke('live_capture_cancel').catch(() => {});
    repaint();
  }

  function wire() {
    // Affectation, pas addEventListener : le corps du panneau est réutilisé à chaque ouverture, et
    // des écouteurs empilés exécuteraient l'action deux fois (micro coupé puis rétabli).
    body.onclick = async (e) => {
      const t = e.target;
      if (capturing) { stopCapture(); return; } // un clic pendant l'attente annule, sans rien déclencher
      const scene = t.closest('[data-scene]');
      if (scene) {
        const name = scene.dataset.scene;
        if (L) { L.current = name; paint(); } // la touche s'allume au clic ; un refus d'OBS la rétablit
        return act(() => invoke('live_scene', { name }));
      }
      const co = t.closest('[data-coach]')?.dataset.coach;
      if (co === 'game') return act(() => invoke('live_scene', { name: L.hotkeys_view.find((r) => r.action === 'game').scene }), 'Ton jeu est à l\'écran. Bon live !');
      if (co === 'mic' || t.closest('#lv-mic')) return act(() => invoke('live_toggle_mute'), (m) => (m ? 'Micro coupé' : 'Micro activé'));
      if (t.closest('#lv-delay-key')) { delayOpen = !delayOpen; return paintDelay(); }
      if (t.closest('#lv-cam')) return act(() => invoke('live_camera'), (on) => (on ? 'Caméra activée' : 'Caméra coupée, cadre compris'));
      const dl = t.closest('[data-delay]');
      if (dl) {
        const sec = +dl.dataset.delay;
        if (!L?.delay || sec === L.delay.configured) return;
        return act(async () => { S.cfg.stream_delay_sec = await invoke('live_set_delay', { sec }); },
          L.streaming ? 'Enregistré : appliqué au prochain lancement du flux.' : sec ? `Délai de ${sec} s au prochain lancement.` : 'Délai désactivé.');
      }
      if (t.closest('#lv-delay-go')) {
        const d = L.delay, old = d.active;
        if (!(await confirmBox('Redémarrer le flux ?', `Ton live se coupe ${old ? `environ ${old + 5} s` : 'quelques secondes'} puis repart avec ${lag(d.configured)}. Tes viewers peuvent devoir actualiser la page.`, 'Redémarrer le flux'))) return;
        return act(() => invoke('live_restart_stream'), `Flux relancé avec ${lag(d.configured)}.`);
      }
      if (t.closest('#lv-stream')) {
        if (L?.streaming) {
          const wait = L.delay?.active || 0; // OBS envoie d'abord ce qui attend dans le délai
          const more = L.studio ? ' TikTok continue : termine-le dans TikTok LIVE Studio.' : '';
          if (!(await confirmBox('Arrêter le live ?', `Ton live s'arrête sur ${S.dest === 'tiktok' ? 'TikTok' : L.vertical ? 'Twitch et TikTok' : 'Twitch'} pour tous tes viewers.${more}`, 'Arrêter le live'))) return;
          return act(() => invoke('live_stream', { start: false }), wait ? `Arrêt en cours : tes viewers voient encore les ${wait} dernières secondes.` : 'Live arrêté. Bien joué !');
        }
        // TikTok sans clé : le même parcours guidé que « Lancer mon live ».
        if (L?.studio) { closeDrawer(); return GoLive.open(); }
        return act(() => invoke('live_stream', { start: true }), (all) => (all ? 'C\'est parti : le live démarre.' : 'Twitch démarre, mais pas TikTok : regarde le message au-dessus des boutons.'));
      }
      const vb = t.closest('[data-vert]');
      if (vb) {
        vb.disabled = true;
        if (vb.dataset.vert === 'camera') return act(() => Easy.sendToStudio(), 'Image renvoyée à TikTok LIVE Studio.');
        const on = vb.dataset.vert === 'on';
        return act(async () => { if (!(await invoke('live_vertical', { start: on }))) throw on ? 'TikTok n\'a pas démarré : change ta clé TikTok dans « Mes comptes », puis réessaie.' : 'TikTok ne s\'est pas arrêté : arrête-le dans OBS, menu Docks → « Vertical ».'; }, on ? 'TikTok diffuse.' : 'TikTok est arrêté.');
      }
      const ed = t.closest('[data-hk-edit]');
      if (ed) return startCapture(ed.dataset.hkEdit);
      const x = t.closest('[data-hk-clear]');
      if (x && L) return saveHotkeys({ ...L.hotkeys, [x.dataset.hkClear]: '' }, `${nameOf(x.dataset.hkClear)} : plus de touche.`);
      if (t.closest('[data-hk-keep]')) { dup = null; return repaint(); }
      if (t.closest('[data-hk-move]') && dup && L) {
        const d = dup;
        dup = null;
        return saveHotkeys({ ...L.hotkeys, [d.from]: '', [d.action]: d.text }, `${nameOf(d.action)} : ${d.label}. « ${d.other} » n'a plus de touche.`);
      }
      if (t.closest('#hk-reset') && L) {
        if (!(await confirmBox('Réinitialiser les raccourcis ?', 'Scènes : F1 à F5. Caméra : F9. Micro : F10. Tes touches actuelles sont remplacées.', 'Réinitialiser'))) return;
        return saveHotkeys({ ...L.hotkeys_default, enabled: L.hotkeys.enabled }, 'Raccourcis par défaut rétablis.');
      }
      if (t.closest('[data-hk-apply]') && L) return saveHotkeys({ ...L.hotkeys });
      if (t.closest('[data-hk-daemon]')) {
        try { await invoke('daemon', { action: 'start' }); toast('LiveSetup tourne en arrière-plan : raccourcis actifs.', 'good'); } catch (err) { toast(String(err), 'bad'); }
        hkKey = '';
        setTimeout(poll, 700);
      }
    };
    body.onchange = (e) => {
      if (e.target.id === 'hk-on' && L) saveHotkeys({ ...L.hotkeys, enabled: e.target.checked });
      if (e.target.id === 'hk-consume' && L) saveHotkeys({ ...L.hotkeys, consume: e.target.checked }, e.target.checked ? 'Touches réservées à LiveSetup.' : 'Le jeu reçoit aussi ces touches.');
    };
  }

  function openLive() {
    openDrawer('Streamdeck', (b) => {
      body = b;
      L = null; delayOpen = false; scenesKey = ''; delayKey = ''; hkKey = ''; capturing = null; capHelp = ''; dup = null;
      b.innerHTML = skeleton();
      paintOff('unreachable');
      $('#lv-off b', b).textContent = 'Connexion à OBS…';
      $('#lv-off small', b).textContent = '';
      wire();
      bindTiktok();
      window.addEventListener('blur', stopCapture);
      poll();
      timer = setInterval(poll, 1000);
    }, { wide: true });
    drawerClose = () => {
      clearInterval(timer);
      timer = null;
      window.removeEventListener('blur', stopCapture);
      stopCapture();
      body = null;
    };
  }

  document.addEventListener('click', (e) => {
    if (e.target.closest('#pill-live')) openLive();
  });

  window.Live = { open: openLive };
})();
