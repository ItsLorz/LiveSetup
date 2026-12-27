/* LiveSetup — parcours « Débutant Zéro-Stress » : destination (étape 1), test micro/webcam
   (étape 3), checklist + clés + « Préparer et lancer mon OBS » (étape 4), écran final,
   réparation guidée (module vertical) et retour arrière en 1 clic.
   Utilise les utilitaires d'app.js ($, $$, invoke, esc, toast, confirmBox, S, Easy, goStep…).
   Les clés ne reviennent jamais vers la page : champs en écriture seule. */
(function () {
  'use strict';

  const DEST_LABEL = { twitch: 'Twitch', tiktok: 'TikTok', both: 'Twitch + TikTok' };
  const LIGHT = { green: ['ok', 'Ça passe'], orange: ['warn', 'Un peu juste'], red: ['live', 'Trop juste'] };
  const STATUS = { ready: ['ok', 'Prêt'], todo: ['warn', 'À faire'], auto: ['info', 'Automatique'] };
  const ICO = {
    ok: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm4.3 6.3L10.5 14l-2.8-2.8-1.4 1.4 4.2 4.2 7.2-7.1z"/></svg>',
    warn: '<svg viewBox="0 0 24 24"><path d="M12 2l11 19H1zm1 13h-2v2h2zm0-6h-2v5h2z"/></svg>',
    info: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm1 8h-2v7h2zm0-4h-2v2h2z"/></svg>',
    fail: '<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm3.5 5.1L12 10.6 8.5 7.1 7.1 8.5l3.5 3.5-3.5 3.5 1.4 1.4 3.5-3.5 3.5 3.5 1.4-1.4-3.5-3.5 3.5-3.5z"/></svg>',
  };
  const ACTION_LABEL = {
    connect_twitch: 'Connecter Twitch', connect_tiktok: 'Connecter TikTok', test_upload: 'Tester ma connexion',
    install_vertical: 'Installer (guidé)', install_studio: 'Télécharger', switch_twitch_only: 'Passer en Twitch seul', switch_tiktok_only: 'Passer en TikTok seul',
    update_obs: 'Mettre OBS à jour', install_obs: 'Installer OBS', open_obs_once: 'Comment faire ?', pick_devices: 'Choisir mon matériel',
    recheck: 'Vérifier à nouveau', edit_look: 'Corriger mon look', rename_in_obs: 'Comment faire ?', free_disk: 'Comment faire ?', close_obs: 'Comment faire ?', retry: 'Réessayer',
  };
  const mbps = (k) => (k / 1000).toFixed(1).replace('.', ',') + ' Mb/s';

  // ── Étape 1 : destination + pastille de faisabilité ─────────────────────────
  function renderDests() {
    $$('#dests .dest').forEach((b) => {
      const on = b.dataset.dest === S.dest;
      b.classList.toggle('sel', on);
      b.setAttribute('aria-checked', on);
    });
  }

  let refreshSeq = 0;
  async function refresh() {
    const seq = ++refreshSeq;
    const presetId = S.preset || '';
    try {
      const both = await invoke('easy_state', { destination: 'both', presetId });
      const cur = S.dest === 'both' ? both : await invoke('easy_state', { destination: S.dest, presetId });
      if (seq !== refreshSeq) return;
      S.easyBoth = both;
      S.easy = cur;
    } catch (e) {
      if (seq !== refreshSeq) return;
      S.easy = S.easyBoth = null;
      feasFailed();
      return;
    }
    renderFeas();
  }

  function feasFailed() {
    $('#feas-dot').innerHTML = '<i class="dot"></i><em>À vérifier</em>';
    const note = $('#feas-note');
    note.hidden = false;
    note.className = 'feas-note orange';
    note.innerHTML = `${ICO.warn}<div><b>LiveSetup n'a pas pu vérifier ton PC.</b><span class="row start"><button class="btn small" data-x="retry">Réessayer</button></span></div>`;
  }

  // ── TikTok : par clé, ou par l'application officielle ──
  const byStudio = () => S.dest !== 'twitch' && !!S.cfg.tiktok_studio;
  Easy.byStudio = byStudio;
  let studio = null; // { installed, version, running, camera_installed }
  async function readStudio() {
    try { studio = await invoke('studio_state'); } catch (e) { studio = null; }
    return studio;
  }
  const STUDIO_WHY = 'En dessous de 1 000 abonnés, TikTok ne donne pas de clé de stream : il faut passer par l\'application officielle TikTok LIVE Studio. LiveSetup prépare tout pour toi.';
  const studioLine = () => (!studio ? '' : studio.installed
    ? `<span class="tt-state ok">${ICO.ok}TikTok LIVE Studio est installé sur ce PC.</span>`
    : `<span class="tt-state">${ICO.warn}TikTok LIVE Studio n'est pas encore installé.<button type="button" class="btn small soft" data-tt="get">Télécharger</button><button type="button" class="btn small ghost" data-tt="check">C'est installé, vérifier</button></span>`);
  function renderWay() {
    $('#tt-way').hidden = S.dest === 'twitch';
    const on = S.cfg.tiktok_studio ? 'studio' : 'key';
    $$('#tt-way [data-way]').forEach((b) => { b.classList.toggle('on', b.dataset.way === on); b.setAttribute('aria-checked', b.dataset.way === on); });
    $('#tt-note').innerHTML = on === 'studio' ? `<p>${STUDIO_WHY}</p>${studioLine()}` : '<p>TikTok donne une nouvelle clé à chaque live : tu la colleras à l\'étape 4.</p>';
  }
  async function setWay(way) {
    S.cfg.tiktok_studio = way === 'studio';
    renderWay();
    await saveCfg();
    if (way === 'studio') { await readStudio(); renderWay(); }
    if (window.Guide) Guide.sync();
  }
  const getStudio = () => invoke('easy_open_help', { which: 'tiktok-studio' }).catch((err) => toast(String(err), 'bad'));
  async function checkStudio() {
    await readStudio();
    toast(studio && studio.installed ? 'TikTok LIVE Studio est bien installé.' : 'Pas encore trouvé : termine son installation, puis vérifie à nouveau.', studio && studio.installed ? 'good' : 'bad');
  }
  $('#tt-way').addEventListener('click', async (e) => {
    const w = e.target.closest('[data-way]'), t = (e.target.closest('[data-tt]') || {}).dataset?.tt;
    if (w && (w.dataset.way === 'studio') !== !!S.cfg.tiktok_studio) return setWay(w.dataset.way);
    if (t === 'get') return getStudio();
    if (t === 'check') { await checkStudio(); renderWay(); }
  });

  function renderFeas() {
    renderWay();
    const dot = $('#feas-dot');
    const r = S.easyBoth?.resolution;
    if (r) {
      // Sans mesure, le verdict n'est qu'une prudence : on propose le test plutôt que d'inquiéter.
      const [cls, txt] = r.light === 'orange' && !S.easyBoth.upload_kbps ? ['', 'À tester'] : LIGHT[r.light];
      dot.innerHTML = `<i class="dot ${cls}"></i><em>${txt}</em>`;
      dot.title = r.reasons.length ? r.reasons.join('\n') : 'Ton PC et ta connexion suivent pour les deux';
    }
    const note = $('#feas-note');
    if (S.dest !== 'both' || !r) { note.hidden = true; return; }
    note.hidden = false;
    note.className = 'feas-note ' + r.light;
    const test = S.easyBoth.upload_kbps ? '' : '<button class="btn small soft" data-net="run">Tester ma connexion</button>';
    const switches = '<button class="btn small" data-x="twitch">Twitch seul</button><button class="btn small" data-x="tiktok">TikTok seul</button>';
    const plugin = S.easyBoth.vertical_installed ? '' : '<p class="mini">Un module gratuit s\'installera à l\'étape 4, en 1 clic.</p>';
    const why = `<details class="more"><summary>Pourquoi ?</summary><ul>${r.reasons.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>
      ${test ? '<button class="link" data-net="manual">Je connais déjà mon débit d\'envoi</button>' : ''}</details>`;
    if (r.light === 'green') {
      note.innerHTML = `${ICO.ok}<div><b>Ton PC suit pour les deux, avec le même look.</b>${plugin}</div>`;
    } else if (r.light === 'orange') {
      note.innerHTML = `${ICO.warn}<div><b>${test ? 'Teste ta connexion pour savoir si elle suit pour les deux.' : 'Ça passe, avec peu de marge.'}</b>
        <span class="row start">${test}${switches}</span>${why}${plugin}</div>`;
    } else {
      note.innerHTML = `${ICO.fail}<div><b>Trop juste pour les deux à la fois : commence par une seule.</b>
        <span class="row start">${switches}${test}</span>${why}</div>`;
    }
  }

  async function setDest(d) {
    S.dest = d;
    S.cfg.destination = d;
    S.cfg.format = d === 'tiktok' ? 'vertical' : 'horizontal';
    S.pvFmt = d === 'tiktok' ? 'vertical' : 'horizontal';
    renderDests();
    renderFeas();
    renderDeluxe(); // objectif Twitch, TikTok, ou les deux
    await saveCfg();
    if (byStudio() && !studio) { await readStudio(); renderWay(); }
    await refresh();
  }

  $('#dests').addEventListener('click', (e) => {
    const b = e.target.closest('.dest');
    if (b && b.dataset.dest !== S.dest) setDest(b.dataset.dest);
  });
  $('#feas-note').addEventListener('click', async (e) => {
    const x = (e.target.closest('[data-x]') || {}).dataset?.x;
    if (x === 'twitch' || x === 'tiktok') { await setDest(x); toast(`Mode sûr : ${DEST_LABEL[x]} seul. Tu pourras ajouter l'autre plus tard.`, 'good'); }
    if (x === 'retry') refresh();
  });

  Easy.setDest = setDest;
  Easy.refresh = refresh;
  Easy.enterDest = () => { renderDests(); renderFeas(); refresh(); if (byStudio() && !studio) readStudio().then(renderWay); };

  // ── Étape 3 : test du micro et de la webcam ────────────────────────────────
  // VERIFY(WebView2) : getUserMedia dans WebView2 affiche une demande d'autorisation (micro +
  // caméra) gérée par WebView2 lui-même ; refus → message clair, jamais d'écran figé.
  let media = null, starting = false;
  function stopMedia() {
    if (!media) return;
    cancelAnimationFrame(media.raf);
    clearTimeout(media.timer);
    media.stream.getTracks().forEach((t) => t.stop());
    media.ctx && media.ctx.close().catch(() => {});
    media = null;
    $('#cam-pv').srcObject = null;
    $('#cam-empty').textContent = 'Aperçu de ta webcam';
    $('#tester').classList.remove('on');
    $('#vu-bar').style.transform = '';
    $('#test-media').textContent = 'Tester mon micro & ma webcam';
  }
  Easy.stopMedia = stopMedia;

  const selText = (sel) => { const o = sel.selectedOptions[0]; return o && o.value ? o.textContent.replace(/ \((virtuelle|débranchée?)\)$/, '').trim() : ''; };
  const sameDevice = (label, name) => {
    if (!label || !name) return false;
    const a = label.toLowerCase(), b = name.toLowerCase();
    return a.includes(b) || b.includes(a.replace(/\s*\([0-9a-f]{4}:[0-9a-f]{4}\)$/, ''));
  };

  // Traitements de WebView2 coupés (écho, bruit, gain automatique) : on mesure le micro tel qu'OBS le
  // reçoit. Avec eux, un micro trop faible paraît parfait ici puis reste muet dans OBS.
  const micOf = (id) => ({ echoCancellation: false, noiseSuppression: false, autoGainControl: false, ...(id ? { deviceId: { exact: id } } : {}) });
  // Repères en dB (crête) : le filtre « gate » le plus strict des styles s'ouvre à −32 dB.
  const MIC = { good: -32, low: -50, hot: -3 };

  // Image toute noire : cache fermé, ou caméra bloquée par Windows. Lue en local, jamais gardée.
  const probe = document.createElement('canvas');
  probe.width = 32; probe.height = 18;
  function isDark(v) {
    const g = probe.getContext('2d', { willReadFrequently: true });
    g.drawImage(v, 0, 0, 32, 18);
    const px = g.getImageData(0, 0, 32, 18).data;
    let max = 0;
    for (let i = 0; i < px.length; i += 4) max = Math.max(max, px[i], px[i + 1], px[i + 2]);
    return max < 24;
  }

  async function testMedia() {
    if (media) { stopMedia(); return; }
    if (starting) return; // double clic : un second flux laisserait la caméra allumée
    starting = true;
    try { await startMedia(); } finally { starting = false; }
  }
  async function startMedia() {
    const msg = $('#media-msg');
    const micName = selText($('#map-mic')), camName = selText($('#map-webcam'));
    const wantCam = !$('#map-webcam').disabled;
    let stream, camNote = '';
    try {
      try {
        stream = await navigator.mediaDevices.getUserMedia({ audio: micOf(), video: wantCam });
      } catch (err) {
        if (!wantCam || err.name === 'NotAllowedError') throw err;
        camNote = err.name === 'NotReadableError' ? ' Webcam occupée par une autre application (OBS ?) : ferme-la pour la tester.' : ' Webcam indisponible.';
        stream = await navigator.mediaDevices.getUserMedia({ audio: micOf() });
      }
      // Autorisation obtenue : les noms sont lisibles, on bascule sur les périphériques choisis.
      const devs = await navigator.mediaDevices.enumerateDevices();
      const mic = micName && devs.find((d) => d.kind === 'audioinput' && sameDevice(d.label, micName));
      const cam = camName && devs.find((d) => d.kind === 'videoinput' && sameDevice(d.label, camName));
      const curMic = stream.getAudioTracks()[0]?.getSettings().deviceId;
      const curCam = stream.getVideoTracks()[0]?.getSettings().deviceId;
      if ((mic && mic.deviceId !== curMic) || (cam && cam.deviceId !== curCam)) {
        const next = await navigator.mediaDevices.getUserMedia({
          audio: micOf(mic && mic.deviceId),
          video: stream.getVideoTracks().length ? (cam ? { deviceId: { exact: cam.deviceId } } : true) : false,
        }).catch(() => null);
        if (next) { stream.getTracks().forEach((t) => t.stop()); stream = next; }
      }
    } catch (err) {
      msg.className = 'mini bad';
      msg.textContent = err.name === 'NotAllowedError'
        ? 'Accès refusé : autorise le micro et la caméra pour faire le test (rien n\'est enregistré).'
        : err.name === 'NotFoundError' ? 'Aucun micro trouvé : branche-le puis réessaie.'
        : err.name === 'NotReadableError' ? 'Ton micro est déjà utilisé en exclusivité par une autre application : ferme-la et réessaie.'
        : 'Test impossible pour le moment : réessaie dans quelques secondes.';
      return;
    }
    // Étape quittée pendant l'ouverture : on éteint tout de suite la caméra et le micro.
    if (S.step !== 3) { stream.getTracks().forEach((t) => t.stop()); return; }
    const ctx = new AudioContext();
    const an = ctx.createAnalyser();
    an.fftSize = 2048;
    ctx.createMediaStreamSource(stream).connect(an);
    const buf = new Float32Array(an.fftSize);
    media = { stream, ctx, raf: 0, timer: 0 };
    const video = stream.getVideoTracks().length > 0;
    const pv = $('#cam-pv');
    pv.srcObject = video ? stream : null;
    $('#cam-empty').textContent = video ? 'Démarrage de ta webcam…' : 'Aperçu de ta webcam';
    $('#tester').classList.toggle('on', true);
    $('#tester').classList.toggle('nocam', !video);
    // Lecture demandée une fois la vidéo affichée : sans elle, la caméra s'allume mais l'image reste figée.
    if (video) pv.play().catch(() => {});
    $('#test-media').textContent = 'Arrêter le test';
    const since = { good: -1e9, low: -1e9, hot: -1e9 }, started = performance.now();
    let heard = 0, camSeen = false, camMsg = '', nextLook = started + 1500;
    const tick = () => {
      an.getFloatTimeDomainData(buf);
      let peak = 0;
      for (const v of buf) peak = Math.max(peak, Math.abs(v));
      const db = 20 * Math.log10(peak + 1e-9);
      const bar = $('#vu-bar');
      bar.style.transform = `scaleX(${Math.max(0, Math.min(1, (db + 60) / 60)).toFixed(3)})`;
      bar.className = db > MIC.hot ? 'hot' : db >= MIC.good ? 'good' : '';
      const now = performance.now(), recent = (k, ms) => now - since[k] < ms;
      for (const k of ['good', 'low', 'hot']) if (db >= MIC[k]) since[k] = now;
      const [cls, text] = recent('hot', 800) ? ['bad', 'Trop fort : éloigne un peu le micro ou baisse son gain.']
        : recent('good', 4000) ? ['good', 'Parfait : on t\'entend bien.']
        : recent('low', 4000) ? ['warn', 'On t\'entend à peine : rapproche-toi du micro ou monte son volume dans Windows. OBS risque de couper ta voix.']
        : now - started < 4000 ? ['', 'Parle normalement : la barre doit monter dans le vert.']
        : ['warn', 'On ne t\'entend pas : parle, ou choisis un autre micro dans la liste.'];
      msg.className = 'mini ' + cls;
      msg.textContent = text + camNote + camMsg;
      // Guide : coché après une vraie voix (une demi-seconde cumulée), pas sur un simple clic.
      if (db >= MIC.good && ++heard === 30 && window.Guide) Guide.mark('c-mic');
      // Webcam : validée seulement si une vraie image défile (pas dès que la caméra s'allume).
      if (video && now > nextLook) {
        nextLook = now + 1000;
        const live = !pv.paused && pv.currentTime > 0 && pv.videoWidth > 0;
        const dark = live && isDark(pv);
        if (!live && pv.paused) pv.play().catch(() => {});
        camMsg = dark ? ' Ta webcam envoie une image noire : ouvre son cache, ou autorise la caméra dans Windows.'
          : !live && now - started > 6000 ? ' Ta webcam est allumée mais n\'envoie pas d\'image : débranche-la, rebranche-la, puis relance le test.' : '';
        if (live && !dark && !camSeen) { camSeen = true; if (window.Guide) Guide.mark('c-cam'); }
      }
      media.raf = requestAnimationFrame(tick);
    };
    tick();
    media.timer = setTimeout(stopMedia, 45000);
  }
  Easy.testMedia = testMedia;
  Easy.mediaOn = () => !!media;
  $('#test-media').addEventListener('click', testMedia);
  ['#map-mic', '#map-webcam'].forEach((s) => $(s).addEventListener('change', () => { if (media) { stopMedia(); testMedia(); } }));

  // ── Étape 4 : checklist, clés, alertes ─────────────────────────────────────
  async function enterLaunch() {
    $('#advanced').open = false; // Mode Avancé toujours replié en arrivant sur l'étape
    if (window.Extras) Extras.renderAlertsCard();
    Net.render();
    $('#checklist').innerHTML = '<div class="skeleton"></div>';
    $('#alerts').innerHTML = '';
    $('#keys').innerHTML = '<div class="skeleton tall"></div>';
    $('#go').disabled = true;
    if (byStudio()) await readStudio();
    try {
      const [st, plan] = await Promise.all([invoke('easy_state', { destination: S.dest, presetId: S.preset }), invoke('plan', { presetId: S.preset })]);
      S.easy = st;
      S.plan = plan;
    } catch (e) {
      $('#checklist').innerHTML = '';
      return showError(e, $('#alerts'));
    }
    renderLaunch();
  }
  Easy.enterLaunch = enterLaunch;
  // Après un test de connexion : nouveau pré-vol (débit adapté) sans tout réafficher.
  Easy.replan = async () => {
    try { S.plan = await invoke('plan', { presetId: S.preset }); } catch (e) { /* garde le plan précédent */ }
    if (S.step === 4) await refreshLaunch();
  };
  // Le serveur a pu changer le débit conseillé (saisie manuelle, test Twitch) : la page suit.
  async function syncBitrate() {
    try { const c = await invoke('get_config'); S.cfg.bitrate_kbps = c.bitrate_kbps ?? null; S.cfg.auto_quality = c.auto_quality; } catch (e) { /* sans effet */ }
    Net.render();
  }

  async function refreshLaunch() {
    if (byStudio()) await readStudio();
    try { S.easy = await invoke('easy_state', { destination: S.dest, presetId: S.preset }); } catch (e) { /* garde l'état précédent */ }
    renderLaunch();
  }

  const seen = {}; // dernier état affiché de chaque ligne : une coche ne s'anime que lorsqu'elle vient d'être gagnée
  function renderLaunch() {
    const st = S.easy, r = st.resolution;
    // Le test de connexion a sa propre carte, et ce qui se fait tout seul n'a rien à demander.
    $('#checklist').innerHTML = r.checklist.filter((t) => t.id !== 'upload' && t.status !== 'auto').map((t) => {
      const [cls, label] = STATUS[t.status];
      const was = seen[t.id];
      seen[t.id] = t.status;
      return `<div class="todo ${t.status}${t.status === 'ready' && was && was !== 'ready' ? ' fresh' : ''}"><span class="todo-ico ${cls}" role="img" aria-label="${label}">${ICO[cls]}</span><span class="todo-txt">${esc(t.label)}</span>
        ${t.action && t.status === 'todo' ? `<button class="btn small" data-act="${t.action}">${ACTION_LABEL[t.action]}</button>` : ''}</div>`;
    }).join('');
    renderKeys();
    renderAlerts();
    renderRecap();
    $('#easy-rollback').hidden = !st.can_rollback;
    const fails = (S.plan?.humans ?? []).some((h) => h.level === 'fail');
    const needPlugin = r.state === 'simulcast_guided' && !st.vertical_installed;
    const tooTight = r.state === 'fallback_safe';
    const noStudio = byStudio() && !(studio && studio.installed);
    $('#go').disabled = fails || needPlugin || noStudio || tooTight;
    $('#go').title = needPlugin ? 'Installe d\'abord le module vertical (1 clic guidé)' : noStudio ? 'Installe d\'abord TikTok LIVE Studio' : tooTight ? 'Choisis une seule plateforme pour l\'instant' : '';
  }

  function renderAlerts() {
    const r = S.easy.resolution;
    const out = [];
    if (r.state === 'fallback_safe' || (r.state === 'simulcast_guided' && r.light === 'orange')) {
      const red = r.state === 'fallback_safe';
      out.push(`<div class="alert ${red ? 'fail' : 'warn'}">${ICO[red ? 'fail' : 'warn']}<div><b>${red ? 'Ton PC ou ta connexion est trop juste pour les deux à la fois' : (S.easy.upload_kbps ? 'Twitch + TikTok : ça passe, avec peu de marge' : 'Teste ta connexion pour savoir si elle suit pour les deux')}</b>
        ${r.reasons.length ? `<details><summary>Pourquoi ?</summary><ul>${r.reasons.map((x) => `<li>${esc(x)}</li>`).join('')}</ul></details>` : ''}
        <span class="row start"><button class="btn small" data-act="switch_twitch_only">Twitch seul</button><button class="btn small" data-act="switch_tiktok_only">TikTok seul</button></span></div></div>`);
    }
    const seen = new Set();
    for (const h of S.plan?.humans ?? []) {
      // Le chat et les alertes ont leur propre carte (« Tes Alertes & Chatbox ») : pas de doublon ici.
      if (h.id === 'chat' || h.id === 'widgets') continue;
      const show = h.level === 'fail' || h.level === 'warn' || ['obs.running', 'collection.canvas', 'audio.vod'].includes(h.id);
      if (!show || seen.has(h.title)) continue;
      seen.add(h.title);
      const lvl = h.level === 'info' ? 'info' : h.level;
      out.push(`<div class="alert ${lvl}">${ICO[lvl] ?? ICO.info}<div><b>${esc(h.title)}</b>
        ${h.action ? `<button class="btn small" data-act="${h.action}">${esc(h.action_label || ACTION_LABEL[h.action] || 'Réparer')}</button>` : ''}
        ${h.level === 'warn' || h.level === 'fail' ? `<details><summary>${h.level === 'fail' ? 'Que s\'est-il passé ?' : 'En savoir plus'}</summary><p>${esc(h.detail)}</p></details>` : ''}</div></div>`);
    }
    $('#alerts').innerHTML = out.join('');
  }

  // Erreur d'une commande → phrase courte + bouton de réparation + détail repliable.
  async function showError(err, into) {
    let msg = 'Quelque chose s\'est mal passé.', act = 'retry';
    try { [msg, act] = await invoke('easy_explain', { error: String(err) }); } catch (e) { /* message générique */ }
    const html = `<div class="alert fail">${ICO.fail}<div><b>${esc(msg)}</b>
      ${act ? `<button class="btn small" data-act="${act}">${ACTION_LABEL[act] || 'Réessayer'}</button>` : ''}
      <details><summary>Que s'est-il passé ?</summary><p>${esc(err)}</p></details></div></div>`;
    if (into) into.insertAdjacentHTML('afterbegin', html); else toast(msg, 'bad');
  }

  // ── Clés de stream ──
  function keyCard(p) {
    const st = S.easy;
    const saved = p === 'twitch' ? st.resolution.checklist.some((t) => t.id === 'twitch' && t.status === 'ready') : st.resolution.checklist.some((t) => t.id === 'tiktok' && t.status === 'ready');
    const name = DEST_LABEL[p];
    const badge = saved ? '<span class="badge ok">Clé enregistrée</span>' : '<span class="badge warn">Clé à ajouter</span>';
    const help = p === 'twitch'
      ? `<div class="help" hidden><p>Sur <b>twitch.tv</b> : Tableau de bord des créateurs → <b>Paramètres → Stream</b> → « Clé de stream principale » → <b>Copier</b>.</p>
         <p class="mini">Ne la donne à personne.</p><button class="btn small ghost" data-k="open-twitch">Ouvrir mon tableau de bord Twitch</button></div>`
      : `<div class="help"><ol><li>Ouvre la page TikTok et connecte-toi.</li><li>Clique sur <b>« Go LIVE »</b>, puis mets un titre et une catégorie.</li><li>Copie l'<b>URL du serveur</b>, puis la <b>clé de stream</b>, et colle-les ici (Ctrl + V).</li></ol>
         <button type="button" class="btn small soft" data-k="open-tiktok">Ouvrir la page de ma clé TikTok</button>
         <p class="mini">TikTok change l'URL et la clé à chaque live. Page vide ou refusée ? Ton compte n'y a pas encore accès.</p>
         <button type="button" class="btn small ghost" data-k="studio-on">Je n'ai pas de clé (moins de 1 000 abonnés)</button></div>`;
    if (saved) {
      return `<div class="key-card" data-p="${p}"><div class="kc-head"><b>${name}</b>${badge}</div>
                <span class="row start"><button class="btn small" data-k="test">Tester</button>${p === 'tiktok' ? '<button class="btn small soft" data-k="renew">Nouvelle clé pour ce live</button>' : '<button class="btn small ghost" data-k="change">Changer</button>'}<button class="btn small ghost danger" data-k="forget">Oublier</button></span>
        <p class="kmsg mini"></p></div>`;
    }
    return `<div class="key-card" data-p="${p}"><div class="kc-head"><b>${name}</b>${badge}</div>
      ${p === 'tiktok' ? help : ''}
      ${p === 'tiktok' ? `<label class="field"><span>URL du serveur</span><input type="text" data-f="server" placeholder="rtmp://…" spellcheck="false" autocomplete="off"></label>` : ''}
      <label class="field"><span>Clé de stream ${p === 'twitch' ? '<button type="button" class="link" data-k="help">Où trouver ma clé ?</button>' : ''}</span>
        <span class="key-row"><input type="password" data-f="key" placeholder="${p === 'twitch' ? 'live_…' : 'Clé de stream'}" spellcheck="false" autocomplete="off">
        <button type="button" class="icon-btn" data-k="eye" title="Afficher / masquer pendant la saisie" aria-label="Afficher la clé"><svg viewBox="0 0 24 24"><path d="M12 5c5 0 9 4.5 10 7-1 2.5-5 7-10 7S3 14.5 2 12c1-2.5 5-7 10-7zm0 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm0 2a2 2 0 1 1 0 4 2 2 0 0 1 0-4z"/></svg></button>
        <button type="button" class="btn soft" data-k="save">Enregistrer</button></span></label>
      ${p === 'twitch' ? help : ''}
      <p class="kmsg mini"></p></div>`;
  }

  // TikTok sans clé : l'application officielle, à la place du champ de clé.
  function studioCard() {
    const ok = !!(studio && studio.installed);
    return `<div class="key-card" data-p="tiktok"><div class="kc-head"><b>TikTok LIVE Studio</b><span class="badge ${ok ? 'ok">Installé' : 'warn">À installer'}</span></div>
      <p class="mini">${ok ? 'Aucune clé à coller. Après « Préparer et lancer », LiveSetup y envoie ton image et l\'ouvre.' : 'C\'est l\'application officielle de TikTok. Installe-la, puis reviens ici.'}</p>
      <span class="row start">${ok ? '' : '<button class="btn small soft" data-k="studio-get">Télécharger</button><button class="btn small ghost" data-k="studio-check">C\'est installé, vérifier</button>'}
        <button type="button" class="link" data-k="studio-key">J'ai une clé de stream</button></span></div>`;
  }

  function renderKeys() {
    const eff = S.easy.resolution.effective;
    const list = eff === 'both' ? ['twitch', 'tiktok'] : [eff];
    const cards = list.map((p) => (p === 'tiktok' && byStudio() ? studioCard() : keyCard(p)));
    $('#keys').innerHTML = `<h3>Tes plateformes</h3>${cards.join('')}
      ${eff === 'tiktok' && byStudio() ? '' : '<p class="mini">Chiffrées sur ce PC, envoyées seulement à OBS.</p>'}`;
  }

  // OBS déjà ouvert sur la configuration de cette destination : la nouvelle clé y part tout de suite
  // (TikTok en donne une par live), sans refermer OBS. Renvoie la phrase à afficher.
  async function pushKey(p) {
    await refreshStatus();
    const st = S.status, inst = st?.installed_preset;
    if (!st?.obs_running || !inst || /-vertical$/.test(inst) !== (S.dest === 'tiktok')) return ['Elle partira dans OBS au prochain « Préparer et lancer mon OBS ».', 'good'];
    try {
      const r = (await invoke('easy_apply_keys', { destination: S.dest, auto: true }))[p];
      if (r === 'ok') return ['OBS l\'utilise déjà : rien à relancer.', 'good'];
      return [r === 'manual' ? 'Colle-la aussi dans OBS : menu Docks → « Vertical » → ⚙.' : r || 'Elle partira dans OBS au prochain lancement.', ''];
    } catch (err) { return ['OBS ne l\'a pas encore reçue. ' + err, 'bad']; }
  }

  $('#keys').addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.matches('input')) { e.preventDefault(); $('[data-k="save"]', e.target.closest('.key-card')).click(); } });
  $('#keys').addEventListener('click', async (e) => {
    const btn = e.target.closest('[data-k]');
    if (!btn) return;
    const card = btn.closest('.key-card'), p = card.dataset.p, k = btn.dataset.k, out = $('.kmsg', card);
    const run = async (fn) => { btn.disabled = true; try { await fn(); } catch (err) { out.className = 'kmsg mini bad'; out.textContent = String(err); } finally { btn.disabled = false; } };
    switch (k) {
      case 'help': { const h = $('.help', card); h.hidden = !h.hidden; return; }
      case 'studio-get': return getStudio();
      case 'studio-check': return run(async () => { await checkStudio(); await refreshLaunch(); });
      case 'studio-on': case 'studio-key': return run(async () => { await setWay(k === 'studio-on' ? 'studio' : 'key'); await refreshLaunch(); });
      case 'open-tiktok': return invoke('easy_open_help', { which: 'tiktok-key' }).catch((err) => toast(String(err), 'bad'));
      case 'open-twitch': return invoke('easy_open_help', { which: 'twitch-key' }).catch((err) => toast(String(err), 'bad'));
      case 'eye': { const i = $('[data-f="key"]', card); i.type = i.type === 'password' ? 'text' : 'password'; return; }
      case 'save':
        return run(async () => {
          const key = $('[data-f="key"]', card).value;
          const server = $('[data-f="server"]', card)?.value ?? null;
          await invoke('easy_set_key', { platform: p, key, server });
          if (p === 'twitch') Net.auto();
          const [note, kind] = await pushKey(p);
          toast(`Clé ${DEST_LABEL[p]} enregistrée et chiffrée. ${note}`, kind);
          await refreshLaunch();
        });
      case 'test':
        return run(async () => {
          out.className = 'kmsg mini';
          out.textContent = p === 'twitch' && S.easy.upload_test ? 'Test en cours (≈ 10 s, rien n\'est diffusé)…' : 'Test en cours…';
          const r = await invoke('easy_test_key', { platform: p });
          out.className = 'kmsg mini ' + (r.ok ? 'good' : 'bad');
          out.textContent = r.message;
          // Débit mesuré avec la clé : il est déjà enregistré. Sinon, le test de connexion prend le relais.
          if (r.upload_kbps) { await syncBitrate(); refreshLaunch(); } else if (r.ok && p === 'twitch') Net.auto();
        });
      case 'renew': // TikTok : la page s'ouvre et les champs sont prêts à recevoir l'URL et la clé
        invoke('easy_open_help', { which: 'tiktok-key' }).catch((err) => toast(String(err), 'bad'));
        return rewriteCard(p);
      case 'change':
        return rewriteCard(p);
      case 'forget':
        if (!(await confirmBox(`Oublier la clé ${DEST_LABEL[p]} ?`, 'Elle est supprimée de ce PC. Celle déjà enregistrée dans OBS n\'est pas modifiée.', 'Oublier'))) return;
        return run(async () => { await invoke('easy_forget_key', { platform: p }); await refreshLaunch(); });
    }
  });
  // « Changer » : affiche le formulaire de saisie à la place de la carte « Clé enregistrée ».
  function rewriteCard(p) {
    const card = $(`.key-card[data-p="${p}"]`);
    if (!card) return;
    const saved = S.easy.resolution.checklist.find((t) => t.id === p);
    const prev = saved.status;
    saved.status = 'todo';
    card.outerHTML = keyCard(p);
    saved.status = prev;
    $(`.key-card[data-p="${p}"] [data-f]`).focus();
  }

  // ── Boutons d'action (checklist, alertes) ──
  async function doAction(act) {
    switch (act) {
      case 'connect_twitch': case 'connect_tiktok': {
        const p = act === 'connect_twitch' ? 'twitch' : 'tiktok';
        if (!$(`.key-card[data-p="${p}"] [data-f]`)) rewriteCard(p); // clé déjà enregistrée : la remplacer
        const f = $(`.key-card[data-p="${p}"] [data-f]`);
        if (f) { f.scrollIntoView({ block: 'center', behavior: 'smooth' }); f.focus(); }
        return;
      }
      case 'install_vertical': return openRepair();
      case 'install_studio': return getStudio();
      case 'test_upload': {
        // Test automatique (≈ 5 s) d'abord ; la saisie manuelle reste en secours.
        if (await Net.run()) return refreshLaunch();
        if (S.easy.upload_test && S.easy.resolution.checklist.some((t) => t.id === 'twitch' && t.status === 'ready')) {
          const b = $('.key-card[data-p="twitch"] [data-k="test"]');
          if (b) return b.click();
        }
        const v = await askUpload();
        if (v) { try { await invoke('easy_set_upload', { mbps: v }); await syncBitrate(); refreshLaunch(); } catch (err) { toast(String(err), 'bad'); } }
        return;
      }
      case 'switch_twitch_only': case 'switch_tiktok_only':
        await setDest(act === 'switch_twitch_only' ? 'twitch' : 'tiktok');
        toast(`Mode sûr : ${DEST_LABEL[S.dest]} seul.`, 'good');
        return enterLaunch();
      case 'update_obs': case 'install_obs': return invoke('easy_open_help', { which: 'obs' }).catch((err) => toast(String(err), 'bad'));
      case 'pick_devices': return goStep(3);
      case 'edit_look': return goStep(2);
      case 'open_obs_once': return toast('Ouvre OBS une fois (il crée ses réglages), ferme-le, puis clique sur « Réessayer ».');
      case 'rename_in_obs': return toast('Dans OBS : menu Profil (ou Collection de scènes) → Renommer, puis reviens ici et réessaie.');
      case 'free_disk': return toast('Libère un peu de place (Corbeille, Téléchargements), puis réessaie.');
      case 'close_obs': return toast('Arrête le live ou l\'enregistrement dans OBS, ferme-le, puis réessaie.');
      case 'retry': return enterLaunch();
      case 'recheck': return recheck();
    }
  }
  Easy.doAction = doAction;
  document.addEventListener('click', (e) => {
    const b = e.target.closest('[data-act]');
    if (!b || !b.closest('#checklist, #alerts, #feas-note, #done-next')) return;
    doAction(b.dataset.act);
  });

  Easy.askUploadManual = async () => {
    const v = await askUpload();
    if (!v) return;
    try { await invoke('easy_set_upload', { mbps: v }); await syncBitrate(); toast('Qualité réglée sur ta connexion.', 'good'); if (S.step === 4) Easy.replan(); else refresh(); } catch (err) { toast(String(err), 'bad'); }
  };
  function askUpload() {
    return new Promise((resolve) => {
      $('#modal-title').textContent = 'Ton débit d\'envoi';
      $('#modal-text').innerHTML = 'Fais un test sur speedtest.net, puis note ici le chiffre « Envoi » (Upload) :'
        + '<span class="up-row"><input type="number" id="ask-up" min="0.5" max="10000" step="0.1" placeholder="ex. 20"> Mb/s <button class="link" id="ask-speed">Ouvrir speedtest</button></span>';
      $('#modal-yes').textContent = 'Enregistrer';
      $('#modal').hidden = false;
      $('#ask-speed').onclick = () => invoke('easy_open_help', { which: 'speedtest' });
      const done = (v) => { $('#modal').hidden = true; $('#modal-yes').onclick = $('#modal-no').onclick = null; resolve(v); };
      $('#modal-yes').onclick = () => done(parseFloat(String($('#ask-up').value).replace(',', '.')) || null);
      $('#modal-no').onclick = () => done(null);
    });
  }

  // ── Mode Avancé (replié) : récapitulatif technique ──
  function renderRecap() {
    const p = S.plan;
    if (!p) return;
    $('#opt-quality').checked = !!S.cfg.auto_quality;
    const th = S.themes.find((t) => t.id === p.theme);
    $('#recap').innerHTML = `
      <div class="specs">
        <div class="spec"><small>Image</small><b>${p.output[0]}×${p.output[1]} · ${p.fps} i/s</b></div>
        <div class="spec"><small>Encodeur</small><b>${esc(ENCODERS[p.encoder] ?? p.encoder)}</b></div>
        <div class="spec"><small>Débit</small><b>${mbps(p.video_kbps)}</b></div>
      </div>
      <h4>Scènes créées dans OBS</h4><div class="chips">${p.scenes.map((s) => `<span class="chip"><i></i>${esc(s)}</span>`).join('')}</div>
      <h4>Overlays (${esc(th?.name ?? p.theme)})</h4><div class="chips">${p.overlay_names.filter((s) => s.endsWith('.html')).map((s) => `<span class="chip">${esc(OVERLAY_LABELS[s.replace('.html', '')] ?? s)}</span>`).join('')}</div>
      <p class="hint">Profil OBS « ${esc(p.profile_name)} » · tes autres profils et scènes ne sont pas modifiés.${S.easy?.upload_kbps ? ' · Débit d\'envoi connu : ' + mbps(S.easy.upload_kbps) : ''}</p>`;
    $('#checks').innerHTML = p.preflight.checks.map((c) => `<div class="ck ${c.level}">${CHECK_ICONS[c.level] ?? CHECK_ICONS.info}<span>${esc(c.message)}${c.hint ? `<small>${esc(c.hint)}</small>` : ''}</span></div>`).join('');
  }
  $('#opt-quality').addEventListener('change', async (e) => { S.cfg.auto_quality = e.target.checked; if (await saveCfg()) Easy.replan(); });
  $('#adv-ms').addEventListener('click', () => window.openMultistream && window.openMultistream());
  $('#adv-history').addEventListener('click', () => $('#btn-history').click());
  $('#adv-overlays').addEventListener('click', () => invoke('open_folder', { which: 'overlays' }).catch((e) => toast(String(e), 'bad')));
  $('#done-ms').addEventListener('click', () => window.openMultistream && window.openMultistream());

  // ── Réparation guidée : module vertical (Aitum Vertical) ────────────────────
  const REPAIR_STEPS = [['download', 'Téléchargement depuis la page officielle'], ['verified', 'Vérification : fichier authentique'], ['closing', 'Fermeture propre d\'OBS'], ['installer', 'Installation (Windows te demande l\'autorisation : clique sur Oui, puis Suivant)'], ['done', 'Vérification du module']];
  function repairMark(phase, pct) {
    const i = REPAIR_STEPS.findIndex(([k]) => k === phase);
    $$('#repair-steps li').forEach((li, j) => { li.classList.toggle('ok', j < i || phase === 'done'); li.classList.toggle('cur', j === i && phase !== 'done'); });
    $('#repair-bar i').style.width = (phase === 'download' ? pct : 100) + '%';
  }
  async function openRepair() {
    const st = S.easy || S.easyBoth;
    if (st && !st.vertical_installable) {
      if (await confirmBox('Mets OBS à jour d\'abord', 'Le format vertical synchronisé demande OBS 31 ou plus récent. Installe la dernière version d\'OBS (gratuite), puis reviens ici.', 'Télécharger OBS')) invoke('easy_open_help', { which: 'obs' });
      return;
    }
    const m = $('#repair');
    $('#repair-title').textContent = 'Installer le module vertical';
    $('#repair-text').textContent = 'Pour envoyer une image verticale à TikTok en même temps que Twitch, OBS a besoin d\'un module gratuit (Aitum Vertical, de l\'éditeur Aitum). Tu n\'auras rien à y régler. LiveSetup le télécharge depuis la page officielle, vérifie qu\'il est authentique, ferme OBS proprement, puis lance l\'installation.';
    $('#repair-steps').innerHTML = REPAIR_STEPS.map(([k, l]) => `<li data-k="${k}"><span class="st"></span><span>${l}</span></li>`).join('');
    $('#repair-bar').hidden = true;
    $('#repair-bar i').style.width = '0';
    $('#repair-yes').textContent = 'Installer';
    $('#repair-yes').disabled = $('#repair-no').disabled = false;
    m.hidden = false;
    const close = () => { m.hidden = true; $('#repair-yes').onclick = $('#repair-no').onclick = null; };
    $('#repair-no').onclick = close;
    $('#repair-yes').onclick = async () => {
      $('#repair-yes').disabled = $('#repair-no').disabled = true;
      $('#repair-bar').hidden = false;
      const un = await T.event.listen('easy-progress', (e) => repairMark(e.payload.phase, e.payload.pct));
      try {
        const ok = await invoke('easy_install_vertical');
        repairMark('done', 100);
        if (ok) {
          $('#repair-text').textContent = 'Module vertical installé ✓ Tu peux lancer ta configuration Twitch + TikTok.';
          toast('Module vertical installé.', 'good');
        } else {
          $('#repair-text').textContent = 'L\'installation est terminée mais le module n\'est pas détecté. Relance l\'installation (si tu as cliqué sur Annuler dans l\'installeur) ou passe en Twitch seul.';
        }
        $('#repair-yes').textContent = ok ? 'Continuer' : 'Réessayer';
        $('#repair-yes').disabled = $('#repair-no').disabled = false;
        $('#repair-yes').onclick = ok ? () => { close(); S.step === 4 ? enterLaunch() : refresh(); } : () => openRepair();
      } catch (err) {
        $('#repair-text').textContent = String(err);
        $('#repair-yes').textContent = 'Réessayer';
        $('#repair-yes').disabled = $('#repair-no').disabled = false;
        $('#repair-yes').onclick = () => openRepair();
      } finally { un(); }
    };
  }
  Easy.openRepair = openRepair;

  // ── Préparer et lancer ─────────────────────────────────────────────────────
  const RUN_STEPS = [
    ['transition', 'Création de ta transition animée (une dizaine de secondes)'],
    ['closing', 'Fermeture propre d\'OBS'],
    ['snapshot', 'Sauvegarde de ta configuration actuelle'],
    ['writing', 'Création de tes scènes et de ton look'],
    ['websocket', 'Connexion à OBS'],
    ['launching', 'Ouverture d\'OBS sur ta nouvelle configuration'],
    ['verify', 'Vérification dans OBS'],
    ['vertical', 'Tes scènes verticales pour TikTok'],
    ['keys', 'Connexion à tes plateformes'],
    ['studio', 'Envoi de ton image à TikTok LIVE Studio'],
  ];
  function markStep(key) {
    const items = $$('#run-steps li');
    const idx = items.findIndex((li) => li.dataset.k === key);
    items.forEach((li, i) => {
      if (li.classList.contains('skip')) return;
      // « done » (fin d'écriture) : tout jusqu'à l'ouverture d'OBS ; « end » : tout.
      li.classList.toggle('ok', key === 'end' || (key === 'done' ? i < items.findIndex((x) => x.dataset.k === 'verify') : i < idx));
      li.classList.toggle('cur', key !== 'end' && i === idx);
    });
  }

  $('#go').addEventListener('click', async () => {
    if (S.busy) return;
    S.busy = true;
    const dest = S.dest;
    S.cfg.destination = dest;
    S.cfg.format = dest === 'tiktok' ? 'vertical' : 'horizontal';
    linkChannel();
    if (!(await saveCfg())) { S.busy = false; return; }
    showView('run');
    $('#run-steps').innerHTML = RUN_STEPS.map(([k, label]) => {
      const skip = k === 'transition' || (k === 'closing' && !S.status?.obs_running) || (k === 'vertical' && dest !== 'both') || (k === 'studio' && !byStudio());
      return `<li data-k="${k}" class="${skip ? 'skip' : ''}"><span class="st"></span><span>${label}</span></li>`;
    }).join('');
    const unlisten = await T.event.listen('inject-progress', (e) => markStep(e.payload));
    try {
      const making = () => { $('#run-steps [data-k="transition"]').classList.remove('skip'); markStep('transition'); };
      if (await buildTransition(S.cfg.format === 'vertical', making) && dest === 'both') await buildTransition(true, making);
      // Pilotage d'OBS toujours activé : nécessaire pour vérifier et brancher les clés.
      const rep = await invoke('inject_preset', { presetId: S.preset, closeObs: true, autoContext: true });
      await finish(dest, rep);

    } catch (e) {
      showView(4);
      await enterLaunch();
      showError(e, $('#alerts'));
    } finally {
      unlisten();
      S.busy = false;
      $$('#stepper button').forEach((b) => { b.disabled = false; });
      refreshStatus();
    }
  });

  // OBS relancé : vérifie, puis branche les clés. Rien n'est envoyé tant qu'OBS n'est pas sur la
  // configuration LiveSetup : ce serait écrit dans les réglages personnels de l'utilisateur.
  let last = null;
  async function finish(dest, rep) {
    last = { dest, rep };
    markStep('verify');
    const ver = await invoke('verify_obs', { profile: rep.profile_name, collection: rep.collection_name, timeoutS: 45 }).catch((e) => ({ ok: false, connected: false, message: String(e), scenes: [] }));
    let vert = null, keys = null, cam = null;
    if (ver.ok) {
      if (dest === 'both') {
        markStep('vertical');
        vert = await invoke('easy_vertical_check').catch((e) => ({ ok: false, message: String(e) }));
      }
      markStep('keys');
      keys = await invoke('easy_apply_keys', { destination: dest }).catch((e) => ({ error: String(e) }));
      if (byStudio()) {
        markStep('studio');
        cam = await invoke('studio_launch').then(() => ({ ok: true })).catch((e) => ({ ok: false, message: String(e) }));
      }
    }
    markStep('end');
    await sleep(300);
    showDone(dest, ver, keys, vert, cam);
  }
  async function recheck() {
    if (S.busy || !last) return;
    S.busy = true;
    showView('run');
    try { await finish(last.dest, last.rep); } finally {
      S.busy = false;
      $$('#stepper button').forEach((b) => { b.disabled = false; });
      refreshStatus();
    }
  }

  // Les deux gestes que TikTok garde pour lui : dessinés, pour les retrouver d'un coup d'œil.
  function studioGuide() {
    return `<ol class="tt-steps">
        <li><span class="tt-pic" aria-hidden="true"><i class="add">+ Ajouter une source</i><i>Caméra</i><i class="hot">OBS Virtual Camera</i></span>
          <b>1. Ajoute l'image d'OBS</b><small>« Ajouter une source » → « Caméra » → « OBS Virtual Camera ». Pas besoin d'ajouter ta webcam : elle est déjà dans l'image.</small></li>
        <li><span class="tt-pic" aria-hidden="true"><i class="mic"><em></em><em></em><em></em><em></em></i><i class="hot">Passer en LIVE</i></span>
          <b>2. Vérifie ton micro, puis lance</b><small>La barre du micro doit bouger quand tu parles. Clique ensuite sur « Passer en LIVE ».</small></li>
      </ol>
      <details class="more"><summary>« Accès restreint à la caméra virtuelle » ?</summary>
        <p>TikTok la bloque pour les nouveaux comptes, et l'ouvre après plusieurs lives de 25 minutes dans LIVE Studio (il t'affiche combien). En attendant, passe par une fenêtre :</p>
        ${S.dest === 'tiktok' ? `<p>1. Ouvre l'image d'OBS dans une fenêtre et agrandis-la. 2. Dans LIVE Studio : « Ajouter une source » → « Capture de fenêtre » → cette fenêtre. Ne la réduis pas pendant le live.</p>
        <button type="button" class="btn small" data-tt="window">Ouvrir l'image d'OBS</button>` : '<p>Choisis « TikTok » seul à l\'étape 1 : LiveSetup te donnera la fenêtre à capturer.</p>'}</details>`;
  }
  Easy.studioGuide = studioGuide;
  Easy.launchStudio = async () => { await invoke('studio_launch'); toast('Ton image part vers TikTok LIVE Studio.', 'good'); };
  document.addEventListener('click', async (e) => {
    const t = (e.target.closest('[data-tt]') || {}).dataset?.tt;
    if (t !== 'window' && t !== 'launch') return;
    try {
      if (t === 'launch') await Easy.launchStudio();
      else { await invoke('studio_window'); toast('L\'image d\'OBS s\'est ouverte dans une fenêtre : agrandis-la.', 'good'); }
    } catch (err) { toast(String(err), 'bad'); }
  });

  function showDone(dest, ver, keys, vert, cam) {
    showView('done');
    const ok = ver && ver.ok;
    $('#done-title').textContent = ok ? 'Ton OBS est prêt !' : 'Presque prêt !';
    $('#done-sub').textContent = ok
      ? `OBS est ouvert sur ta configuration ${DEST_LABEL[dest]}, avec ${ver.scenes.length} scènes et ton look.`
      : 'Ta configuration est écrite. Il reste à vérifier qu\'OBS l\'a bien ouverte.';
    const steps = [];
    const k = keys || {};
    if (!ok) steps.push(['OBS n\'est pas encore vérifié', (ver && ver.message) || 'Ouvre OBS, puis vérifie à nouveau.', 'recheck']);
    else if (k.error) steps.push(['Tes clés n\'ont pas été envoyées à OBS', k.error, 'recheck']);
    if (dest !== 'tiktok') {
      if (k.twitch === 'ok') steps.push(['Clé Twitch dans OBS ✓', 'Rien à copier.']);
      else steps.push(['Connecte Twitch', k.twitch && k.twitch !== 'missing' ? k.twitch : 'Dans OBS : Paramètres → Stream → Service « Twitch » → colle ta clé (ou enregistre-la ici, étape 4, puis relance).']);
    }
    if (dest === 'tiktok' && !byStudio()) {
      if (k.tiktok === 'ok') steps.push(['Clé TikTok dans OBS ✓', 'Avant chaque live, TikTok LIVE Producer donne une nouvelle URL et une nouvelle clé : étape 4 → « Nouvelle clé pour ce live ». Si OBS est ouvert, il la reçoit aussitôt.']);
      else steps.push(['Connecte TikTok', k.tiktok && !['missing', 'manual'].includes(k.tiktok) ? k.tiktok : 'Dans OBS : Paramètres → Stream → « Personnalisé » → colle l\'URL du serveur et la clé de TikTok LIVE Producer.']);
    }
    if (dest === 'both') {
      if (vert && vert.ok) steps.push(['Scènes verticales prêtes ✓', `${vert.scenes} scènes pour TikTok, reliées à celles de Twitch : quand tu en changes, l'autre suit. Rien à placer.`]);
      else if (vert) steps.push(['Les scènes verticales ne sont pas prêtes', vert.message, 'recheck']);
      if (byStudio()) { /* pas de clé : voir plus bas */ }
      else if (k.tiktok === 'ok') steps.push(['Clé TikTok envoyée à OBS ✓', 'Avant chaque live : nouvelle URL et nouvelle clé TikTok → étape 4 → « Nouvelle clé pour ce live ». Si OBS est ouvert, il les reçoit aussitôt.']);
      else if (k.tiktok === 'missing') steps.push(['Ajoute ta clé TikTok', 'Étape 4 → TikTok. Si OBS est ouvert, il la reçoit aussitôt.']);
      else steps.push(['Colle ta clé TikTok dans OBS', 'Dans OBS : menu Docks → « Vertical », puis ⚙ dans ce panneau → colle l\'URL du serveur et la clé. Boutons de copie :', 'copy']);
    }
    if (dest !== 'tiktok' && twitchChannel()) steps.push(['Vérifie ton chat', `Écris un message sur twitch.tv/${twitchChannel()} : il doit apparaître dans OBS. Les commandes « ! » et les bots sont masqués.`]);
    steps.push(['Vérifie ta webcam', 'Dans la scène « Jeu » : si l\'image est noire, ferme l\'appli qui l\'utilise, puis double-clic sur « Webcam ».']);
    if (byStudio()) {
      if (cam && !cam.ok) steps.push(['TikTok LIVE Studio n\'a pas reçu ton image', cam.message, 'studio-retry']);
      else if (ok) steps.push(['Termine dans TikTok LIVE Studio', 'Il vient de s\'ouvrir. Connecte-toi s\'il te le demande, puis :', 'studio']);
      if (dest === 'both') steps.push(['Lance Twitch', 'Streamdeck → « Démarrer le live ».']);
    } else {
      steps.push(dest === 'both'
        ? ['Lance ton live', 'Streamdeck → « Démarrer le live » : Twitch et TikTok partent ensemble.']
        : ['Clique sur « Démarrer le streaming »', 'C\'est tout. Bon live !']);
    }
    $('#done-next').innerHTML = steps.map(([t, s, extra]) => `<li><b>${esc(t)}</b>${s ? `<small>${esc(s)}</small>` : ''}${extra === 'recheck' ? `<span class="row start"><button class="btn small primary" data-act="recheck">${ACTION_LABEL.recheck}</button></span>` : ''}${extra === 'copy' ? '<span class="row start"><button class="btn small" data-copy="server">Copier l\'URL du serveur</button><button class="btn small" data-copy="key">Copier la clé</button></span>' : ''}${extra === 'studio' ? studioGuide() : ''}${extra === 'studio-retry' ? '<span class="row start"><button class="btn small primary" data-tt="launch">Réessayer</button></span>' : ''}</li>`).join('');
    $('#obs-test').hidden = !ok;
    $('#obs-test [data-obs="safe"]').hidden = dest === 'twitch';
    $('#done-snap').textContent = 'Ta configuration précédente est sauvegardée : « Revenir à mon ancien OBS » la remet en 1 clic.';
  }
  $('#done-next').addEventListener('click', async (e) => {
    const part = (e.target.closest('[data-copy]') || {}).dataset?.copy;
    if (!part) return;
    // La clé va droit au presse-papiers côté Rust : la page ne la voit jamais.
    try { await invoke('easy_copy_tiktok', { part }); toast(`${part === 'key' ? 'Clé' : 'URL'} copiée pour 60 s : colle-la dans OBS.`, 'good'); }
    catch (err) { toast(String(err), 'bad'); }
  });

  // ── Retour arrière en 1 clic ──
  async function rollback() {
    if (!(await confirmBox('Revenir à ton ancien OBS ?', 'OBS sera fermé proprement, puis remis exactement comme avant ton dernier lancement. L\'état actuel est lui-même sauvegardé (Historique).', 'Revenir en arrière'))) return;
    try {
      closeDrawer();
      await invoke('easy_rollback');
      toast('C\'est fait : ton OBS est revenu comme avant. Tu peux le rouvrir.', 'good');
      showView(1);
      Easy.enterDest();
    } catch (err) { showError(err); }
    refreshStatus();
  }
  Easy.rollback = rollback;
  $('#easy-rollback').addEventListener('click', rollback);
  $('#done-rollback').addEventListener('click', rollback);
  $('#restart').addEventListener('click', () => { showView(1); renderPresets(); Easy.enterDest(); });
  $('#get-obs').addEventListener('click', () => invoke('easy_open_help', { which: 'obs' }).catch((e) => toast(String(e), 'bad')));
})();
