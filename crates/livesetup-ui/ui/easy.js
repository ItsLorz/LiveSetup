/* LiveSetup — les étapes de la configuration : plateforme (1), comptes (2), vérification (4), préparation
   d'OBS, installation guidée du module vertical et retour en arrière. Le look (3) est dans app.js, l'accueil
   dans home.js. Utilise app.js ($, $$, invoke, esc, toast, confirmBox, S, STEP, goStep…).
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
    connect_twitch: 'Connecter', connect_tiktok: 'Connecter', test_upload: 'Tester ma connexion',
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
    await defaultWay();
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
  // TikTok n'ouvre le LIVE qu'à partir de 1 000 abonnés : demandé une fois, avant tout réglage.
  const ACCESS = 'livesetup.tiktok-acces';
  const access = () => { try { return localStorage.getItem(ACCESS); } catch { return null; } };
  function setAccess(v) {
    try { localStorage.setItem(ACCESS, v); } catch { /* redemandé la prochaine fois */ }
    renderWay();
  }
  Easy.access = access;
  Easy.setAccess = setAccess;
  function renderWay() {
    $('#tt-way').hidden = S.dest === 'twitch';
    const a = access();
    const side = (html) => `<div class="tt-side">${html}</div>`;
    $('#tt-note').innerHTML = a === 'non'
      ? `<div><b>TikTok demande 1 000 abonnés pour passer en LIVE</b><p>C'est sa règle : aucun logiciel ne peut la contourner. En attendant, lance-toi sur Twitch.</p></div>${side('<button type="button" class="btn small primary" data-acc="twitch">Streamer sur Twitch</button><button type="button" class="link" data-acc="oui">J\'ai mes 1 000 abonnés</button>')}`
      : a !== 'oui' && S.cfg.tiktok_studio
        ? `<div><b>As-tu au moins 1 000 abonnés sur TikTok ?</b><p>TikTok l'exige pour passer en LIVE.</p></div>${side('<button type="button" class="btn small soft" data-acc="oui">Oui</button><button type="button" class="btn small" data-acc="non">Non, pas encore</button>')}`
        : `<div><b>TikTok, c'est bon</b><p>${S.cfg.tiktok_studio ? 'Ton live passera par TikTok LIVE Studio, l\'application officielle : aucune clé à copier.' : 'TikTok donne une nouvelle clé à chaque live : tu cliques sur « Copier », LiveSetup la reconnaît.'}</p></div>`;
  }
  // Sans clé enregistrée ni choix déjà fait, TikTok passe par LIVE Studio : rien à copier, jamais.
  const WAY = 'livesetup.tiktok-choix';
  const chosen = () => { try { return !!localStorage.getItem(WAY); } catch { return false; } };
  async function defaultWay() {
    if (S.dest === 'twitch' || S.cfg.tiktok_studio || chosen() || !S.easy) return;
    if (S.easy.resolution.checklist.some((t) => t.id === 'tiktok' && t.status === 'todo')) await setWay('studio', true);
  }
  async function setWay(way, auto) {
    S.cfg.tiktok_studio = way === 'studio';
    if (!auto) try { localStorage.setItem(WAY, way); } catch { /* redemandé la prochaine fois */ }
    renderWay();
    await saveCfg();
    if (way === 'studio') { await readStudio(); renderWay(); }
    if (S.step === STEP.accounts) renderKeys();
    Home.paint();
  }
  Easy.setWay = setWay;
  const getStudio = () => invoke('easy_open_help', { which: 'tiktok-studio' }).catch((err) => toast(String(err), 'bad'));
  // Installation finie : repérée au retour sur LiveSetup, sans bouton à cliquer.
  window.addEventListener('focus', async () => {
    if (!byStudio() || !studio || studio.installed || S.busy) return;
    await readStudio();
    if (!studio || !studio.installed) return;
    toast('TikTok LIVE Studio est installé : tout est prêt.', 'good');
    renderWay();
    await refreshStep();
    Home.paint();
  });
  $('#tt-way').addEventListener('click', (e) => {
    const acc = e.target.closest('[data-acc]')?.dataset.acc;
    if (acc === 'twitch') return setDest('twitch');
    if (acc) setAccess(acc);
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
    const plugin = S.easyBoth.vertical_installed ? '' : '<p class="mini">Un module gratuit s\'installera à la dernière étape, en 1 clic.</p>';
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

  // ── Étape 4 : test du micro et de la webcam ────────────────────────────────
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
    if (S.step !== STEP.check) { stream.getTracks().forEach((t) => t.stop()); return; }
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
    let camMsg = '', nextLook = started + 1500;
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
      // Webcam : validée seulement si une vraie image défile (pas dès que la caméra s'allume).
      if (video && now > nextLook) {
        nextLook = now + 1000;
        const live = !pv.paused && pv.currentTime > 0 && pv.videoWidth > 0;
        const dark = live && isDark(pv);
        if (!live && pv.paused) pv.play().catch(() => {});
        camMsg = dark ? ' Ta webcam envoie une image noire : ouvre son cache, ou autorise la caméra dans Windows.'
          : !live && now - started > 6000 ? ' Ta webcam est allumée mais n\'envoie pas d\'image : débranche-la, rebranche-la, puis relance le test.' : '';
      }
      media.raf = requestAnimationFrame(tick);
    };
    tick();
    media.timer = setTimeout(stopMedia, 45000);
  }
  $('#test-media').addEventListener('click', testMedia);
  ['#map-mic', '#map-webcam'].forEach((s) => $(s).addEventListener('change', () => { if (media) { stopMedia(); testMedia(); } }));

  // ── Étapes 2 (comptes) et 4 (vérification) ─────────────────────────────────
  const readState = () => Promise.all([invoke('easy_state', { destination: S.dest, presetId: S.preset }), byStudio() && readStudio()]).then(([st]) => { S.easy = st; });
  async function enterAccounts() {
    Extras.renderAlertsCard();
    await Promise.all([readState().catch(() => {}), Twitch.state ? 0 : Twitch.load()]);
    renderKeys();
  }
  Easy.enterAccounts = enterAccounts;

  async function enterCheck() {
    $('#advanced').open = false; // Mode Avancé toujours replié en arrivant sur l'étape
    Net.render();
    Net.auto();
    $('#go').disabled = true;
    try {
      const [, plan] = await Promise.all([readState(), invoke('plan', { presetId: S.preset })]);
      S.plan = plan;
    } catch (e) {
      $('#checklist').innerHTML = $('#alerts').innerHTML = '';
      return showError(e, $('#alerts'));
    }
    renderCheck();
  }
  Easy.enterCheck = enterCheck;
  // Après un test de connexion : nouveau pré-vol (débit adapté) sans tout réafficher.
  Easy.replan = async () => {
    try { S.plan = await invoke('plan', { presetId: S.preset }); } catch (e) { /* garde le plan précédent */ }
    if (S.step === STEP.check) await refreshStep();
  };
  // Le serveur a pu changer le débit conseillé (saisie manuelle, test Twitch) : la page suit.
  async function syncBitrate() {
    try { const c = await invoke('get_config'); S.cfg.bitrate_kbps = c.bitrate_kbps ?? null; S.cfg.auto_quality = c.auto_quality; } catch (e) { /* sans effet */ }
    Net.render();
  }

  // Relit l'état, puis redessine l'étape affichée.
  async function refreshStep() {
    try { await readState(); } catch (e) { /* garde l'état précédent */ }
    if (S.step === STEP.accounts) renderKeys();
    if (S.step === STEP.check) renderCheck();
  }
  Easy.refreshStep = refreshStep;

  // Ce qui empêche de préparer OBS, en une phrase ('' : rien).
  function blocked() {
    const r = S.easy.resolution;
    return r.state === 'fallback_safe' ? 'Choisis une seule plateforme pour l\'instant.'
      : r.state === 'simulcast_guided' && !S.easy.vertical_installed ? 'Installe d\'abord le module vertical, en 1 clic.'
      : byStudio() && !(studio && studio.installed) ? 'Installe d\'abord TikTok LIVE Studio.'
      : (S.plan?.humans ?? []).some((h) => h.level === 'fail') ? 'Il reste un point à régler.' : '';
  }

  const seen = {}; // dernier état affiché de chaque ligne : une coche ne s'anime que lorsqu'elle vient d'être gagnée
  function renderCheck() {
    if (!S.easy) return;
    const st = S.easy, r = st.resolution;
    // Le test de connexion a sa propre carte, et ce qui se fait tout seul n'a rien à demander.
    $('#checklist').innerHTML = r.checklist.filter((t) => t.id !== 'upload' && t.status !== 'auto' && !(t.id === 'twitch' && Twitch.linked() && t.status === 'ready')).map((t) => {
      const [cls, label] = STATUS[t.status];
      const was = seen[t.id];
      seen[t.id] = t.status;
      return `<div class="todo ${t.status}${t.status === 'ready' && was && was !== 'ready' ? ' fresh' : ''}"><span class="todo-ico ${cls}" role="img" aria-label="${label}">${ICO[cls]}</span><span class="todo-txt">${esc(t.label)}</span>
        ${t.action && t.status === 'todo' ? `<button class="btn small" data-act="${t.action}">${ACTION_LABEL[t.action]}</button>` : ''}</div>`;
    }).join('');
    renderAlerts();
    renderRecap();
    const why = blocked();
    todoCard(!!why);
    $('#go').disabled = !!why;
    $('#go').title = why;
  }

  /** Masquée si elle est vide ; en tête de colonne quand elle dit ce qui bloque. */
  function todoCard(first) {
    const c = $('#todo-card');
    c.classList.toggle('empty', !$('#checklist').innerHTML && !$('#alerts').innerHTML);
    c.classList.toggle('first', first);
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
      // Le chat et les alertes se règlent à l'étape « Comptes ».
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
    if (!into) return toast(msg, 'bad');
    into.insertAdjacentHTML('afterbegin', html);
    if (into.id === 'alerts') todoCard(true);
  }

  // ── Étape 2 : les comptes ──
  const ready = (id) => !!S.easy?.resolution.checklist.some((t) => t.id === id && t.status === 'ready');
  let rewrite = ''; // « Changer » : saisie affichée à la place de « Clé enregistrée »
  function keyCard(p) {
    const saved = ready(p) && p !== rewrite;
    const name = p === 'twitch' ? 'Ma propre clé' : DEST_LABEL[p];
    const badge = saved ? '<span class="badge ok">Clé enregistrée</span>' : '<span class="badge warn">Clé à ajouter</span>';
    const help = p === 'twitch'
      ? `<div class="help" hidden><p>Sur <b>twitch.tv</b> : Tableau de bord des créateurs → <b>Paramètres → Stream</b> → « Clé de stream principale » → <b>Copier</b>.</p>
         <p class="mini">Ne la donne à personne.</p><button class="btn small ghost" data-k="open-twitch">Ouvrir mon tableau de bord Twitch</button></div>`
      : '';
    if (saved) {
      return `<div class="key-card" data-p="${p}"><div class="kc-head"><b>${name}</b>${badge}</div>
                <span class="row start"><button class="btn small" data-k="test">Tester</button><button class="btn small ghost" data-k="change">${p === 'tiktok' ? 'Nouvelle clé pour ce live' : 'Changer'}</button><button class="btn small ghost danger" data-k="forget">Oublier</button></span>
        <p class="kmsg mini"></p></div>`;
    }
    const field = `<label class="field"><span>Clé de stream ${p === 'twitch' ? '<button type="button" class="link" data-k="help">Où trouver ma clé ?</button>' : ''}</span>
        <span class="key-row"><input type="password" data-f="key" placeholder="${p === 'twitch' ? 'live_…' : 'Clé de stream'}" spellcheck="false" autocomplete="off">
        <button type="button" class="icon-btn" data-k="eye" title="Afficher / masquer pendant la saisie" aria-label="Afficher la clé"><svg viewBox="0 0 24 24"><path d="M12 5c5 0 9 4.5 10 7-1 2.5-5 7-10 7S3 14.5 2 12c1-2.5 5-7 10-7zm0 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm0 2a2 2 0 1 1 0 4 2 2 0 0 1 0-4z"/></svg></button>
        <button type="button" class="btn soft" data-k="save">Enregistrer</button></span></label>`;
    const inner = p === 'twitch' ? field + help : `<div class="kw">${TtKey.html()}</div>
      <details class="more kw-hand"><summary>Coller à la main</summary>
        <label class="field"><span>URL du serveur</span><input type="text" data-f="server" placeholder="rtmp://…" spellcheck="false" autocomplete="off"></label>${field}</details>
      <button type="button" class="link" data-k="studio-on">Passer sans clé, avec TikTok LIVE Studio</button>`;
    return `<div class="key-card" data-p="${p}"><div class="kc-head"><b>${name}</b>${badge}</div>
      ${inner}
      <p class="kmsg mini"></p></div>`;
  }

  // TikTok sans clé : l'application officielle, à la place du champ de clé.
  function studioCard() {
    const ok = !!(studio && studio.installed);
    return `<div class="key-card" data-p="tiktok"><div class="kc-head"><b>TikTok LIVE Studio</b><span class="badge ${ok ? 'ok">Installé' : 'warn">À installer'}</span></div>
      <p class="mini">${ok ? 'Aucune clé à copier, jamais. LiveSetup l\'ouvre et y envoie ton image.' : 'L\'application officielle de TikTok, gratuite. Installe-la, puis reviens ici : LiveSetup la repère tout seul.'}</p>
      <span class="row start">${ok ? '' : '<button class="btn small soft" data-k="studio-get">Installer (gratuit)</button>'}
        <button type="button" class="link" data-k="studio-key">J'ai une clé de stream</button></span></div>`;
  }

  // Pseudo affiché à l'écran : donné par Twitch, sinon écrit ici.
  const pseudo = () => { const p = (S.cfg.branding.pseudo || '').trim(); return p === 'MonPseudo' ? '' : p; };
  const nameField = () => `<label class="field acc-name"><span>Ton pseudo, affiché sur ton stream</span><input id="acc-pseudo" maxlength="40" spellcheck="false" autocomplete="off" placeholder="TonPseudo" value="${esc(pseudo())}"></label>`;
  /** Sans compte Twitch ni pseudo, le stream n'aurait pas de nom. */
  Easy.checkName = () => {
    if (pseudo()) return true;
    const own = $('#keys .acc-own');
    if (own) own.open = true;
    $('#acc-pseudo')?.focus();
    toast(S.dest === 'tiktok' ? 'Écris ton pseudo : il s\'affiche sur ton stream.' : 'Connecte ton compte Twitch, ou écris ton pseudo.', 'bad');
    return false;
  };

  // « lunaa » (identifiant Twitch) et « Lunaa » (nom affiché) : la même personne.
  const same = (a, b) => String(a).toLowerCase() === String(b ?? '').toLowerCase();
  function twitchCard() {
    const t = Twitch.state;
    if (!t?.available) return `<div class="acc panel"><div class="acc-id"><span class="acc-face tw">${Twitch.ICON}</span><span><b>Twitch</b></span></div>${nameField()}${keyCard('twitch')}</div>`;
    const btn = (k, label, cls) => `<button type="button" class="${cls}" data-k="${k}">${label}</button>`;
    if (!Twitch.linked()) {
      return `<div class="acc panel"><div class="acc-id"><span class="acc-face tw">${Twitch.ICON}</span><span><b>Twitch</b><small>${t.login ? `Twitch demande de reconnecter ${esc(t.login)}.` : 'Ta clé, ton titre, ton chat et tes followers se règlent tout seuls.'}</small></span></div>
        ${btn('tw-link', `${Twitch.ICON}${t.login ? 'Reconnecter Twitch' : 'Se connecter avec Twitch'}`, 'btn big acc-tw')}
        <p class="mini">Tu acceptes sur le site de Twitch : LiveSetup ne voit jamais ton mot de passe.</p>
        <details class="more acc-own" ${ready('twitch') ? 'open' : ''}><summary>Continuer sans connecter Twitch</summary>${nameField()}${keyCard('twitch')}</details></div>`;
    }
    const own = t.key === 'manual' || rewrite === 'twitch';
    const ok = [[t.key, 'Clé de stream'], [t.can_manage, 'Titre et catégorie'], [true, 'Chat et alertes'], [true, 'Followers']].map(([v, l]) => `<li class="${v ? 'ok' : ''}">${v ? ICO.ok : ICO.warn}${l}</li>`).join('');
    const ask = !t.can_manage ? `<div class="acc-ask"><span><b>Il manque une autorisation</b><small>Avec elle : plus jamais de clé à copier, et ton titre se change depuis LiveSetup.</small></span>${btn('tw-link', 'Autoriser', 'btn soft')}</div>`
      : !t.key ? `<div class="acc-ask"><span><b>Ta clé de stream n'est pas encore arrivée</b><small>Twitch n'a pas répondu.</small></span>${btn('tw-key', 'Réessayer', 'btn soft')}</div>` : '';
    return `<div class="acc panel"><div class="acc-id"><span class="acc-face">${Space.face()}</span><span><b>${esc(same(t.login, S.cfg.branding.pseudo) ? S.cfg.branding.pseudo : t.login)}</b><small>Twitch${t.followers == null ? '' : ` · ${t.followers.toLocaleString('fr-FR')} follower${t.followers > 1 ? 's' : ''}`}</small></span><span class="badge ok">Connecté</span></div>
      <ul class="acc-ok">${ok}</ul>${ask}${own ? keyCard('twitch') : ''}
      <span class="row start">${own && t.can_manage ? btn('tw-auto', 'Reprendre la clé de Twitch', 'link') : own ? '' : btn('change', 'Utiliser une autre clé', 'link discreet')}${btn('tw-off', 'Déconnecter', 'link discreet')}</span></div>`;
  }
  const tiktokCard = () => `<div class="acc panel">${S.dest === 'tiktok' ? nameField() : ''}${byStudio() ? studioCard() : keyCard('tiktok')}</div>`;

  let keysHtml = '';
  function renderKeys(force = true) {
    if (!S.easy) return;
    const html = (S.dest !== 'tiktok' ? twitchCard() : '') + (S.dest !== 'twitch' ? tiktokCard() : '')
      + '<p class="mini acc-safe">Tes clés sont chiffrées sur ce PC et envoyées seulement à OBS.</p>';
    // Relevé des followers toutes les minutes : une saisie en cours n'est pas effacée.
    if (!force && (html === keysHtml || $('#keys').contains(document.activeElement))) return;
    keysHtml = html;
    $('#keys').innerHTML = html;
  }
  Twitch.watch(() => { if (S.step === STEP.accounts) renderKeys(false); });
  $('#keys').addEventListener('input', (e) => {
    if (e.target.id !== 'acc-pseudo') return;
    S.cfg.branding.pseudo = $('#b-pseudo').value = e.target.value.trim() || 'MonPseudo';
  });

  // OBS déjà ouvert sur la configuration de cette destination : la nouvelle clé y part tout de suite
  // (TikTok en donne une par live), sans refermer OBS. Renvoie la phrase à afficher.
  async function pushKey(p) {
    await refreshStatus();
    const st = S.status, inst = st?.installed_preset;
    if (!st?.obs_running || !inst || /-vertical$/.test(inst) !== (S.dest === 'tiktok')) return ['Elle partira dans OBS au prochain lancement.', 'good'];
    try {
      const r = (await invoke('easy_apply_keys', { destination: S.dest, auto: true }))[p];
      if (r === 'ok') return ['OBS l\'utilise déjà : rien à relancer.', 'good'];
      return [r === 'manual' ? 'Colle-la aussi dans OBS : menu Docks → « Vertical » → ⚙.' : r || 'Elle partira dans OBS au prochain lancement.', ''];
    } catch (err) { return ['OBS ne l\'a pas encore reçue. ' + err, 'bad']; }
  }

  $('#keys').addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target.matches('[data-f]')) { e.preventDefault(); $('[data-k="save"]', e.target.closest('.key-card')).click(); } });
  $('#keys').addEventListener('click', async (e) => {
    // Clé TikTok reconnue pendant la copie : rien à coller (golive.js).
    const kw = e.target.closest('[data-kw]')?.dataset.kw;
    if (kw === 'stop') return TtKey.stop();
    if (kw) {
      if (!(await TtKey.run($('.kw', e.target.closest('.key-card'))))) return;
      const [note, kind] = await pushKey('tiktok');
      toast(`Clé TikTok reconnue et chiffrée. ${note}`, kind);
      return refreshStep();
    }
    const btn = e.target.closest('[data-k]');
    if (!btn) return;
    const card = btn.closest('.key-card'), p = card ? card.dataset.p : 'twitch', k = btn.dataset.k, out = card ? $('.kmsg', card) : null;
    const run = async (fn) => { btn.disabled = true; try { await fn(); } catch (err) { if (out) { out.className = 'kmsg mini bad'; out.textContent = String(err); } else toast(String(err), 'bad'); } finally { btn.disabled = false; } };
    switch (k) {
      case 'tw-link': return Twitch.dialog();
      case 'tw-off': return Twitch.unlink();
      case 'tw-key': return run(async () => { await invoke('twitch_key'); await Twitch.load(); await refreshStep(); });
      case 'tw-auto': return run(async () => { rewrite = ''; await invoke('easy_forget_key', { platform: 'twitch' }); await invoke('twitch_key'); await Twitch.load(); await refreshStep(); toast('Clé reprise de ton compte Twitch.', 'good'); });
      case 'help': { const h = $('.help', card); h.hidden = !h.hidden; return; }
      case 'studio-get': return getStudio();
      case 'studio-on': case 'studio-key': return run(async () => { await setWay(k === 'studio-on' ? 'studio' : 'key'); await refreshStep(); });
      case 'open-twitch': return invoke('easy_open_help', { which: 'twitch-key' }).catch((err) => toast(String(err), 'bad'));
      case 'eye': { const i = $('[data-f="key"]', card); i.type = i.type === 'password' ? 'text' : 'password'; return; }
      case 'save':
        return run(async () => {
          const key = $('[data-f="key"]', card).value;
          const server = $('[data-f="server"]', card)?.value ?? null;
          await invoke('easy_set_key', { platform: p, key, server });
          rewrite = '';
          if (p === 'twitch') await Twitch.load();
          if (p === 'twitch') Net.auto(); else TtKey.fresh = true;
          const [note, kind] = await pushKey(p);
          toast(`Clé ${DEST_LABEL[p]} enregistrée et chiffrée. ${note}`, kind);
          await refreshStep();
        });
      case 'test':
        return run(async () => {
          out.className = 'kmsg mini';
          out.textContent = p === 'twitch' && S.easy.upload_test ? 'Test en cours (≈ 10 s, rien n\'est diffusé)…' : 'Test en cours…';
          const r = await invoke('easy_test_key', { platform: p });
          out.className = 'kmsg mini ' + (r.ok ? 'good' : 'bad');
          out.textContent = r.message;
          // Débit mesuré avec la clé : il est déjà enregistré. Sinon, le test de connexion prend le relais.
          if (r.upload_kbps) { await syncBitrate(); refreshStep(); } else if (r.ok && p === 'twitch') Net.auto();
        });
      case 'change':
        return rewriteCard(p);
      case 'forget':
        if (!(await confirmBox(`Oublier la clé ${DEST_LABEL[p]} ?`, 'Elle est supprimée de ce PC. Celle déjà enregistrée dans OBS n\'est pas modifiée.', 'Oublier'))) return;
        return run(async () => { await invoke('easy_forget_key', { platform: p }); await Twitch.load(); await refreshStep(); });
    }
  });
  function rewriteCard(p) {
    rewrite = p;
    renderKeys();
    $(`.key-card[data-p="${p}"] :is([data-kw], [data-f])`)?.focus();
  }

  // ── Boutons d'action : étapes, accueil, aide et « Lancer mon live » ──
  // Pendant la première configuration, on change d'étape ; ensuite, on ouvre seulement celle qu'il faut.
  const openStep = (n) => (S.step && !S.edit ? goStep(n) : editStep(n));
  async function doAction(act) {
    switch (act) {
      case 'connect_twitch': {
        const t = Twitch.state;
        if (t?.available && !(Twitch.linked() && t.can_manage)) return Twitch.dialog();
        if (t?.available && !t.key) { await invoke('twitch_key'); await Twitch.load(); return refreshStep(); }
        await openStep(STEP.accounts);
        return rewriteCard('twitch');
      }
      case 'connect_tiktok':
        await openStep(STEP.accounts);
        return byStudio() ? undefined : rewriteCard('tiktok');
      case 'link_twitch': return Twitch.dialog();
      case 'prepare': case 'goto_launch': return prepare();
      case 'platform': return openStep(STEP.dest);
      case 'send_keys': {
        const r = await invoke('easy_apply_keys', { destination: S.dest });
        const bad = [r.twitch, r.tiktok].find((x) => x && x !== 'ok' && x !== 'studio');
        return toast(!bad ? 'Clé envoyée à OBS.' : bad === 'missing' ? 'Il manque une clé : ouvre « Mes comptes ».' : bad === 'manual' ? 'Colle la clé TikTok dans OBS : menu Docks → « Vertical » → ⚙.' : bad, bad ? 'bad' : 'good');
      }
      case 'unmute': return toast((await invoke('live_toggle_mute')) ? 'Micro coupé.' : 'Micro rétabli.', 'good');
      case 'open_obs': await invoke('guide_open_obs'); toast('OBS s\'ouvre…', 'good'); return refreshStatus();
      case 'open_live': return Live.open();
      case 'start_background': await invoke('daemon', { action: 'start' }); await sleep(600); return refreshStatus();
      case 'copy_server': case 'copy_key': {
        // La clé va droit au presse-papiers côté Rust : la page ne la voit jamais.
        const part = act.slice(5);
        await invoke('easy_copy_tiktok', { part });
        return toast(`${part === 'key' ? 'Clé' : 'URL'} copiée pour 60 s : colle-la dans OBS.`, 'good');
      }
      case 'install_vertical': return openRepair();
      case 'install_studio': return getStudio();
      case 'test_upload': {
        // Test automatique (≈ 5 s) d'abord ; la saisie manuelle reste en secours.
        if (await Net.run()) return refreshStep();
        const v = await askUpload();
        if (v) { try { await invoke('easy_set_upload', { mbps: v }); await syncBitrate(); refreshStep(); } catch (err) { toast(String(err), 'bad'); } }
        return;
      }
      case 'switch_twitch_only': case 'switch_tiktok_only':
        await setDest(act === 'switch_twitch_only' ? 'twitch' : 'tiktok');
        toast(`Mode sûr : ${DEST_LABEL[S.dest]} seul.`, 'good');
        return S.step === STEP.check ? enterCheck() : refreshStep();
      case 'update_obs': case 'install_obs': return invoke('easy_open_help', { which: 'obs' }).catch((err) => toast(String(err), 'bad'));
      case 'pick_devices': return openStep(STEP.check);
      case 'edit_look': return openStep(STEP.look);
      case 'open_obs_once': return toast('Ouvre OBS une fois (il crée ses réglages), ferme-le, puis clique sur « Réessayer ».');
      case 'rename_in_obs': return toast('Dans OBS : menu Profil (ou Collection de scènes) → Renommer, puis reviens ici et réessaie.');
      case 'free_disk': return toast('Libère un peu de place (Corbeille, Téléchargements), puis réessaie.');
      case 'close_obs': return toast('Arrête le live ou l\'enregistrement dans OBS, ferme-le, puis réessaie.');
      case 'retry': return enterCheck();
      case 'recheck': return recheck();
    }
  }
  Easy.doAction = (act) => doAction(act).catch((err) => toast(String(err), 'bad')).finally(() => Help.refresh());
  document.addEventListener('click', (e) => {
    const b = e.target.closest('[data-act]');
    if (b && b.closest('#checklist, #alerts, .fixable')) Easy.doAction(b.dataset.act);
  });

  Easy.askUploadManual = async () => {
    const v = await askUpload();
    if (!v) return;
    try { await invoke('easy_set_upload', { mbps: v }); await syncBitrate(); toast('Qualité réglée sur ta connexion.', 'good'); if (S.step === STEP.check) Easy.replan(); else refresh(); } catch (err) { toast(String(err), 'bad'); }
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
  $('#adv-history').addEventListener('click', openHistory);
  $('#adv-overlays').addEventListener('click', () => invoke('open_folder', { which: 'overlays' }).catch((e) => toast(String(e), 'bad')));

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
        $('#repair-yes').onclick = ok ? () => { close(); S.step === STEP.check ? enterCheck() : refresh(); } : () => openRepair();
      } catch (err) {
        $('#repair-text').textContent = String(err);
        $('#repair-yes').textContent = 'Réessayer';
        $('#repair-yes').disabled = $('#repair-no').disabled = false;
        $('#repair-yes').onclick = () => openRepair();
      } finally { un(); }
    };
  }
  Easy.openRepair = openRepair;

  // ── Préparer OBS ─────────────────────────────────────────────────────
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

  /** Écrit les réglages dans OBS et l'ouvre. Renvoie true quand il ne manque plus rien pour le live. */
  async function prepare() {
    if (S.busy) return false;
    closeDrawer();
    if (S.step === STEP.check) {
      if (!(await leaveStep(true))) return false;
    } else {
      if (S.step && !(await leaveStep(false))) return false;
      // Depuis l'accueil : mêmes contrôles qu'à l'étape 4, qui s'ouvre s'il manque quelque chose.
      try { const [, plan] = await Promise.all([readState(), invoke('plan', { presetId: S.preset })]); S.plan = plan; }
      catch (e) { showError(e); return false; }
      const why = blocked();
      if (why) { S.step = 0; S.edit = false; await goStep(STEP.check); toast(why, 'bad'); return false; }
    }
    S.busy = true;
    const dest = S.dest, again = !!S.status?.installed_preset;
    S.cfg.destination = dest;
    S.cfg.format = dest === 'tiktok' ? 'vertical' : 'horizontal';
    linkChannel();
    if (!(await saveCfg())) { S.busy = false; return false; }
    showView('run');
    $('#run-title').textContent = again ? 'On met OBS à jour…' : 'On prépare ton OBS…';
    $('#run-steps').innerHTML = RUN_STEPS.map(([k, label]) => {
      const skip = k === 'transition' || (k === 'closing' && !S.status?.obs_running) || (k === 'vertical' && dest !== 'both');
      return `<li data-k="${k}" class="${skip ? 'skip' : ''}"><span class="st"></span><span>${label}</span></li>`;
    }).join('');
    const unlisten = await T.event.listen('inject-progress', (e) => markStep(e.payload));
    try {
      const making = () => { $('#run-steps [data-k="transition"]').classList.remove('skip'); markStep('transition'); };
      if (await buildTransition(S.cfg.format === 'vertical', making) && dest === 'both') await buildTransition(true, making);
      // Pilotage d'OBS toujours activé : nécessaire pour vérifier et brancher les clés.
      const rep = await invoke('inject_preset', { presetId: S.preset, closeObs: true, autoContext: true });
      preparedFor(dest);
      markWritten(true);
      return await finish(dest, rep, !again);
    } catch (e) {
      S.busy = false;
      await goStep(STEP.check);
      await showError(e, $('#alerts'));
      $('#alerts').scrollIntoView({ block: 'center' });
      return false;
    } finally {
      unlisten();
      S.busy = false;
    }
  }
  Easy.prepare = prepare;
  $('#go').addEventListener('click', prepare);

  // OBS relancé : vérifie, puis branche les clés. Rien n'est envoyé tant qu'OBS n'est pas sur la
  // configuration LiveSetup : ce serait écrit dans les réglages personnels de l'utilisateur.
  let last = null;
  async function finish(dest, rep, fresh) {
    last = { dest, rep };
    markStep('verify');
    const ver = await invoke('verify_obs', { profile: rep.profile_name, collection: rep.collection_name, timeoutS: 45 }).catch((e) => ({ ok: false, message: String(e) }));
    const left = [], todo = (title, text, ...buttons) => left.push({ title, text, buttons });
    const again = ['recheck', ACTION_LABEL.recheck];
    if (!ver.ok) todo('OBS n\'est pas encore vérifié', ver.message || 'Ouvre OBS, puis vérifie à nouveau.', again);
    else {
      if (dest === 'both') {
        markStep('vertical');
        const vert = await invoke('easy_vertical_check').catch((e) => ({ ok: false, message: String(e) }));
        if (!vert.ok) todo('Les scènes verticales ne sont pas prêtes', vert.message, again);
      }
      markStep('keys');
      // Clé manquante : l'accueil le dit déjà, avec le bouton pour l'ajouter.
      const k = await invoke('easy_apply_keys', { destination: dest }).catch((e) => ({ error: String(e) }));
      const refused = [k.error, k.twitch, k.tiktok].find((x) => x && !['ok', 'missing', 'manual', 'studio'].includes(x));
      if (refused) todo('Tes clés n\'ont pas été envoyées à OBS', refused, again);
      if (k.tiktok === 'manual') todo('Colle ta clé TikTok dans OBS', 'Dans OBS : menu Docks → « Vertical », puis ⚙ dans ce panneau.', ['copy_server', 'Copier l\'URL du serveur'], ['copy_key', 'Copier la clé']);
    }
    markStep('end');
    await sleep(300);
    S.busy = false;
    statusKey = '';
    await refreshStatus();
    await Home.show({ fresh, left });
    return !left.length;
  }
  async function recheck() {
    if (S.busy || !last) return;
    S.busy = true;
    showView('run');
    try { await finish(last.dest, last.rep, false); } finally { S.busy = false; }
  }

  // L'image passe par une fenêtre : TikTok bloque la caméra d'OBS sur les comptes récents. Ceux qui l'ont
  // débloquée peuvent la choisir.
  const CAM = 'livesetup.tiktok-camera-obs';
  const byCamera = () => { try { return localStorage.getItem(CAM) === '1'; } catch { return false; } };
  Easy.byCamera = byCamera;
  Easy.setCamera = (on) => { try { localStorage.setItem(CAM, on ? '1' : '0'); } catch { /* choix valable pour cette fois */ } };
  Easy.sendToStudio = async () => { await invoke('studio_launch', { window: !byCamera() }); Easy.sent = true; };

  /** Les clics à faire dans TikTok LIVE Studio, une seule fois : dessinés comme dans l'application. */
  Easy.studioGuide = () => `<ol class="tt-path">${(byCamera()
    ? ['+ Ajouter une source', 'Caméra', 'OBS Virtual Camera']
    : ['+ Ajouter une source', 'Capture de fenêtre', 'Image pour TikTok (LiveSetup)']).map((x) => `<li><span>${x}</span></li>`).join('')}</ol>`;

  // ── Retour arrière en 1 clic ──
  async function rollback() {
    if (!(await confirmBox('Revenir à ton ancien OBS ?', 'OBS sera fermé proprement, puis remis exactement comme avant ton dernier lancement. L\'état actuel est lui-même sauvegardé (Historique).', 'Revenir en arrière'))) return;
    try {
      closeDrawer();
      await invoke('easy_rollback');
      toast('C\'est fait : ton OBS est revenu comme avant. Tu peux le rouvrir.', 'good');
      markWritten(null);
      await refreshStatus();
      if (S.status?.installed_preset) Home.show(); else { S.step = 0; S.edit = false; goStep(STEP.dest); }
    } catch (err) { showError(err); }
  }
  Easy.rollback = rollback;
  $('#get-obs').addEventListener('click', () => invoke('easy_open_help', { which: 'obs' }).catch((e) => toast(String(e), 'bad')));
})();
