/* LiveSetup — Mode Avancé : « Multistream & Dual-Preview » (tiroir large, réglages experts).
   Le parcours débutant (easy.js) n'y renvoie jamais : il reste accessible depuis « Mode Avancé ».
   Utilise les utilitaires d'app.js ($, invoke, esc, toast, confirmBox, openDrawer, S, CHECK_ICONS).
   Aucune clé n'est jamais affichée : les champs de clé sont en écriture seule. */
(function () {
  'use strict';

  const MODES = [
    ['off', 'Désactivé', 'OBS diffuse comme d\'habitude.', ''],
    ['relay', 'Relais', 'OBS → relais MediaMTX → chaque plateforme. Un seul encodage.', 'local : upload × cibles · VPS : upload × 1'],
    ['restream', 'Restream', 'Service natif d\'OBS vers Restream, qui redistribue.', '1 encodage · upload × 1'],
    ['multi_rtmp', 'Multi-RTMP', 'Plugin obs-multi-rtmp dans OBS.', 'upload × cibles'],
  ];
  const PLATFORMS = [['twitch', 'Twitch', 'rtmp://live.twitch.tv/app'], ['youtube', 'YouTube', 'rtmp://a.rtmp.youtube.com/live2'], ['kick', 'Kick', ''], ['custom', 'RTMP perso', '']];
  const STATE_LABEL = { waiting: 'En attente d\'OBS', connecting: 'Connexion…', live: 'En direct', retrying: 'Reconnexion', failed: 'Échec', disabled: 'Désactivée' };
  const BADGE = { live: 'ok', connecting: 'info', waiting: 'idle', retrying: 'warn', failed: 'fail', disabled: 'idle' };

  let M = null; // dernier état (ms_state)
  let timer = null;
  const tests = {}; // id → résultat du test de connexion

  const ck = (c) => `<div class="ck ${c.level}">${CHECK_ICONS[c.level] ?? CHECK_ICONS.info}<span>${esc(c.message)}${c.hint ? `<small>${esc(c.hint)}</small>` : ''}</span></div>`;
  const mbps = (k) => (k / 1000).toFixed(1).replace('.', ',') + ' Mb/s';
  const busy = async (btn, fn) => {
    if (btn) btn.disabled = true;
    try { return await fn(); } catch (e) { toast(String(e), 'bad'); } finally { if (btn) btn.disabled = false; }
  };

  async function load() {
    M = await invoke('ms_state', { presetId: S.preset || '' });
    return M;
  }

  // ── Dual-Preview ──────────────────────────────────────────────────────────
  function dualHtml(d) {
    const dock = d.mode === 'dock';
    const list = (items, ico) => items.map((i) => `<li class="${i.done ? 'done' : ''}"><i>${i.done ? ico : '○'}</i>${esc(i.label)}</li>`).join('');
    return `
      <section class="ms-card">
        <div class="ms-title"><h3>Dual-Preview 16:9 + 9:16</h3>
          <span class="badge ${dock ? 'ok' : 'info'}">${dock ? esc(d.plugin?.name || 'Dock vertical') + ' détecté' : '2 instances d\'OBS'}</span></div>
        <div class="dual-viz" aria-hidden="true"><span class="h">16:9</span><span class="link">⇄ overlays synchronisés</span><span class="v">9:16</span></div>
        <p>${dock
          ? 'Une seule instance d\'OBS affiche les deux canevas. « Préparer le 9:16 » (OBS ouvert) dépose les overlays 9:16 dans la scène « LiveSetup · Overlays 9:16 » ; tu les ajoutes ensuite aux scènes du dock Vertical (Vertical Sources → + → Navigateur web → « 9:16 · … »). La configuration du plugin et tes clés 9:16 ne sont jamais touchées.'
          : 'Aucun dock vertical détecté : LiveSetup prépare un profil 1080×1920 séparé et l\'ouvre dans une 2e instance « OBS Vertical », sans toucher à ton OBS principal.'}</p>
        <div class="ms-cols">
          <div><b>Automatisé</b><ul class="ms-list">${list(d.automated, '✓')}</ul></div>
          <div><b>À faire toi-même</b><ul class="ms-list manual">${list(d.manual, '✋')}</ul></div>
        </div>
        ${d.checks.checks.length ? `<div class="checks">${d.checks.checks.map(ck).join('')}</div>` : ''}
        <div class="row start">
          <button class="btn small ${d.vertical_ready ? '' : 'primary'}" data-a="dual-prepare">${d.vertical_ready ? 'Régénérer le 9:16' : 'Préparer le 9:16'}</button>
          ${dock ? '' : `<button class="btn small ${d.vertical_ready ? 'primary' : ''}" data-a="dual-launch" ${d.vertical_ready ? '' : 'disabled'}>Lancer OBS Vertical</button>`}
          <button class="btn small ghost" data-a="dual-guide">${dock ? 'Guide d\'ancrage' : 'Guide'}</button>
        </div>
      </section>`;
  }

  // ── Mode ──────────────────────────────────────────────────────────────────
  function modeHtml(m) {
    const c = m.config;
    const relayLocal = c.relay.host === 'local';
    const mr = m.plugins.find((p) => p.kind === 'multi_rtmp');
    const upMbps = c.upload_kbps ? (c.upload_kbps / 1000).toString().replace('.', ',') : '';
    const b = m.budget;
    const ratio = b.upload_kbps ? Math.min(1.2, b.upload_needed_kbps / b.upload_kbps) : 0;
    const lvl = ratio > 0.9 ? 'fail' : ratio > 0.75 ? 'warn' : 'ok';
    return `
      <section class="ms-card">
        <div class="ms-title"><h3>Multistream</h3>${relayStateBadge(m)}</div>
        <div class="ms-modes" role="radiogroup">${MODES.map(([id, name, desc, cost]) => `
          <button class="ms-mode ${c.mode === id ? 'on' : ''}" data-mode="${id}" role="radio" aria-checked="${c.mode === id}">
            <b>${name}</b><small>${desc}</small>${cost ? `<em>${cost}</em>` : ''}</button>`).join('')}</div>
        ${c.mode === 'relay' ? `
          <div class="seg" role="radiogroup">
            <button class="${relayLocal ? 'on' : ''}" data-host="local">Sur ce PC</button>
            <button class="${relayLocal ? '' : 'on'}" data-host="vps">Sur un VPS</button>
          </div>
          ${relayLocal ? `
            <div class="ms-bins"><span class="${m.mediamtx ? 'ok' : 'fail'}">mediamtx.exe ${m.mediamtx ? '✓' : 'manquant'}</span><span class="${m.ffmpeg ? 'ok' : 'fail'}">ffmpeg.exe ${m.ffmpeg ? '✓' : 'manquant'}</span>
              ${m.mediamtx && m.ffmpeg ? '' : '<button class="btn small ghost" data-a="open-bin">Ouvrir le dossier bin</button>'}</div>
            <p class="hint">Le relais local évite un 2e encodage, mais chaque plateforme repart de ton PC : l'upload est multiplié par le nombre de cibles.</p>`
          : `
            <label class="field"><span>Adresse du VPS <small>rtmp://mon-vps.fr:1935</small></span>
              <input type="text" id="ms-vps" value="${esc(c.relay.vps_url)}" placeholder="rtmp://mon-vps.fr:1935" spellcheck="false"></label>
            <p class="hint">Le VPS duplique le flux : ton PC n'envoie qu'un seul flux. Les clés restent à saisir sur le VPS (jamais exportées).</p>`}`
        : ''}
        ${c.mode === 'restream' ? `
          <label class="field"><span>Clé Restream <small>${m.restream_key ? 'enregistrée, chiffrée' : 'tableau de bord Restream → OBS'}</small></span>
            <span class="key-row"><input type="password" id="ms-restream-key" placeholder="${m.restream_key ? '•••••••• (remplacer)' : 're_xxxxxxxx'}" autocomplete="off">
            <button class="btn small" data-a="restream-key">Enregistrer</button></span></label>
          <p class="hint">LiveSetup règle le service natif « Restream.io » d'OBS. Les plateformes se gèrent dans Restream, selon leurs conditions.</p>` : ''}
        ${c.mode === 'multi_rtmp' ? `
          <div class="ck ${mr ? (m.multirtmp.loaded === false ? 'fail' : 'ok') : 'fail'}">${CHECK_ICONS[mr ? (m.multirtmp.loaded === false ? 'fail' : 'ok') : 'fail']}
            <span>${mr ? `obs-multi-rtmp détecté${m.multirtmp.loaded === true ? ' et chargé par OBS ' + esc(m.multirtmp.obs_version || '') : m.multirtmp.loaded === false ? ' mais NON chargé par OBS (version incompatible ?)' : ' (chargement à confirmer : lance OBS une fois)'}` : 'obs-multi-rtmp non installé'}
            <small>Sa configuration est sauvegardée dans chaque snapshot ; LiveSetup n'y écrit pas (format interne du plugin).</small></span></div>` : ''}
        ${c.mode !== 'off' ? `
          <div class="ms-budget">
            <label class="field"><span>Ton upload <small>speedtest, ou « Tester le débit » sur une cible Twitch</small></span>
              <span class="key-row"><input type="number" id="ms-up" min="1" max="10000" step="0.1" value="${upMbps}" placeholder="ex. 20"><em>Mb/s</em></span></label>
            <div class="bar ${lvl}" title="Débit nécessaire / upload"><i style="width:${Math.round(Math.min(ratio, 1) * 100)}%"></i></div>
            <small>${mbps(b.upload_needed_kbps)} nécessaires · ${b.streams_out} flux sortant(s) · ${b.encodes} encodage(s)${b.upload_kbps ? ' · ' + Math.round(ratio * 100) + ' % de ton upload' : ''}</small>
          </div>
          <label class="switch"><input type="checkbox" id="ms-vlive" ${c.vertical_live ? 'checked' : ''}><i></i>
            <span><b>Diffuser aussi le 9:16 en direct</b><small>${m.vertical_kbps ? 'Sortie verticale : ' + mbps(m.vertical_kbps) + '. ' : 'Prépare d\'abord le 9:16. '}Deux encodages simultanés : surveille la charge GPU.</small></span></label>` : ''}
      </section>`;
  }

  function relayStateBadge(m) {
    const c = m.config;
    if (c.mode !== 'relay') return '';
    if (c.relay.host === 'vps') return '<span class="badge idle">Relais distant</span>';
    if (!m.relay) return '<span class="badge idle">Relais arrêté</span>';
    return m.relay.source_ready ? '<span class="badge ok">Relais actif · flux OBS reçu</span>' : '<span class="badge info">Relais actif · en attente d\'OBS</span>';
  }

  // ── Cibles ────────────────────────────────────────────────────────────────
  function targetHealth(m, t) {
    const st = m.relay?.targets?.find((x) => x.id === t.id);
    if (!t.enabled) return '<span class="badge idle">Désactivée</span>';
    if (!m.keys[t.id]) return '<span class="badge fail">Clé manquante</span>';
    if (m.config.mode === 'relay' && m.config.relay.host === 'local' && st && m.relay) {
      let txt = STATE_LABEL[st.state] || st.state;
      if (st.state === 'live') txt += ` · ${st.bitrate_kbps ?? '…'} kb/s${st.speed ? ' · ×' + st.speed.toFixed(2) : ''}`;
      if (st.state === 'retrying' && st.retry_in_s != null) txt += ` dans ${st.retry_in_s} s`;
      if (st.suspect_key) txt += ' · clé refusée ?';
      const err = st.last_error ? ` title="${esc(st.last_error)}"` : '';
      return `<span class="badge ${BADGE[st.state] || 'idle'}"${err}>${esc(txt)}</span>`;
    }
    return '<span class="badge idle">Clé chiffrée ✓</span>';
  }

  function targetsHtml(m) {
    const c = m.config;
    if (c.mode === 'off' || c.mode === 'restream') return '';
    const rows = c.targets.map((t) => {
      const r = tests[t.id];
      const test = r ? (r.latency_ms != null
        ? `<small class="ok">✓ ${r.latency_ms} ms${r.rtmp_handshake === true ? ' · serveur RTMP OK' : r.rtmp_handshake === false ? ' · pas de réponse RTMP' : ''}</small>`
        : `<small class="fail">✕ ${esc(r.error || 'injoignable')}</small>`) : '';
      return `
        <div class="tg" data-id="${esc(t.id)}">
          <div class="tg-main">
            <label class="mini-switch" title="Activer / désactiver"><input type="checkbox" data-a="toggle" ${t.enabled ? 'checked' : ''}><i></i></label>
            <span class="tg-name"><b>${esc(t.name)}</b><small>${esc(t.ingest)}</small></span>
            ${targetHealth(m, t)}
          </div>
          <div class="tg-actions">
            <select data-a="feed" title="Flux envoyé"><option value="horizontal" ${t.feed === 'horizontal' ? 'selected' : ''}>16:9</option><option value="vertical" ${t.feed === 'vertical' ? 'selected' : ''}>9:16</option></select>
            <button class="btn small" data-a="test">Tester la connexion</button>
            ${t.platform === 'twitch' ? '<button class="btn small ghost" data-a="bw" title="Twitch ?bandwidthtest=true : rien n\'est diffusé (≈ 12 s, charge CPU)">Tester le débit</button>' : ''}
            ${c.mode === 'multi_rtmp' ? '<button class="btn small ghost" data-a="copy">Copier la clé</button>' : ''}
            <button class="btn small ghost" data-a="rekey">Nouvelle clé</button>
            <button class="btn small ghost danger" data-a="del" aria-label="Supprimer">✕</button>
          </div>
          ${test}
        </div>`;
    }).join('');
    return `
      <section class="ms-card">
        <div class="ms-title"><h3>Cibles</h3><small>${c.targets.length}/8 · clés chiffrées sur ce PC, jamais exportées</small></div>
        ${rows || '<div class="empty">Aucune cible : ajoute Twitch, YouTube, Kick ou un serveur RTMP.</div>'}
        <details class="tg-add" ${c.targets.length ? '' : 'open'}>
          <summary>Ajouter une cible</summary>
          <div class="tg-form">
            <label class="field"><span>Plateforme</span><select id="nt-platform">${PLATFORMS.map(([id, n]) => `<option value="${id}">${n}</option>`).join('')}</select></label>
            <label class="field"><span>Nom</span><input type="text" id="nt-name" maxlength="40" value="Twitch"></label>
            <label class="field wide"><span>Serveur <small id="nt-ingest-hint">par défaut</small></span><input type="text" id="nt-ingest" spellcheck="false" value="rtmp://live.twitch.tv/app"></label>
            <label class="field wide"><span>Clé de stream <small>chiffrée sur ce PC, jamais affichée</small></span><input type="password" id="nt-key" autocomplete="off"></label>
            <label class="field"><span>Flux</span><select id="nt-feed"><option value="horizontal">16:9</option><option value="vertical">9:16</option></select></label>
            <button class="btn primary small" data-a="add">Ajouter</button>
          </div>
        </details>
      </section>`;
  }

  // ── Actions OBS / relais ──────────────────────────────────────────────────
  function actionsHtml(m) {
    const c = m.config;
    const relayLocal = c.mode === 'relay' && c.relay.host === 'local';
    const running = !!m.relay?.running;
    const btns = [];
    if (c.mode === 'relay' || c.mode === 'restream') btns.push('<button class="btn small primary" data-a="apply">Brancher OBS sur ce mode</button>');
    if (relayLocal) btns.push(`<button class="btn small ${running ? 'danger' : ''}" data-a="relay">${running ? 'Arrêter le relais' : 'Démarrer le relais'}</button>`);
    if (c.mode === 'relay' && !relayLocal) btns.push('<button class="btn small" data-a="vps">Générer les fichiers du VPS</button>');
    if (c.mode === 'multi_rtmp') btns.push('<button class="btn small" data-a="mr-guide">Guide obs-multi-rtmp</button>');
    if (m.service_backup) btns.push('<button class="btn small ghost" data-a="restore">Rétablir mon service OBS</button>');
    return `
      <section class="ms-card">
        <div class="ms-title"><h3>Pré-vol</h3></div>
        <div class="checks">${m.preflight.checks.map(ck).join('')}</div>
        ${btns.length ? `<div class="row start">${btns.join('')}</div>` : ''}
        <p class="hint">« Brancher OBS » remplace le serveur de diffusion d'OBS (via obs-websocket, refusé en direct) après avoir sauvegardé le tien, chiffré : « Rétablir » le remet tel quel.</p>
      </section>`;
  }

  // ── Rendu + événements ────────────────────────────────────────────────────
  async function render(body, quiet = false, poll = false) {
    if (!quiet) body.innerHTML = '<div class="skeleton tall"></div><div class="skeleton"></div>';
    try { await load(); } catch (e) {
      if (poll) return; // relevé automatique manqué : on garde l'affichage, le suivant réessaie
      body.innerHTML = `<div class="warn-line">${esc(e)} <button class="btn small" data-a="reload">Réessayer</button></div>`;
      return;
    }
    const scroll = body.scrollTop;
    const open = body.querySelector('.tg-add')?.open;
    const draft = ['nt-platform', 'nt-name', 'nt-ingest', 'nt-feed'].map((id) => [id, body.querySelector('#' + id)?.value]);
    const keyFocus = document.activeElement && body.contains(document.activeElement) && document.activeElement.matches('input');
    if (poll && keyFocus) return; // le rafraîchissement automatique n'efface jamais une saisie
    body.innerHTML = dualHtml(M.dual) + modeHtml(M) + targetsHtml(M) + actionsHtml(M);
    if (open !== undefined && body.querySelector('.tg-add')) body.querySelector('.tg-add').open = open;
    draft.forEach(([id, v]) => { const el = body.querySelector('#' + id); if (el && v != null) el.value = v; });
    body.scrollTop = quiet ? scroll : 0;
  }

  async function saveSettings(patch) {
    const c = M.config;
    const settings = Object.assign({
      mode: c.mode, relay_host: c.relay.host, vps_url: c.relay.vps_url,
      upload_mbps: c.upload_kbps ? c.upload_kbps / 1000 : null, vertical_live: c.vertical_live,
    }, patch);
    await invoke('ms_save_settings', { settings });
  }

  function wire(body) {
    body.onclick = async (e) => {
      const el = e.target.closest('[data-a],[data-mode],[data-host]');
      if (!el) return;
      const id = el.closest('.tg')?.dataset.id;
      const a = el.dataset.a;
      if (el.dataset.mode) { await busy(null, () => saveSettings({ mode: el.dataset.mode })); return render(body, true); }
      if (el.dataset.host) { await busy(null, () => saveSettings({ relay_host: el.dataset.host })); return render(body, true); }
      switch (a) {
        case 'reload': return render(body);
        case 'dual-prepare': {
          const dockMode = M?.dual?.mode === 'dock';
          if (!(await confirmBox('Préparer le 9:16 ?', 'LiveSetup écrit un profil, une collection et des overlays 1080×1920 séparés, sans fermer ton OBS. Un snapshot est pris avant : tout est annulable depuis l\'historique.' + (dockMode ? ' Puis il ajoute les overlays 9:16 comme sources dans la scène « LiveSetup · Overlays 9:16 » de ton OBS ouvert.' : ''), 'Préparer'))) return;
          await busy(el, async () => { await buildTransition(true); const r = await invoke('dual_prepare', { presetId: S.preset || '' }); toast(r.notes?.length ? r.notes[r.notes.length - 1] : `9:16 prêt : « ${r.profile_name} » (sauvegarde ${r.snapshot_id}).`, 'good'); });
          return render(body, true);
        }
        case 'dual-launch':
          return busy(el, async () => { await invoke('dual_launch', { presetId: S.preset || '' }); toast('OBS Vertical s\'ouvre. Ta sélection principale est rétablie quel que soit l\'ordre de fermeture.', 'good'); });
        case 'dual-guide':
          return busy(el, async () => { const p = await invoke('dual_guide', { presetId: S.preset || '' }); toast('Guide écrit : ' + p, 'good'); invoke('open_folder', { which: 'data' }); });
        case 'open-bin':
          return invoke('open_folder', { which: 'bin' }).catch((err) => toast(String(err), 'bad'));
        case 'restream-key': {
          const k = $('#ms-restream-key', body).value;
          if (!k.trim()) return toast('Colle ta clé Restream.', 'bad');
          await busy(el, async () => { await invoke('ms_set_restream_key', { key: k }); toast('Clé Restream chiffrée et enregistrée.', 'good'); });
          return render(body, true);
        }
        case 'add': {
          const target = { platform: $('#nt-platform', body).value, name: $('#nt-name', body).value.trim(), ingest: $('#nt-ingest', body).value.trim(), feed: $('#nt-feed', body).value, key: $('#nt-key', body).value };
          if (!target.name || !target.key.trim()) return toast('Nom et clé requis.', 'bad');
          await busy(el, async () => {
            const warn = await invoke('ms_add_target', { target });
            toast(warn ? 'Cible ajoutée — attention : ' + warn : 'Cible ajoutée, clé chiffrée.', warn ? '' : 'good');
            $('#nt-key', body).value = '';
          });
          return render(body, true);
        }
        case 'test':
          return busy(el, async () => { tests[id] = await invoke('ms_test_target', { id }); await render(body, true); });
        case 'bw':
          if (!(await confirmBox('Tester le débit Twitch ?', 'Pendant ~12 s, une mire est envoyée à Twitch avec « bandwidthtest=true » : rien n\'est diffusé sur ta chaîne. Le test valide aussi ta clé. Charge processeur pendant le test.', 'Lancer le test'))) return;
          el.textContent = 'Test en cours…';
          await busy(el, async () => { const r = await invoke('ms_bandwidth_test', { id }); toast(r.capped ? `Clé valide. Ta connexion tient au moins ${mbps(r.kbps)}.` : `Clé valide. Débit montant mesuré : ${mbps(r.kbps)} (enregistré).`, 'good'); });
          return render(body, true);
        case 'copy':
          return busy(el, async () => { await invoke('ms_copy_key', { id }); toast('Clé copiée pour 60 s : colle-la dans le dock « Multiple output ».', 'good'); });
        case 'rekey': {
          const tg = el.closest('.tg');
          if (tg.querySelector('.rekey')) return;
          tg.insertAdjacentHTML('beforeend', '<span class="key-row rekey"><input type="password" placeholder="Nouvelle clé" autocomplete="off"><button class="btn small" data-a="rekey-save">Enregistrer</button></span>');
          tg.querySelector('.rekey input').focus();
          return;
        }
        case 'rekey-save': {
          const k = el.previousElementSibling.value;
          const t = M.config.targets.find((x) => x.id === id);
          await busy(el, async () => { const w = await invoke('ms_update_target', { id, enabled: t.enabled, feed: t.feed, key: k }); toast(w ? 'Clé enregistrée — attention : ' + w : 'Clé remplacée.', w ? '' : 'good'); });
          return render(body, true);
        }
        case 'del':
          if (!(await confirmBox('Supprimer cette cible ?', 'La cible et sa clé chiffrée sont supprimées de ce PC.', 'Supprimer'))) return;
          await busy(el, () => invoke('ms_delete_target', { id }));
          return render(body, true);
        case 'apply':
          if (!(await confirmBox('Brancher OBS sur ce mode ?', 'Le serveur de diffusion d\'OBS est remplacé (refusé si tu es en direct). Ton service actuel est d\'abord sauvegardé, chiffré : « Rétablir mon service OBS » le remet tel quel.', 'Brancher'))) return;
          await busy(el, async () => { const d = await invoke('ms_apply_obs'); toast('OBS diffuse maintenant vers : ' + d, 'good'); });
          return render(body, true);
        case 'restore':
          await busy(el, async () => { const d = await invoke('ms_restore_obs'); toast('Service OBS rétabli : ' + d, 'good'); });
          return render(body, true);
        case 'relay':
          await busy(el, async () => { const on = await invoke('ms_relay', { action: M.relay?.running ? 'stop' : 'start' }); toast(on ? 'Relais démarré : lance ton stream dans OBS.' : 'Relais arrêté.', 'good'); });
          return render(body, true);
        case 'vps':
          return busy(el, async () => { const p = await invoke('ms_vps_bundle'); toast('Fichiers du VPS écrits (sans clé) : ' + p, 'good'); invoke('open_folder', { which: 'vps' }); });
        case 'mr-guide':
          return busy(el, async () => { const g = await invoke('ms_multirtmp_guide'); await navigator.clipboard.writeText(g); toast('Guide copié dans le presse-papiers (sans clé).', 'good'); });
      }
    };
    body.onchange = async (e) => {
      const el = e.target;
      const id = el.closest('.tg')?.dataset.id;
      if (el.dataset.a === 'toggle' || el.dataset.a === 'feed') {
        const t = M.config.targets.find((x) => x.id === id);
        const enabled = el.dataset.a === 'toggle' ? el.checked : t.enabled;
        const feed = el.dataset.a === 'feed' ? el.value : t.feed;
        await busy(null, () => invoke('ms_update_target', { id, enabled, feed, key: null }));
        return render(body, true);
      }
      if (el.id === 'ms-up') { await busy(null, () => saveSettings({ upload_mbps: parseFloat(String(el.value).replace(',', '.')) || null })); return render(body, true); }
      if (el.id === 'ms-vlive') { await busy(null, () => saveSettings({ vertical_live: el.checked })); return render(body, true); }
      if (el.id === 'ms-vps') {
        const v = el.value.trim();
        if (v && !/^(rtmps?|srt):\/\/[^\s/@]+/.test(v)) return toast('Adresse attendue : rtmp://mon-vps.fr:1935', 'bad');
        await busy(null, () => saveSettings({ vps_url: v }));
        return render(body, true);
      }
      if (el.id === 'nt-platform') {
        const p = PLATFORMS.find((x) => x[0] === el.value);
        $('#nt-name', body).value = p[1] === 'RTMP perso' ? '' : p[1];
        $('#nt-ingest', body).value = p[2];
        $('#nt-ingest-hint', body).textContent = p[2] ? 'par défaut' : el.value === 'kick' ? 'Kick → Paramètres → Stream URL' : 'rtmp://, rtmps:// ou srt://';
      }
    };
  }

  window.openMultistream = function () {
    openDrawer('Mode Avancé · Multistream & Dual-Preview', (body) => {
      wire(body);
      render(body);
      // Rafraîchit les badges de santé (relais) tant que le tiroir est ouvert.
      timer = setInterval(() => { if (M && M.config.mode === 'relay' && document.visibilityState === 'visible') render(body, true, true); }, 3000);
    }, { wide: true });
    drawerClose = () => { clearInterval(timer); timer = null; };
  };
})();
