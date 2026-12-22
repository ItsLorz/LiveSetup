/* LiveSetup v1.0 · partie 1 : carte « Tes Alertes & Chatbox » (étape 4), et « Partager / Importer
   ma config » (Mode Avancé).
   - Les liens personnalisés (StreamElements, Streamlabs…) contiennent un jeton : ils partent
     directement vers le stockage chiffré (set_widget_url) et ne reviennent jamais vers la page.
   - Le fichier .livesetup ne contient jamais de clé, de lien privé ni d'identifiant matériel
     (filtré côté Rust : livesetup-core/src/share.rs). */
(function () {
  'use strict';

  const AC = { st: null, mode: null };
  const EL_LABEL = { alerts: 'Lien Alertes', chat: 'Lien Chatbox' };
  const EYE = '<svg viewBox="0 0 24 24"><path d="M12 5c5 0 9 4.5 10 7-1 2.5-5 7-10 7S3 14.5 2 12c1-2.5 5-7 10-7zm0 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm0 2a2 2 0 1 1 0 4 2 2 0 0 1 0-4z"/></svg>';

  // ── Vérification immédiate d'un lien collé (évite une source noire dans OBS) ──
  function checkUrl(raw, el) {
    const v = raw.trim();
    if (!v) return { empty: true };
    if (/\s/.test(v)) return { ok: false, msg: 'Le lien contient des espaces : recopie-le avec le bouton « Copier » du site.' };
    let u;
    try { u = new URL(v); } catch (e) { return { ok: false, msg: 'Ce n\'est pas un lien complet : il doit commencer par https://' }; }
    if (u.protocol !== 'https:') return { ok: false, msg: 'Le lien doit commencer par https:// (lien sécurisé).' };
    if (v.length > 2048) return { ok: false, msg: 'Lien trop long.' };
    // Mêmes refus que Rust (secrets::validate_widget_url) : identifiants, port, adresse IP, nom
    // local. « https://streamlabs.com@pirate.tld » mène à pirate.tld.
    const raw_host = (/^https:\/\/([^/?#]*)/.exec(v) || [])[1] || '';
    const labels = raw_host.split('.'), tld = labels[labels.length - 1].toLowerCase();
    if (labels.length < 2 || raw_host.length > 253 || !labels.every((l) => /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/i.test(l)) || !/^[a-z]./.test(tld)
      || ['localhost', 'local', 'lan', 'internal', 'home'].includes(tld) || /["<>\\^`{}|]/.test(v)) {
      return { ok: false, msg: 'Cette adresse n\'est pas celle d\'un service en ligne : recopie le lien avec le bouton « Copier » du site.' };
    }
    const host = raw_host.toLowerCase(), on = (d) => host === d || host.endsWith('.' + d);
    const path = (u.pathname + u.hash).toLowerCase();
    const prov = on('streamelements.com') ? 'StreamElements' : on('streamlabs.com') ? 'Streamlabs' : on('twitch.tv') ? 'Twitch' : '';
    let warn = '';
    if (el === 'alerts' && /chat-?box|\/chat\b/.test(path)) warn = 'Ce lien ressemble à un lien de chat : vérifie que c\'est bien celui des alertes.';
    else if (el === 'chat' && /alert-?box|\/alerts?\b/.test(path)) warn = 'Ce lien ressemble à un lien d\'alertes : vérifie que c\'est bien celui du chat.';
    else if (prov === 'StreamElements' && !path.includes('/overlay/')) warn = 'Sur StreamElements, le bon lien contient « /overlay/ » : utilise le bouton « Copier l\'URL » de l\'overlay.';
    else if (prov === 'Streamlabs' && !/alert-box|chat-box|\/widgets\//.test(path)) warn = 'Sur Streamlabs, copie le lien affiché sous « Widget URL ».';
    else if (prov === 'Twitch' && el === 'alerts') warn = 'Twitch ne fournit pas de lien d\'alertes : garde les alertes automatiques ou utilise StreamElements / Streamlabs.';
    else if (!prov) warn = 'Lien d\'un autre service : il sera utilisé tel quel dans OBS.';
    return { ok: true, prov, warn };
  }

  async function renderAlertsCard() {
    try {
      AC.st = await invoke('easy_alerts_state', { presetId: S.preset || '' });
    } catch (e) {
      AC.st = { custom_alerts: false, custom_chat: false, channel: null, generated: false };
    }
    if (AC.mode === null) AC.mode = AC.st.custom_alerts || AC.st.custom_chat ? 'custom' : 'auto';
    paint();
    loadFollows();
  }

  // ── Alertes de follow : Twitch ne les donne qu'avec l'autorisation du streamer ──
  let asking = 0; // demande en cours (0 : aucune)
  let asks = 0;
  async function loadFollows() {
    try { AC.fw = await invoke('twitch_state'); } catch (e) { AC.fw = null; }
    if (!asking) paintFollows();
  }
  function paintFollows(code) {
    const el = $('#ac-follow'), f = AC.fw;
    if (!el) return;
    if (!f) { el.innerHTML = ''; return; }
    const line = (kind, html, buttons) => { el.innerHTML = `<div class="ac-line ${kind}">${CHECK_ICONS[kind]}<span>${html}</span></div><div class="row start">${buttons}</div>`; };
    if (code) return line('info', `Une page Twitch s'est ouverte dans ton navigateur. Vérifie qu'elle affiche le code <b class="ac-code">${esc(code)}</b>, puis clique sur « Autoriser ».`, '<button type="button" class="btn small" data-x="tw-reopen">Rouvrir la page Twitch</button><button type="button" class="btn small ghost" data-x="tw-cancel">Annuler</button>');
    if (!f.available) return line('info', '<b>Alertes de follow</b> : Twitch ne les envoie pas sans autorisation. Pour les avoir, passe par StreamElements ou Streamlabs (gratuit).', '<button type="button" class="btn small" data-x="tw-links">Brancher StreamElements ou Streamlabs</button>');
    if (!f.login) return line('info', '<b>Alertes de follow</b> : Twitch demande ton accord. LiveSetup verra seulement la liste de tes followers, jamais ton mot de passe.', '<button type="button" class="btn small primary" data-x="tw-connect">Connecter Twitch</button>');
    if (f.expired) return line('warn', `<b>Alertes de follow en pause</b> : Twitch demande de reconnecter ${esc(f.login)}.`, '<button type="button" class="btn small primary" data-x="tw-connect">Reconnecter Twitch</button><button type="button" class="link" data-x="tw-off">Déconnecter</button>');
    const other = AC.st && AC.st.channel && AC.st.channel !== f.login.toLowerCase();
    const how = f.watching ? 'actives en ce moment.' : f.daemon_running ? 'prêtes, elles démarrent avec OBS.' : 'prêtes, elles démarrent après « Préparer et lancer mon OBS ».';
    line(other ? 'warn' : 'ok', `<b>Alertes de follow</b> de <b>twitch.tv/${esc(f.login)}</b> : ${how}${other ? ' Attention, ton chat est réglé sur une autre chaîne.' : ''}`, '<button type="button" class="link" data-x="tw-off">Déconnecter Twitch</button>');
  }
  async function connectTwitch() {
    const me = asking = ++asks;
    const fail = (err) => { if (me === asking) { asking = 0; invoke('twitch_cancel'); paintFollows(); toast(String(err), 'bad'); } };
    let c;
    try { c = await invoke('twitch_start'); } catch (e) { return fail(e); }
    if (me !== asking) return;
    paintFollows(c.code);
    const end = Date.now() + c.expires_in * 1000;
    let miss = 0;
    while (me === asking) {
      await new Promise((r) => setTimeout(r, c.interval * 1000));
      if (me !== asking) return;
      if (Date.now() > end) return fail('Le code Twitch a expiré : clique à nouveau sur « Connecter Twitch ».');
      let login = null;
      try { login = await invoke('twitch_poll'); miss = 0; } catch (e) {
        // Coupure d'Internet passagère : la demande reste valable.
        if (/^réseau/.test(String(e)) && ++miss < 5) continue;
        return fail(e);
      }
      if (me !== asking) return;
      if (!login) { paintFollows(c.code); continue; } // la carte a pu être redessinée entre-temps
      asking = 0;
      window.useChannel(login);
      if (await saveCfg()) toast(`Twitch connecté : chat, alertes et follows de twitch.tv/${login}.`, 'good');
      return renderAlertsCard();
    }
  }

  // Le vrai chat, lu par la même page que dans OBS : si un message s'affiche ici, il s'affichera là-bas.
  function liveChat() {
    const stage = $('#ac-stage');
    if (!stage) return;
    stage.hidden = false;
    stage.classList.add('chat');
    stage.dataset.base = 500;
    stage.innerHTML = frame(`${OV}/${S.cfg.branding.theme}/chat.html?v=${Date.now()}&channel=${encodeURIComponent(AC.st.channel)}`, 500, 309);
    ro.observe(stage);
    fitFrames(stage);
    $('#ac-msg').className = 'mini';
    $('#ac-msg').textContent = `Écris un message sur twitch.tv/${AC.st.channel} : il doit apparaître ici. Les commandes « ! » et les bots (Nightbot, WizeBot…) sont masqués.`;
  }

  function paint() {
    const st = AC.st;
    $$('#ac-mode button').forEach((b) => { b.classList.toggle('on', b.dataset.mode === AC.mode); b.setAttribute('aria-checked', b.dataset.mode === AC.mode); });
    const body = $('#ac-body');
    if (AC.mode === 'auto') {
      if (S.dest === 'tiktok' && !st.channel) {
        body.innerHTML = `<div class="ac-line ok">${CHECK_ICONS.info}<span>TikTok affiche déjà tes commentaires et tes cadeaux dans le live : rien à régler.</span></div>`;
        return;
      }
      if (st.channel) {
        body.innerHTML = `
          <div class="ac-line ok">${CHECK_ICONS.ok}<span>Chat et alertes de <b>twitch.tv/${esc(st.channel)}</b> (abonnements, raids, bits), en direct.</span></div>
          <div class="row start">
            <button type="button" class="btn small primary" data-x="live-chat">Tester mon chat</button>
            <button type="button" class="btn small primary" data-x="test">Tester une alerte</button>
            <button type="button" class="btn small" data-x="copy-alerts">Copier le lien des alertes</button>
            <button type="button" class="btn small ghost" data-x="copy-chat">Copier le lien du chat</button>
            <button type="button" class="link" data-x="change-channel">Changer de chaîne</button>
          </div>
          <div class="ac-stage" id="ac-stage" hidden></div>
          <p class="mini" id="ac-msg"></p>
          <div class="ac-follow" id="ac-follow"></div>`;
        paintFollows();
      } else {
        const p = window.pseudoAsChannel ? pseudoAsChannel() : '';
        body.innerHTML = `
          <div class="ac-line warn">${CHECK_ICONS.warn}<span>Indique ta chaîne Twitch pour afficher ton chat et tes alertes en direct.</span></div>
          <div class="ac-channel">
            <span class="prefix">twitch.tv/</span>
            <input id="ac-channel" maxlength="25" spellcheck="false" autocomplete="off" placeholder="tachaine" value="${esc(p)}" aria-label="Ta chaîne Twitch">
            <button type="button" class="btn small primary" data-x="use-channel">${p ? `Utiliser ${esc(p)}` : 'Utiliser'}</button>
          </div>
          <p class="mini" id="ac-msg">${p ? 'Pré-rempli avec ton pseudo : corrige-le si ta chaîne a un autre nom.' : ''}</p>`;
      }
      return;
    }
    // Mode « Mes liens »
    const row = (el, set) => `
      <div class="ac-url" data-el="${el}">
        <div class="ac-url-head"><b>${EL_LABEL[el]}</b>${set ? '<span class="badge ok">Enregistré (chiffré)</span>' : '<span class="badge info">Automatique si vide</span>'}</div>
        <span class="key-row"><input type="password" data-f="url" placeholder="${set ? 'Colle un nouveau lien pour le remplacer' : 'https://…'}" spellcheck="false" autocomplete="off" aria-label="${EL_LABEL[el]}">
          <button type="button" class="icon-btn" data-x="eye" title="Afficher / masquer pendant la saisie" aria-label="Afficher le lien">${EYE}</button></span>
        <p class="mini url-msg"></p>
        <span class="row start"><button type="button" class="btn small primary" data-x="save" disabled>Enregistrer</button>
          ${set ? '<button type="button" class="btn small ghost danger" data-x="remove">Retirer</button>' : ''}
          ${el === 'chat' && st.channel ? '<button type="button" class="link" data-x="twitch-chat">Utiliser le chat Twitch officiel</button>' : ''}</span>
      </div>`;
    body.innerHTML = `
      <p class="mini">Colle les liens de ton service : ils remplacent les alertes et le chat de LiveSetup dans OBS. Ils restent chiffrés sur ce PC et ne sont jamais partagés.</p>
      <div class="ac-urls">${row('alerts', st.custom_alerts)}${row('chat', st.custom_chat)}</div>
      <details class="more ac-guide">
        <summary>Où trouver mon lien ?</summary>
        <div class="seg small" id="ac-guide-tabs" role="tablist">
          <button type="button" data-g="se" class="on">StreamElements</button>
          <button type="button" data-g="sl">Streamlabs</button>
          <button type="button" data-g="tw">Twitch (chat)</button>
        </div>
        <div class="ac-guide-body" data-g="se">
          <ol>
            <li>Ouvre tes overlays StreamElements et connecte-toi avec Twitch.</li>
            <li>Crée un overlay (1920×1080), ajoute le widget <b>AlertBox</b> pour les alertes (ou <b>Chat</b> pour le chat), puis enregistre.</li>
            <li>Dans la liste des overlays, clique sur l'icône de lien (« Copier l'URL ») et colle-le ici.</li>
          </ol>
          <button type="button" class="btn small ghost" data-x="open" data-h="se-overlays">Ouvrir StreamElements</button>
        </div>
        <div class="ac-guide-body" data-g="sl" hidden>
          <ol>
            <li>Ouvre l'<b>Alert Box</b> (alertes) ou la <b>Chat Box</b> (chat) de Streamlabs et connecte-toi avec Twitch.</li>
            <li>En haut de la page, dans « Widget URL », clique pour afficher le lien.</li>
            <li>Clique sur <b>Copy</b> et colle-le dans le bon champ ici.</li>
          </ol>
          <span class="row start"><button type="button" class="btn small ghost" data-x="open" data-h="sl-alertbox">Ouvrir l'Alert Box</button>
            <button type="button" class="btn small ghost" data-x="open" data-h="sl-chatbox">Ouvrir la Chat Box</button></span>
        </div>
        <div class="ac-guide-body" data-g="tw" hidden>
          <ol>
            <li>Le chat officiel de Twitch peut s'afficher directement dans OBS.</li>
            <li>Clique sur « Utiliser le chat Twitch officiel » sous le champ Chatbox : LiveSetup remplit le lien de ta chaîne.</li>
            <li>Clique sur Enregistrer. Twitch n'a pas de lien d'alertes : laisse ce champ vide (alertes automatiques).</li>
          </ol>
        </div>
      </details>`;
  }

  // Aperçu local d'une alerte (sans OBS) : même page que dans OBS, servie par l'app.
  function localTest() {
    const stage = $('#ac-stage');
    if (!stage) return;
    stage.hidden = false;
    stage.classList.remove('chat');
    stage.dataset.base = 950;
    stage.innerHTML = frame(`${OV}/${S.cfg.branding.theme}/alerts.html?v=${Date.now()}`, 950, 288);
    ro.observe(stage);
    fitFrames(stage);
    const f = $('iframe', stage);
    f.addEventListener('load', () => setTimeout(() => {
      f.contentWindow && f.contentWindow.postMessage({ livesetup: { method: 'triggerAlert', args: [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]] } }, '*');
    }, 600), { once: true });
  }

  async function saveChannel(handle) {
    const h = handle.trim().replace(/^@/, '').replace(/^https?:\/\/(www\.)?twitch\.tv\//i, '').replace(/\/+$/, '');
    if (!/^[A-Za-z0-9_]{2,25}$/.test(h)) { $('#ac-msg').className = 'mini bad'; $('#ac-msg').textContent = 'Une chaîne Twitch : 2 à 25 lettres, chiffres ou _ (sans espace).'; return; }
    window.useChannel(h);
    if (!(await saveCfg())) return;
    toast(`Chat et alertes branchés sur twitch.tv/${h.toLowerCase()}.`, 'good');
    await renderAlertsCard();
    if (Easy.enterLaunch) Easy.enterLaunch();
  }

  $('#ac-mode').addEventListener('click', async (e) => {
    const b = e.target.closest('button');
    if (!b || b.dataset.mode === AC.mode) return;
    if (b.dataset.mode === 'auto' && (AC.st.custom_alerts || AC.st.custom_chat)) {
      if (!(await confirmBox('Revenir aux alertes automatiques ?', 'Tes liens personnalisés seront retirés de ce PC, et LiveSetup reprendra ses alertes et son chat intégrés au prochain lancement.', 'Revenir en automatique'))) return;
      try {
        await invoke('set_widget_url', { element: 'alerts', url: '' });
        await invoke('set_widget_url', { element: 'chat', url: '' });
      } catch (err) { toast(String(err), 'bad'); return; }
    }
    AC.mode = b.dataset.mode;
    await renderAlertsCard();
  });

  $('#ac-body').addEventListener('input', (e) => {
    const inp = e.target.closest('[data-f="url"]');
    if (!inp) return;
    const box = inp.closest('.ac-url'), msg = $('.url-msg', box), r = checkUrl(inp.value, box.dataset.el);
    $('[data-x="save"]', box).disabled = !r.ok;
    inp.classList.toggle('bad', r.ok === false);
    msg.className = 'mini url-msg ' + (r.empty ? '' : r.ok ? (r.warn ? 'warn' : 'good') : 'bad');
    msg.textContent = r.empty ? '' : !r.ok ? r.msg : r.warn || `Lien ${r.prov} valide ✓`;
  });

  $('#ac-body').addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target.id === 'ac-channel') saveChannel(e.target.value);
  });

  $('#ac-body').addEventListener('click', async (e) => {
    const b = e.target.closest('[data-x], [data-g]');
    if (!b) return;
    if (b.dataset.g && b.closest('#ac-guide-tabs')) {
      $$('#ac-guide-tabs button').forEach((x) => x.classList.toggle('on', x === b));
      $$('.ac-guide-body').forEach((x) => { x.hidden = x.dataset.g !== b.dataset.g; });
      return;
    }
    const x = b.dataset.x, box = b.closest('.ac-url');
    switch (x) {
      case 'live-chat': return liveChat();
      case 'tw-connect': b.disabled = true; return connectTwitch();
      case 'tw-reopen': return invoke('twitch_reopen').catch((err) => toast(String(err), 'bad'));
      case 'tw-cancel': asking = 0; invoke('twitch_cancel'); return paintFollows();
      case 'tw-links': AC.mode = 'custom'; paint(); { const g = $('.ac-guide'); if (g) g.open = true; } return;
      case 'tw-off':
        if (!(await confirmBox('Déconnecter Twitch ?', 'Les alertes de follow s\'arrêtent. Le chat et les autres alertes continuent.', 'Déconnecter'))) return;
        try { await invoke('twitch_disconnect'); toast('Twitch déconnecté.', 'good'); } catch (err) { toast(String(err), 'bad'); }
        return loadFollows();
      case 'use-channel': return saveChannel($('#ac-channel').value);
      case 'change-channel':
        AC.st.channel = null;
        paint();
        $('#ac-channel').value = '';
        return $('#ac-channel').focus();
      case 'test':
        if (S.status && S.status.obs_running) {
          try {
            await invoke('obs_overlay', { method: 'triggerAlert', args: [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]] });
            $('#ac-msg').className = 'mini good';
            $('#ac-msg').textContent = 'Alerte envoyée : regarde OBS (scène en cours).';
            return;
          } catch (err) { /* OBS pas encore configuré par LiveSetup : aperçu local */ }
        }
        $('#ac-msg').className = 'mini';
        $('#ac-msg').textContent = 'Aperçu sur ce PC. Une fois OBS lancé, ce bouton envoie l\'alerte directement dans OBS.';
        return localTest();
      case 'copy-alerts': case 'copy-chat': {
        const element = x === 'copy-alerts' ? 'alerts' : 'chat';
        try {
          const link = await invoke('easy_overlay_link', { presetId: S.preset, element });
          await navigator.clipboard.writeText(link);
          // Déjà branché dans OBS par LiveSetup : ce lien sert à l'ajouter ailleurs (autre scène, autre logiciel).
          toast(element === 'alerts' ? 'Lien des alertes copié : colle-le dans une source « Navigateur ».' : 'Lien du chat copié : colle-le dans une source « Navigateur ».', 'good');
        } catch (err) { toast(String(err), 'bad'); }
        return;
      }
      case 'eye': { const i = $('[data-f="url"]', box); i.type = i.type === 'password' ? 'text' : 'password'; return; }
      case 'twitch-chat': {
        const i = $('[data-f="url"]', box);
        i.type = 'text';
        i.value = `https://www.twitch.tv/popout/${AC.st.channel}/chat?popout=`;
        i.dispatchEvent(new Event('input', { bubbles: true }));
        return;
      }
      case 'save': {
        const el = box.dataset.el, url = $('[data-f="url"]', box).value.trim();
        if (!checkUrl(url, el).ok) return;
        b.disabled = true;
        try {
          await invoke('set_widget_url', { element: el, url });
          toast(`${EL_LABEL[el]} enregistré (chiffré) : il sera dans OBS au prochain « Préparer et lancer ».`, 'good');
          await renderAlertsCard();
        } catch (err) {
          b.disabled = false;
          const m = $('.url-msg', box); m.className = 'mini url-msg bad'; m.textContent = String(err);
        }
        return;
      }
      case 'remove': {
        const el = box.dataset.el;
        try {
          await invoke('set_widget_url', { element: el, url: '' });
          toast(`${EL_LABEL[el]} retiré : retour à la version automatique.`, 'good');
          await renderAlertsCard();
        } catch (err) { toast(String(err), 'bad'); }
        return;
      }
      case 'open': return invoke('easy_open_help', { which: b.dataset.h }).catch((err) => toast(String(err), 'bad'));
    }
  });

  // ── Partager / importer ma config (.livesetup) ─────────────────────────────
  $('#share-export').addEventListener('click', async () => {
    readBrand();
    if (!(await saveCfg())) return;
    try {
      const path = await invoke('easy_export_config', { presetId: S.preset });
      toast(`Config enregistrée : ${path.split('\\').slice(-2).join('\\')} (dossier ouvert). Aucune clé ni lien privé dedans.`, 'good');
    } catch (err) { toast(String(err), 'bad'); }
  });
  $('#share-import').addEventListener('click', () => { $('#share-file').value = ''; $('#share-file').click(); });
  $('#share-file').addEventListener('change', async () => {
    const file = $('#share-file').files[0];
    if (!file) return;
    if (file.size > 64 * 1024) { toast('Ce fichier est trop gros pour être une config LiveSetup.', 'bad'); return; }
    // Utilisateur déjà personnalisé : on garde son pseudo et ses réseaux (on reprend le style d'un ami
    // sans prendre son nom). Nouveau PC (pseudo par défaut) : on reprend tout.
    const keepIdentity = S.cfg.branding.pseudo !== 'MonPseudo';
    const ok = await confirmBox(`Importer « ${file.name} » ?`,
      'Le style, le look, les couleurs et les textes remplacent les tiens'
      + (keepIdentity ? ' (ton pseudo et tes réseaux sont gardés)' : '')
      + '. Ton matériel et tes clés ne changent pas. OBS n\'est modifié qu\'au prochain « Préparer et lancer ».', 'Importer');
    if (!ok) return;
    try {
      const text = await file.text();
      const out = await invoke('easy_import_config', { text, keepIdentity });
      S.cfg = out.cfg;
      S.preset = out.preset_id;
      S.dest = out.cfg.destination || 'twitch';
      S.pvFmt = S.dest === 'tiktok' ? 'vertical' : 'horizontal';
      renderPresets();
      toast('Config importée : voici le look. Relance « Préparer et lancer » pour l\'appliquer à OBS.', 'good');
      goStep(2);
    } catch (err) { toast(String(err), 'bad'); }
  });

  window.Extras = { renderAlertsCard, checkUrl };
})();
