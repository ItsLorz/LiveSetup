/* LiveSetup — « Guide de lancement » : 5 étapes (cible, look, son et caméra, OBS et clé, lancement).
   - Panneau latéral ouvert depuis l'en-tête, l'étape 4 ou l'écran final ; le parcours ne change pas.
   - Points « détectés » : recalculés à partir de l'état réel (clé, débit, OBS préparé), jamais
     enregistrés. Les autres se cochent quand un test réussit, ou à la main (guide_save).
   - « Tester ma config » : guide_check (lecture seule côté Rust, aucune clé ne revient ici).
   Utilise app.js ($, $$, invoke, esc, toast, confirmBox, openDrawer, goStep, S…), easy.js, live.js. */
(function () {
  'use strict';

  const STEPS = [['a', 'Cible'], ['b', 'Look'], ['c', 'Son & caméra'], ['d', 'OBS & clé'], ['e', 'Lancer']];
  const NAME = { twitch: 'Twitch', tiktok: 'TikTok', both: 'Twitch + TikTok' };
  const FIX = {
    connect_twitch: 'Ajouter ma clé Twitch', connect_tiktok: 'Ajouter ma clé TikTok', send_keys: 'Envoyer ma clé à OBS', goto_launch: 'Aller à l\'étape 4',
    test_upload: 'Tester ma connexion', install_obs: 'Installer OBS', install_vertical: 'Installer le module', install_studio: 'Télécharger LIVE Studio', pick_devices: 'Choisir mon matériel',
    unmute: 'Rétablir le micro', open_live: 'Ouvrir le Streamdeck', open_obs: 'Ouvrir OBS', start_background: 'Activer',
  };
  const mb = (k) => (k / 1000).toFixed(1).replace('.', ',') + ' Mb/s';

  let P = null, st = null, body = null, timer = 0, report = null, checking = false, testing = false, lastHtml = '';

  // ── Progression ──────────────────────────────────────────────────────────────
  async function load() {
    if (P) return;
    try { P = await invoke('guide_load'); } catch (e) { P = { step: 'a', done: [] }; }
  }
  const save = () => invoke('guide_save', { progress: P }).catch((e) => toast('Progression du guide non enregistrée : ' + e, 'bad'));
  async function setDone(id, on) {
    await load();
    if (P.done.includes(id) === on) return;
    P.done = on ? [...P.done, id] : P.done.filter((x) => x !== id);
    save();
    paint();
  }

  const ready = (id) => !!st?.resolution.checklist.some((t) => t.id === id && t.status === 'ready');
  const prepared = () => { const i = S.status?.installed_preset; return !!i && /-vertical$/.test(i) === (S.dest === 'tiktok'); };
  /** Points d'une étape. `auto` défini : déduit de l'état réel, non modifiable à la main. */
  function items(step) {
    const d = S.dest, b = S.cfg.branding, tw = d !== 'tiktok', tk = d !== 'twitch';
    const all = {
      a: [
        { id: 'a-dest', label: `Cible choisie : ${NAME[d]}`, auto: !!S.cfg.destination },
        { id: 'a-upload', label: st?.upload_kbps ? `Débit d'envoi connu : ${mb(st.upload_kbps)}` : 'Débit d\'envoi testé', auto: !!st?.upload_kbps },
      ],
      b: [
        { id: 'b-pseudo', label: 'Pseudo renseigné', auto: !!b.pseudo.trim() && b.pseudo.trim() !== 'MonPseudo' },
        { id: 'b-look', label: 'Look et couleurs vérifiés' },
        tk && { id: 'b-safe', label: 'Zones de sécurité TikTok vérifiées' },
        { id: 'b-alert', label: 'Alerte de test vue' },
        b.countdown_minutes > 0 && { id: 'b-countdown', label: 'Compte à rebours testé' },
      ],
      c: [
        { id: 'c-mic', label: 'Micro testé : on t\'entend bien' },
        { id: 'c-game', label: 'Sortie du son du jeu vérifiée' },
        { id: 'c-headset', label: 'Casque choisi' },
        { id: 'c-cam', label: 'Webcam testée (ou pas de webcam)' },
      ],
      d: [
        tw && { id: 'd-key-twitch', label: 'Clé Twitch enregistrée', auto: ready('twitch') },
        tk && { id: 'd-key-tiktok', label: S.cfg.tiktok_studio ? 'TikTok LIVE Studio installé' : 'Clé TikTok enregistrée', auto: ready('tiktok') },
        { id: 'd-prepared', label: `OBS préparé pour ${NAME[d]}`, auto: prepared() },
      ],
      e: [
        { id: 'e-check', label: '« Tester ma config » sans point bloquant' },
        { id: 'e-live', label: 'Premier live lancé' },
      ],
    };
    return all[step].filter(Boolean);
  }
  const isDone = (it) => (it.auto !== undefined ? it.auto : P.done.includes(it.id));
  function count(step) {
    const list = step ? items(step) : STEPS.flatMap(([s]) => items(s));
    return [list.filter(isDone).length, list.length];
  }

  // ── Rendu ────────────────────────────────────────────────────────────────────
  const btn = (g, label, cls = '', v = '') => `<button type="button" class="btn small ${cls}" data-g="${g}"${v ? ` data-v="${v}"` : ''}>${label}</button>`;
  const fold = (id, title, html) => `<details class="g-fold" data-d="${id}"><summary>${title}</summary><div>${html}</div></details>`;

  function stepA() {
    const d = S.dest, r = st?.resolution, need = r?.upload_needed_kbps ?? 0, up = st?.upload_kbps;
    const card = (id, viz, sub) => `<button type="button" class="g-dest${d === id ? ' on' : ''}" role="radio" aria-checked="${d === id}" data-g="dest" data-v="${id}"><span class="dest-viz">${viz}</span><b>${NAME[id]}</b><small>${sub}</small></button>`;
    const h = '<i class="scr h"></i>', v = '<i class="scr v"></i>';
    const gpu = S.det?.gpus?.[0]?.name;
    const light = r ? { green: ['ok', 'Ton PC et ta connexion suivent.'], orange: ['warn', 'Possible, avec peu de marge.'], red: ['fail', 'Trop juste pour l\'instant : prends une seule plateforme.'] }[r.light] : null;
    return `<p>Commence par une seule plateforme si c'est ton premier live. Tu pourras ajouter l'autre plus tard.</p>
      <div class="g-dests" role="radiogroup" aria-label="Cible">${card('twitch', h, 'Écran large 16:9')}${card('tiktok', v, 'Téléphone 9:16')}${card('both', h + v, 'Deux vidéos à la fois')}</div>
      <div class="g-two">
        <div class="g-box"><b>Ta connexion (envoi)</b>
          <p>C'est la vitesse à laquelle ton PC <em>envoie</em> la vidéo. Deux plateformes = deux vidéos à envoyer.</p>
          <div class="bar ${up && need > up ? 'fail' : up && need > up * 0.75 ? 'warn' : ''}"><i style="width:${up ? Math.min(100, Math.round((need / up) * 100)) : 0}%"></i></div>
          <small>${need ? `Il te faut environ ${mb(need)}` : 'Calcul en cours…'}${up ? ` · tu as ${mb(up)}` : ' · jamais testé'}</small>
          ${testing ? '<small>Test en cours (≈ 5 s), rien n\'est diffusé…</small>' : btn('upload', up ? 'Refaire le test' : 'Tester ma connexion (5 s)', up ? 'ghost' : 'primary')}</div>
        <div class="g-box"><b>Ta carte graphique</b>
          <p>Elle affiche ton jeu <em>et</em> fabrique la vidéo. Une vidéo : presque invisible en jeu. Deux : elle travaille plus.</p>
          <small>${gpu ? esc(gpu) + ' · ' : ''}${d === 'both' ? '2 vidéos à fabriquer' : '1 vidéo à fabriquer'}</small></div>
      </div>
      ${light ? `<div class="alert ${light[0]}">${CHECK_ICONS[light[0]]}<div><b>${light[1]}</b>${r.reasons.length ? `<ul class="g-why">${r.reasons.map((x) => `<li>${esc(x)}</li>`).join('')}</ul>` : ''}</div></div>` : ''}
      ${d !== 'twitch' ? `<div class="alert info">${CHECK_ICONS.info}<div><b>${S.cfg.tiktok_studio ? 'TikTok passera par TikTok LIVE Studio, sans clé.' : 'TikTok ne donne pas une clé de stream à tout le monde.'}</b><span>${S.cfg.tiktok_studio ? 'LiveSetup y envoie ton image. TikTok décide quels comptes peuvent passer en live.' : 'Pas de clé, ou marre de la recopier ? Clique sur « Passer sans clé » à l\'étape 1.'}</span></div></div>` : ''}`;
  }

  function stepB() {
    const b = S.cfg.branding, th = S.themes.find((t) => t.id === b.theme), live = S.status?.obs_running && prepared();
    const inObs = (k) => (live ? btn('obs', 'Dans OBS', 'ghost', k) : '');
    return `<p>Ton look actuel : <b>${esc(th?.name ?? b.theme)}</b>, pseudo <b>${esc(b.pseudo || 'à renseigner')}</b>.
        <span class="g-sw" aria-hidden="true">${[b.accent, b.accent2, b.background].map((c) => `<i style="background:${esc(c)}"></i>`).join('')}</span></p>
      <div class="g-line"><span><b>Pseudo et couleurs</b><small>L'aperçu montre exactement ce qu'OBS affichera.</small></span>${btn('look', 'Ouvrir mon look')}</div>
      ${S.dest !== 'twitch' ? `<div class="g-line"><span class="g-phone" aria-hidden="true"><i class="t"></i><i class="r"></i><i class="b"></i></span>
        <span><b>Zones de sécurité TikTok</b><small>TikTok pose ses boutons en haut, à droite et en bas. Rien d'important ne doit se trouver dessous.</small></span><span class="g-acts">${btn('safe', 'Les voir')}${inObs('safe')}</span></div>` : ''}
      <div class="g-line"><span><b>Alerte de test</b><small>Un faux sub s'affiche, personne d'autre ne le voit.</small></span><span class="g-acts">${btn('alert', 'Dans l\'aperçu')}${inObs('alert')}</span></div>
      ${b.countdown_minutes > 0 ? `<div class="g-line"><span><b>Compte à rebours</b><small>${b.countdown_minutes} min avant le live. L'aperçu le relance sur 10 secondes.</small></span><span class="g-acts">${btn('countdown', 'Dans l\'aperçu')}${inObs('countdown')}</span></div>` : ''}
      ${live ? '<p class="mini">« Dans OBS » : hors live de préférence, car tes viewers verraient le test. Le compte à rebours s\'affiche sur la scène « Starting Soon ».</p>' : ''}`;
  }

  function stepC() {
    return `<p>Rien n'est enregistré ni diffusé pendant ces tests.</p>
      <div class="g-line"><span><b>Micro</b><small>Parle comme en live : la barre doit monter dans le vert. Dans OBS, LiveSetup retire le bruit de fond et égalise ta voix ; si tu parles trop bas, le filtre peut te couper.</small></span>${btn('mic', 'Tester micro et webcam', 'primary')}</div>
      <div class="g-line"><span><b>Son du jeu</b><small>Choisis la sortie où tu entends ton jeu. Dans OBS, la barre « jeu » du Mixeur audio doit bouger quand il fait du bruit.</small></span>${btn('hw', 'Choisir la sortie')}</div>
      <div class="g-line"><span><b>Retour casque</b><small>Porte un casque : sinon ton micro reprend le son du jeu (écho).</small></span>${btn('hw', 'Choisir mon casque', '', 'headset')}</div>
      ${fold('monitor', 'M\'entendre dans mon casque', '<p>LiveSetup ne te renvoie pas ta voix, pour éviter l\'écho. Pour un essai : OBS → Mixeur audio → ⚙ → « Propriétés audio avancées » → ligne du micro → « Monitoring seulement ». Remets « Monitoring désactivé » ensuite, sinon tes viewers ne t\'entendront pas.</p>')}
      <div class="g-line"><span><b>Webcam</b><small>Image noire dans OBS ? Une autre application (Discord, navigateur) l'utilise : ferme-la.</small></span></div>`;
  }

  function stepD() {
    const d = S.dest, col = (t, list) => `<div class="g-box"><b>${t}</b><ul class="g-ticks">${list.filter(Boolean).map((x) => `<li>${x}</li>`).join('')}</ul></div>`;
    const you = [];
    if (d !== 'tiktok') you.push('Copier ta <b>clé Twitch</b> et la coller à l\'étape 4 (une seule fois)');
    if (d !== 'twitch' && !S.cfg.tiktok_studio) you.push('Cliquer sur les 2 boutons « Copier » de TikTok avant <b>chaque</b> live : LiveSetup reconnaît la clé');
    if (d !== 'twitch' && S.cfg.tiktok_studio) you.push('Dans <b>TikTok LIVE Studio</b> : ajouter l\'image d\'OBS (une fois), puis « Passer en LIVE »');
    const enc = S.det?.encoders?.[0];
    return `<div class="g-two">
        ${col('LiveSetup le fait seul', ['Sauvegarde de ton OBS actuel', 'Profil et scènes à part, sans toucher aux tiens', enc && enc !== 'x264' ? `Vidéo encodée par ta carte graphique (${esc(ENCODERS[enc] ?? enc)})` : 'Qualité réglée pour ton PC', 'Débit adapté à ta connexion', d === 'both' && 'Scènes verticales créées et reliées aux autres', d === 'tiktok' && S.cfg.tiktok_studio ? 'Envoi de ton image à TikTok LIVE Studio' : 'Envoi de ta clé à OBS', 'Retour arrière en 1 clic'])}
        ${col('Toi, en 10 secondes', you)}
      </div>
      <div class="alert warn">${CHECK_ICONS.warn}<div><b>Ta clé est un mot de passe.</b><span>Ne la montre jamais en live. Ici, elle est chiffrée sur ce PC et n'est plus jamais affichée.</span></div></div>
      ${d !== 'twitch' && S.cfg.tiktok_studio ? fold('studio', 'Dans TikTok LIVE Studio : les 3 clics', Easy.studioGuide()) : ''}
      ${d === 'both' ? fold('dock', 'Voir l\'image TikTok dans OBS (facultatif)', '<p>OBS → menu <b>Docks</b> → coche <b>Vertical</b>, puis glisse le panneau à droite de l\'aperçu. Le live marche aussi sans lui.</p>') : ''}
      <div class="row start">${btn('launch', prepared() ? 'Ouvrir l\'étape 4' : 'Aller coller ma clé et lancer', 'primary')}</div>`;
  }

  function stepE() {
    const both = S.dest === 'both', can = !!st?.can_rollback;
    const list = report ? report.checks.map((c) => `<div class="alert ${c.level}">${CHECK_ICONS[c.level]}<div><b>${esc(c.title)}</b>${c.detail ? `<span>${esc(c.detail)}</span>` : ''}${c.action && FIX[c.action] ? btn('fix', FIX[c.action], '', c.action) : ''}</div></div>`).join('') : '';
    const fails = report ? report.checks.filter((c) => c.level === 'fail').length : 0;
    const warns = report ? report.checks.filter((c) => c.level === 'warn').length : 0;
    const verdict = !report ? '' : report.ready && !warns ? '<b class="g-ok">Tout est prêt : tu peux lancer.</b>' : report.ready ? `<b class="g-mid">Rien ne bloque, mais regarde ${warns > 1 ? `ces ${warns} points` : 'ce point'} avant de lancer.</b>` : fails ? `<b class="g-ko">${fails} point${fails > 1 ? 's' : ''} à régler avant de lancer.</b>` : '<b class="g-mid">Rien de bloquant, mais OBS n\'a pas pu être vérifié en entier.</b>';
    return `<div class="g-box"><b>Avant chaque live</b>
        <p>LiveSetup regarde OBS, ta clé, ton micro, tes scènes et ta connexion. Rien n'est modifié ni diffusé.</p>
        <div class="row start">${checking ? '<button type="button" class="btn small primary" disabled>Vérification…</button>' : btn('check', report ? 'Tester à nouveau' : 'Tester ma config', 'primary')}${verdict}</div>
        <div class="g-checks" aria-live="polite">${list}</div></div>
      <div class="g-line"><span><b>Lancer</b><small>${S.dest === 'tiktok' && S.cfg.tiktok_studio ? 'LiveSetup envoie ton image à TikTok LIVE Studio. Là-bas, clique sur « Passer en LIVE ».' : both ? `Clique sur « Passer en direct »${S.cfg.tiktok_studio ? ' pour Twitch, puis sur « Passer en LIVE » dans TikTok LIVE Studio' : ' : Twitch et TikTok partent ensemble'}.` : 'LiveSetup ouvre OBS et vérifie tout. Regarde ensuite ton live sur ton téléphone.'}</small></span><button type="button" class="btn small primary" data-golive>Lancer mon live</button></div>
      <h4>En cas de problème</h4>
      ${fold('drops', 'Le live saccade ou perd des images (dropped frames)', `<p>Le voyant du <b>Streamdeck</b> dit d'où ça vient :</p><ul><li><b>Connexion</b> : branche un câble réseau, coupe les téléchargements, puis refais le test. LiveSetup baisse la qualité si besoin (appliqué au prochain « Préparer et lancer »).</li><li><b>Carte graphique ou processeur</b> : limite les images par seconde de ton jeu, baisse ses réglages, ferme ce qui tourne à côté.</li></ul><div class="row start">${btn('live', 'Ouvrir le Streamdeck')}${btn('upload', 'Retester ma connexion', 'ghost')}</div>`)}
      ${fold('cut', 'Une plateforme se coupe', `<ul><li><b>Twitch</b> : ne touche à rien, OBS se reconnecte tout seul. Après une minute, arrête puis relance le live.</li>${S.dest !== 'twitch' ? (S.cfg.tiktok_studio ? '<li><b>TikTok</b> : relance-le dans TikTok LIVE Studio. Si l\'image est figée, rouvre-le depuis le Streamdeck.</li>' : `<li><b>TikTok</b> : ${both ? 'Streamdeck → « Relancer TikTok ». Twitch continue pendant ce temps' : 'relance le live'}. Si TikTok refuse, sa clé a expiré : prends-en une nouvelle dans TikTok LIVE Producer.</li>`) : ''}</ul>${S.dest !== 'twitch' && !S.cfg.tiktok_studio ? `<div class="row start">${btn('fix', 'Changer ma clé TikTok', '', 'connect_tiktok')}</div>` : ''}`)}
      ${fold('black', 'Image noire ou pas de son dans OBS', `<ul><li><b>Webcam noire</b> : ferme l'application qui l'utilise, puis double-clique sur « Webcam » dans OBS.</li><li><b>Mauvais écran</b> : choisis l'écran à capturer à l'étape 3, puis relance « Préparer et lancer ».</li><li><b>Pas de voix</b> : vérifie que le micro n'est pas coupé dans le Streamdeck.</li></ul>`)}
      <div class="g-line"><span><b>Tout remettre comme avant</b><small>${can ? 'OBS retrouve ta configuration d\'avant LiveSetup. L\'état actuel est lui aussi sauvegardé.' : 'Aucun lancement à annuler. Tes autres sauvegardes sont dans l\'Historique.'}</small></span>${can ? btn('rollback', 'Restaurer l\'ancienne config', 'danger') : btn('history', 'Voir l\'Historique', 'ghost')}</div>`;
  }

  const VIEW = {
    a: ['Choisir ta cible', stepA], b: ['Vérifier ton look et tes overlays', stepB], c: ['Tester le son et la caméra', stepC],
    d: ['Configurer OBS et coller ta clé', stepD], e: ['Lancer et dépanner', stepE],
  };

  function html() {
    const i = STEPS.findIndex(([s]) => s === P.step), [title, render] = VIEW[P.step], [ok, all] = count();
    return `<div class="guide">
      <div class="g-top"><div class="bar" role="progressbar" aria-label="Progression du guide" aria-valuemin="0" aria-valuemax="${all}" aria-valuenow="${ok}"><i style="width:${Math.round((ok / all) * 100)}%"></i></div><small>${ok} sur ${all}</small></div>
      <div class="g-nav" role="tablist" aria-label="Étapes du guide">${STEPS.map(([s, l]) => { const [a, b] = count(s); return `<button type="button" role="tab" aria-selected="${s === P.step}" class="${s === P.step ? 'on' : ''}${a === b ? ' done' : ''}" data-g="step" data-v="${s}"><i>${a === b ? '✓' : s.toUpperCase()}</i><span>${l}</span></button>`; }).join('')}</div>
      <h3>${title}</h3>
      ${render()}
      <div class="g-items">${items(P.step).map((it) => {
        const on = isDone(it);
        return it.auto !== undefined
          ? `<div class="g-item${on ? ' on' : ''}"><i aria-hidden="true"></i><span>${esc(it.label)}</span><small>${on ? 'détecté' : 'pas encore'}</small></div>`
          : `<button type="button" class="g-item${on ? ' on' : ''}" role="checkbox" aria-checked="${on}" data-g="tick" data-v="${it.id}"><i aria-hidden="true"></i><span>${esc(it.label)}</span></button>`;
      }).join('')}</div>
      <div class="g-foot"><button type="button" class="link discreet" data-g="reset">Réinitialiser le guide</button><span class="row">
        ${i > 0 ? btn('step', 'Précédent', 'ghost', STEPS[i - 1][0]) : ''}${i < STEPS.length - 1 ? btn('step', 'Suivant', 'primary', STEPS[i + 1][0]) : btn('close', 'Fermer', 'primary')}</span></div>
    </div>`;
  }

  function paint() {
    if (!P || !S.cfg || !S.preset) return;
    const [ok, all] = count();
    $('#btn-guide em').textContent = `${ok}/${all}`;
    if (!body) return;
    const h = html();
    if (h === lastHtml) return;
    lastHtml = h;
    // Réaffichage discret : volets ouverts, position et focus conservés.
    const open = $$('details[open]', body).map((x) => x.dataset.d), top = body.scrollTop, f = document.activeElement;
    const key = body.contains(f) && f.dataset.g ? `[data-g="${f.dataset.g}"]${f.dataset.v ? `[data-v="${f.dataset.v}"]` : ''}` : '';
    body.innerHTML = h;
    open.forEach((d) => { const x = $(`details[data-d="${d}"]`, body); if (x) x.open = true; });
    body.scrollTop = top;
    if (key) $(key, body)?.focus({ preventScroll: true });
  }

  let seq = 0;
  async function refresh() {
    if (!S.preset || S.busy) return;
    const n = ++seq;
    try {
      const s = await invoke('easy_state', { destination: S.dest, presetId: S.preset });
      if (n === seq) st = s;
    } catch (e) { /* garde le dernier état connu */ }
    paint();
  }

  // ── Actions ──────────────────────────────────────────────────────────────────
  // Va à une étape du parcours, y compris depuis l'écran final (où l'étape 4 reste mémorisée).
  async function go(n) {
    closeDrawer();
    const shown = $$('.view.on').some((v) => v.dataset.view === String(S.step));
    await goStep(n, !shown);
  }
  async function preview(act) {
    if (act === 'safe') { S.pvFmt = 'vertical'; $('#opt-safe').checked = true; }
    const there = S.step === 2 && $('.view.on')?.dataset.view === '2';
    await go(2);
    if (there && act === 'safe') renderPreview();
    if (act === 'alert' || act === 'countdown') {
      if (!there) await sleep(1200); // l'aperçu se charge
      $(`#pv-actions [data-act="${act}"]`).click();
    }
    setDone('b-' + act, true);
  }
  async function inObs(k) {
    const [method, args] = k === 'alert' ? ['triggerAlert', [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]]] : k === 'safe' ? ['setSafeZones', [true]] : ['setCountdown', [10]];
    await invoke('obs_overlay', { method, args });
    if (k === 'safe') {
      // Un repère de contrôle ne doit pas rester à l'antenne : il s'efface tout seul.
      setTimeout(() => invoke('obs_overlay', { method: 'setSafeZones', args: [false] }).catch(() => toast('Les zones sont peut-être encore affichées : relance la scène dans OBS.', 'bad')), 10000);
    }
    toast(k === 'safe' ? 'Zones affichées 10 s sur les écrans plein cadre d\'OBS.' : 'Envoyé : regarde OBS.', 'good');
    setDone('b-' + k, true);
  }
  async function check() {
    if (checking) return;
    checking = true;
    paint();
    try {
      await refresh();
      report = await invoke('guide_check', { destination: S.dest, needKbps: st?.resolution.upload_needed_kbps ?? 0 });
      setDone('e-check', report.ready);
    } finally { checking = false; paint(); }
  }
  async function upload() {
    if (testing) return;
    testing = true;
    paint();
    try { if (!(await Net.run())) toast('Le test n\'a pas abouti : réessaie, ou indique ton débit à l\'étape 4.', 'bad'); }
    finally { testing = false; await refresh(); }
  }
  async function fix(act) {
    switch (act) {
      case 'connect_twitch': case 'connect_tiktok': await go(4); return Easy.doAction(act);
      case 'goto_launch': return go(4);
      case 'pick_devices': return go(3);
      case 'install_vertical': closeDrawer(); return Easy.openRepair();
      case 'install_studio': return invoke('easy_open_help', { which: 'tiktok-studio' });
      case 'install_obs': return invoke('easy_open_help', { which: 'obs' });
      case 'open_live': return Live.open();
      case 'test_upload': await upload(); return check();
      case 'send_keys': {
        const r = await invoke('easy_apply_keys', { destination: S.dest });
        const bad = [r.twitch, r.tiktok].find((x) => x && x !== 'ok' && x !== 'studio');
        toast(!bad ? 'Clé envoyée à OBS.' : bad === 'missing' ? 'Il manque une clé : étape 4.' : bad === 'manual' ? 'Colle la clé TikTok dans OBS : menu Docks → « Vertical » → ⚙.' : bad, bad ? 'bad' : 'good');
        return check();
      }
      case 'unmute': toast((await invoke('live_toggle_mute')) ? 'Micro coupé.' : 'Micro rétabli.', 'good'); return check();
      case 'open_obs': await invoke('guide_open_obs'); toast('OBS s\'ouvre : attends qu\'il soit affiché, puis teste à nouveau.', 'good'); return refreshStatus();
      case 'start_background': await invoke('daemon', { action: 'start' }); await sleep(600); await refreshStatus(); return check();
    }
  }
  async function act(g, v) {
    switch (g) {
      case 'step': P.step = v; save(); paint(); body.scrollTop = 0; return;
      case 'tick': return setDone(v, !P.done.includes(v));
      case 'close': return closeDrawer();
      case 'dest': await Easy.setDest(v); report = null; await setDone('e-check', false); return refresh();
      case 'upload': return upload();
      case 'look': case 'safe': case 'alert': case 'countdown': return preview(g);
      case 'obs': return inObs(v);
      case 'mic': await go(3); if (!Easy.mediaOn()) Easy.testMedia(); return;
      case 'hw': await go(3); if (v === 'headset') $('.dev-more').open = true; return;
      case 'launch': return go(4);
      case 'check': return check();
      case 'fix': return fix(v);
      case 'live': return Live.open();
      case 'history': return $('#btn-history').click();
      case 'rollback': return Easy.rollback();
      case 'reset':
        if (!(await confirmBox('Réinitialiser le guide ?', 'Les cases cochées à la main sont effacées. Tes clés, ton look et OBS ne changent pas.', 'Réinitialiser'))) return;
        P = await invoke('guide_reset');
        report = null;
        return paint();
    }
  }

  async function open(step) {
    if (S.busy) return toast('LiveSetup prépare OBS : le guide s\'ouvre juste après.');
    if (!S.preset) return toast('Installe d\'abord OBS Studio, puis clique sur « C\'est fait, vérifier ».');
    await load();
    if (typeof step === 'string' && VIEW[step]) P.step = step;
    openDrawer('Guide de lancement', (b) => {
      body = b;
      lastHtml = '';
      body.onclick = async (e) => {
        const t = e.target.closest('[data-g]');
        if (!t) return;
        try { await act(t.dataset.g, t.dataset.v); } catch (err) { toast(String(err), 'bad'); }
      };
      paint();
      refresh();
      timer = setInterval(() => { if (document.visibilityState === 'visible') refresh(); }, 4000);
    }, { wide: true });
    drawerClose = () => { clearInterval(timer); body = null; };
  }

  document.addEventListener('click', (e) => {
    const b = e.target.closest('[data-guide]');
    if (b) open(b.dataset.guide);
  });

  window.Guide = {
    open,
    /** Test réussi ailleurs dans l'app (micro, webcam, live) : coche le point correspondant. */
    mark: (id) => setDone(id, true),
    /** Appelé quand l'état de l'app change (statut, destination). */
    sync: async () => { await load(); if (!st) await refresh(); else paint(); },
  };
})();
