/* LiveSetup — « Lancer mon live » : un seul écran, du clic jusqu'au direct.
   LiveSetup ouvre OBS, affiche l'écran d'attente, branche Twitch et TikTok, vérifie micro et caméra.
   Il ne reste qu'un bouton : « Passer en direct ». Rien n'est diffusé avant ce clic.
   Une fois en direct, la fenêtre laisse la place au Streamdeck.
   Contient aussi la reprise de la clé TikTok sans rien coller (easy.js s'en sert à l'étape « Comptes »).
   Utilise les utilitaires d'app.js ($, invoke, esc, toast, S, Easy…) et Live (live.js). */
(function () {
  'use strict';

  // ── Clé TikTok : reconnue dès qu'elle est copiée sur la page de TikTok ──
  const TtKey = window.TtKey = (() => {
    let waiting = false, got = {}, paintNow = null, fresh = false;
    const row = (k, label) => `<li class="${got[k] ? 'ok' : 'cur'}"><span class="st"></span><span>${label}</span></li>`;
    const html = () => (waiting
      ? `<ol class="steps kw-steps" aria-live="polite">${row('server', 'Copie l\'<b>URL du serveur</b>')}${row('key', 'Copie la <b>clé de stream</b>')}</ol>
         <p class="mini">Sur la page TikTok : « Go LIVE », un titre, puis les deux boutons « Copier ». Ne colle rien : LiveSetup reconnaît la clé et revient tout seul.</p>
         <span class="row start"><button type="button" class="btn small ghost" data-kw="again">Rouvrir la page</button><button type="button" class="link" data-kw="stop">Annuler</button></span>`
      : `<button type="button" class="btn primary" data-kw="start">Récupérer ma clé sur TikTok</button>
         <p class="mini">Deux clics sur « Copier » dans la page de TikTok, rien à coller.</p>`);
    // Renvoie true quand la clé est enregistrée. `box` est redessiné à chaque copie reconnue.
    async function run(box) {
      waiting = true;
      got = {};
      paintNow = () => { if (box.isConnected) box.innerHTML = html(); };
      paintNow();
      const off = await T.event.listen('tiktok-key', (e) => { got[e.payload] = true; if (paintNow) paintNow(); }).catch(() => null);
      let ok = false;
      try { ok = await invoke('tiktok_key_wait'); } catch (err) { toast(String(err), 'bad'); }
      if (off) off();
      waiting = false;
      if (ok) fresh = true;
      else if (paintNow) paintNow();
      return ok;
    }
    const stop = () => { if (waiting) invoke('tiktok_key_cancel').catch(() => {}); };
    /** Clé enregistrée depuis l'ouverture de LiveSetup, et pas encore utilisée pour un live. */
    return { html, run, stop, get fresh() { return fresh; }, set fresh(v) { fresh = v; } };
  })();

  // ── L'écran « Lancer mon live » ──
  const box = document.createElement('div');
  box.className = 'modal gl';
  box.hidden = true;
  box.innerHTML = '<div class="modal-card panel gl-card" role="dialog" aria-modal="true" aria-labelledby="gl-title"><button type="button" class="icon-btn gl-x" data-gl="close" aria-label="Fermer">✕</button><div class="gl-body"></div></div>';
  document.body.append(box);
  const body = $('.gl-body', box);
  const NAME = { twitch: 'Twitch', tiktok: 'TikTok', both: 'Twitch et TikTok' };
  const DONE_ONCE = 'livesetup.studio-image'; // image d'OBS déjà ajoutée une fois dans LIVE Studio

  let run = 0, steps = [], at = 0, live = null, busy = false;
  const viaStudio = () => Easy.byStudio();
  const onlyStudio = () => viaStudio() && S.dest === 'tiktok';

  function head(title, sub) { return `<h2 id="gl-title">${title}</h2><p class="gl-sub">${sub}</p>`; }
  const list = () => `<ol class="steps gl-steps">${steps.map(([, l], i) => `<li class="${i < at ? 'ok' : i === at ? 'cur' : ''}"><span class="st"></span><span>${l}</span></li>`).join('')}</ol>`;
  function show(html, state) {
    box.dataset.state = state;
    body.innerHTML = html;
    if (!CALM.matches) body.animate([{ opacity: 0, transform: 'translateY(10px)' }, { opacity: 1, transform: 'none' }], { duration: 320, easing: EASE });
    $('[data-main]', body)?.focus();
  }
  const working = () => { box.dataset.state = 'work'; body.innerHTML = head('On prépare ton live', `Sur ${NAME[S.dest]}. Rien n'est diffusé pour l'instant.`) + list(); };

  function failed(title, why, buttons) {
    show(`${head(title, esc(why))}<div class="gl-acts">${buttons.map(([id, label], i) => `<button type="button" class="btn ${i ? 'ghost' : 'primary'}" data-gl="${id}"${i ? '' : ' data-main'}>${label}</button>`).join('')}</div>`, 'ask');
  }

  // Attend une réponse de l'utilisateur au milieu de la préparation.
  let answer = null;
  const ask = () => new Promise((r) => { answer = r; });

  async function open() {
    if (preparedFor() !== S.dest) return Home.launch(); // OBS d'abord réglé pour cette plateforme
    if (S.busy) return toast('OBS est en cours de préparation : un instant.');
    const me = ++run;
    const gone = () => me !== run;
    const dest = S.dest, tw = dest !== 'tiktok', tk = dest !== 'twitch', studio = viaStudio();
    steps = [['obs', S.status?.obs_running ? 'OBS sur ta configuration' : 'J\'ouvre OBS sur ta configuration']];
    if (tw || (tk && !studio)) steps.push(['keys', tw && tk && !studio ? 'Je branche Twitch et TikTok' : `Je branche ${tw ? 'Twitch' : 'TikTok'}`]);
    steps.push(['check', 'Je vérifie ton micro et ta caméra']);
    at = 0;
    live = null;
    problems = [];
    onTiktok = false;
    box.hidden = false;
    $('.app').inert = true;
    // La clé de TikTok change à chaque live : c'est la seule chose à refaire, elle passe en premier.
    if (tk && !studio && !TtKey.fresh) {
      const state = await invoke('live_state').catch(() => null);
      if (gone()) return;
      if (!state?.streaming) {
        const saved = S.easy?.resolution.checklist.some((t) => t.id === 'tiktok' && t.status === 'ready');
        show(`${head('Ta clé TikTok de ce live', 'TikTok en donne une nouvelle à chaque live.')}<div class="gl-key">${TtKey.html()}</div>
          <div class="gl-more">${saved ? '<button type="button" class="link" data-gl="keep">Garder ma dernière clé</button>' : ''}<button type="button" class="link" data-gl="to-studio">Ne plus jamais avoir de clé à copier</button></div>`, 'ask');
        const what = await ask();
        if (gone()) return;
        if (what === 'studio') { await Easy.setWay('studio'); if (!gone()) open(); return; }
      }
    }
    working();
    try {
      const r = await invoke('golive_prepare');
      if (gone()) return;
      if (r.streaming) return onAir(me);
      for (at = 1; at < steps.length; at++) {
        working();
        const k = steps[at][0];
        if (k === 'keys') {
          // Clé relue chez Twitch : elle a pu y être changée. Sans réponse, la dernière connue sert.
          if (tw && Twitch.linked()) await invoke('twitch_key').catch(() => {});
          // Multistream (Mode Avancé) : OBS diffuse vers le relais, les clés sont gérées là-bas.
          const o = await invoke('easy_apply_keys', { destination: dest, auto: true }).catch((e) => { if (/Mode Avancé/.test(e)) return { twitch: 'ok', tiktok: 'ok' }; throw e; });
          if (gone()) return;
          if (tw && o.twitch !== 'ok') return failed('Il manque ta clé Twitch', o.twitch === 'missing' ? 'Connecte ton compte une seule fois : LiveSetup la récupère pour toi.' : o.twitch, [['key-twitch', 'Connecter Twitch']]);
          if (tk && !studio && o.tiktok !== 'ok') return failed('OBS n\'a pas reçu ta clé TikTok', o.tiktok === 'missing' ? 'Récupère-la sur la page de TikTok, puis reviens ici.' : o.tiktok === 'manual' ? 'OBS n\'est pas encore préparé pour cette clé.' : o.tiktok, o.tiktok === 'manual' ? [['launch', 'Préparer mon OBS']] : [['retry', 'Réessayer']]);
        }
        if (k === 'check') {
          const rep = Help.check().catch(() => null); // en plus : connexion, scènes, webcam débranchée…
          live = await invoke('live_state');
          problems = ((await rep)?.checks ?? []).filter((c) => (c.level === 'warn' || c.level === 'fail') && !['mic', 'running', 'live', 'ws_open'].includes(c.id));
        }
        if (gone()) return;
      }
      working();
      await sleep(CALM.matches ? 0 : 260); // la dernière coche se voit
      if (!gone()) ready();
    } catch (err) {
      if (gone()) return;
      failed('Il manque une petite chose', String(err), [['retry', 'Réessayer'], ['launch', 'Préparer mon OBS']]);
    }
  }

  // ── Tout est prêt ──
  let problems = []; // points repérés par la vérification complète, chacun avec son bouton
  const fixes = () => (problems.length ? `<div class="gl-fix">${problems.map(Help.line).join('')}</div>` : '');
  function title() {
    const c = Home.channel;
    return c ? `<p class="gl-chan"><span><b>${esc(c.title || 'Pas encore de titre')}</b><small>${esc(c.category.name || 'Aucune catégorie')}</small></span><button type="button" class="btn small" data-gl="title">Modifier</button></p>` : '';
  }
  const mark = (ok, label, fix) => `<li class="${ok ? 'ok' : 'warn'}">${CHECK_ICONS[ok ? 'ok' : 'warn']}<span>${label}</span>${fix || ''}</li>`;
  // Webcam choisie puis débranchée : OBS la croit active, mais l'image est noire.
  const camLost = () => { const id = S.cfg.devices.webcam_device_id; return !!id && !!S.det && !camFound(S.det.webcams ?? [], id); };
  function checks() {
    const l = live || {};
    return `<ul class="gl-checks">
      ${mark(l.mic && !l.mic_muted, !l.mic ? 'Aucun micro dans OBS' : l.mic_muted ? 'Ton micro est coupé' : 'Micro activé', l.mic && l.mic_muted ? '<button type="button" class="btn small" data-gl="mic">Activer</button>' : '')}
      ${typeof l.webcam === 'boolean' && camLost() ? mark(false, 'Ta webcam n\'est pas branchée') : typeof l.webcam === 'boolean' ? mark(l.webcam, l.webcam ? 'Caméra activée' : 'Ta caméra est coupée', l.webcam ? '' : '<button type="button" class="btn small" data-gl="cam">Activer</button>') : ''}
      ${S.dest !== 'tiktok' && twitchChannel() ? mark(true, `Chat de ${esc(twitchChannel())} branché`) : ''}
    </ul>`;
  }
  const forget = () => { try { localStorage.removeItem(DONE_ONCE); } catch { /* sans effet */ } };
  const known = () => { try { return localStorage.getItem(DONE_ONCE) === '1'; } catch { return false; } };

  function ready() {
    if (onlyStudio()) return tiktok();
    const both = viaStudio() && Easy.access() !== 'non';
    show(`${head(problems.length ? 'Presque prêt' : 'Tout est prêt', `Regarde ton image dans OBS, puis lance. Tes viewers verront d'abord ton écran d'attente${S.dest === 'both' && !viaStudio() ? ', sur Twitch et TikTok' : ''}.`)}${title()}${checks()}${fixes()}
      <button type="button" class="gl-go" data-gl="go" data-main><i></i>${viaStudio() ? 'Passer en direct sur Twitch' : 'Passer en direct'}</button>
      ${both ? '<p class="mini gl-note">TikTok vient juste après.</p>' : ''}`, 'ready');
  }

  // ── TikTok LIVE Studio : une question ou un geste par écran ──
  const btn = (id, label, main) => `<button type="button" class="btn ${main ? 'primary' : 'ghost'}" data-gl="${id}"${main ? ' data-main' : ''}>${label}</button>`;
  function tiktok() {
    const a = Easy.access();
    if (a === 'oui') return sendImage();
    if (a === 'non') return denied();
    show(`${head('As-tu 1 000 abonnés sur TikTok ?', 'TikTok l\'exige pour passer en LIVE.')}
      <div class="gl-acts">${btn('acc-oui', 'Oui, au moins 1 000', true)}${btn('acc-non', 'Non, pas encore')}</div>`, 'ask');
  }
  function denied() {
    const air = live?.streaming;
    show(`${head('TikTok demande 1 000 abonnés', 'C\'est sa règle : aucun logiciel ne peut la contourner. Dès que tu les as, reviens ici, LiveSetup te guide.')}
      <div class="gl-acts">${air ? btn('air', 'Continuer sur Twitch', true) : btn('to-twitch', 'Streamer sur Twitch', true)}<button type="button" class="link" data-gl="acc-oui">J'ai mes 1 000 abonnés</button></div>`, 'ask');
  }
  async function sendImage() {
    const me = run;
    box.dataset.state = 'work';
    body.innerHTML = head('J\'ouvre TikTok LIVE Studio', 'Ton image OBS part avec.') + '<ol class="steps gl-steps"><li class="cur"><span class="st"></span><span>Quelques secondes…</span></li></ol>';
    try {
      await Easy.sendToStudio();
      if (me === run) known() ? lastClick() : addImage();
    } catch (err) {
      if (me !== run) return;
      const why = String(err);
      if (/LIVE Studio n'est pas installé/.test(why)) return failed('Installe TikTok LIVE Studio', 'C\'est l\'application gratuite et officielle de TikTok. Connecte-toi dedans, puis reviens ici.', [['get-studio', 'Télécharger'], ['tk', 'C\'est fait, continuer']]);
      failed('TikTok n\'a pas reçu ton image', why, [['tk', 'Réessayer']]);
    }
  }
  function addImage() {
    const cam = Easy.byCamera();
    show(`${head('Ajoute ton image dans LIVE Studio', 'Trois clics, une seule fois. Ta webcam et ton jeu sont déjà dedans.')}${Easy.studioGuide()}
      <div class="gl-acts">${btn('tk-added', 'Je vois mon image', true)}<button type="button" class="link" data-gl="${cam ? 'tk-window' : 'tk-camera'}">${cam ? '« OBS Virtual Camera » est grisée' : 'Passer plutôt par la caméra OBS'}</button></div>`, 'ask');
  }
  function lastClick() {
    show(`${head('Dernier clic', 'Dans TikTok LIVE Studio, clique sur ce bouton :')}<p class="tt-big" aria-hidden="true">Passer en LIVE</p>
      <div class="gl-acts">${btn('tk-live', 'C\'est fait, je suis en live', true)}<button type="button" class="link" data-gl="tk-image">Je ne vois pas mon image</button></div>
      <details class="more gl-help"><summary>TikTok refuse ou affiche « Pas d'accès »</summary><p>Ton compte n'a pas encore le droit de passer en LIVE. Dans LIVE Studio, « En savoir plus » dit ce qu'il manque : le plus souvent, 1 000 abonnés. LiveSetup ne peut pas le débloquer.</p></details>`, 'ask');
  }

  async function refreshChecks() {
    live = await invoke('live_state').catch(() => live);
    const old = $('.gl-checks', body);
    if (old) old.outerHTML = checks();
  }

  // Direct lancé seulement quand OBS le confirme : il peut accepter la demande, puis échouer.
  async function start() {
    const me = run, b = $('.gl-go', body);
    busy = true;
    b.disabled = true;
    b.classList.add('wait');
    b.lastChild.textContent = 'Connexion…';
    try {
      const all = await invoke('live_stream', { start: true });
      for (let i = 0; i < 20; i++) {
        await sleep(500);
        live = await invoke('live_state');
        if (live.streaming && !live.reconnecting) break;
      }
      if (me !== run) return;
      if (!live.streaming) throw 'OBS n\'a pas réussi à se connecter. Vérifie ta connexion Internet et ta clé, puis réessaie.';
      TtKey.fresh = false;
      onAir(me, all);
    } catch (err) {
      if (me === run) failed('Le live n\'a pas démarré', String(err), [['retry', 'Réessayer'], ...(S.dest !== 'tiktok' ? [['accounts', 'Voir mes comptes']] : [])]);
    } finally { busy = false; }
  }

  let onTiktok = false; // l'utilisateur a confirmé son live TikTok (LIVE Studio ne le dit à personne)
  async function onAir(me, all = true) {
    if (!live) live = await invoke('live_state').catch(() => null);
    if (me !== run) return;
    const more = viaStudio() && S.dest === 'both' && !onTiktok && Easy.access() !== 'non';
    const sub = !all ? 'Twitch diffuse, mais pas encore TikTok : tu peux le relancer dans le Streamdeck.' : more ? 'Tes viewers voient ton écran d\'attente. On ajoute TikTok ?' : 'Bon live ! Ton Streamdeck s\'ouvre.';
    show(`<div class="gl-air"><i></i>EN DIRECT</div>${head(more ? 'Tu es en live sur Twitch !' : 'Tu es en live !', sub)}
      ${more ? `<div class="gl-acts">${btn('tk', 'Ajouter TikTok', true)}${btn('deck', 'Plus tard')}</div>` : ''}`, 'air');
    if (more) return;
    await sleep(all ? 1900 : 3200); // le temps de lire
    if (me === run) { close(); Live.open(); }
  }

  function close() {
    run++;
    answer = null;
    TtKey.stop();
    box.hidden = true;
    $('.app').inert = false;
    refreshStatus();
  }

  box.addEventListener('click', async (e) => {
    const kw = e.target.closest('[data-kw]')?.dataset.kw;
    if (kw === 'stop') return TtKey.stop();
    if (kw) {
      const me = run;
      if (await TtKey.run($('.gl-key', body)) && me === run && answer) { const a = answer; answer = null; a('new'); }
      return;
    }
    const b = e.target.closest('[data-gl]');
    if (!b || busy) return;
    const x = b.dataset.gl;
    if (x === 'close') return close();
    if (x === 'retry') return open();
    if (x === 'keep' || x === 'to-studio') { TtKey.stop(); const a = answer; answer = null; return a && a(x === 'keep' ? 'keep' : 'studio'); }
    if (x === 'go') return start();
    if (x === 'launch') { close(); if (await Easy.prepare()) open(); return; }
    if (x === 'accounts') { close(); return editStep(STEP.accounts); }
    if (x === 'key-twitch') { close(); await Easy.doAction('connect_twitch'); if (!S.step && Twitch.state?.key) open(); return; }
    if (x === 'title') { close(); return Home.editChannel(); }
    if (x === 'get-studio') return invoke('easy_open_help', { which: 'tiktok-studio' }).catch((err) => toast(String(err), 'bad'));
    if (x === 'deck') { close(); return Live.open(); }
    if (x === 'acc-oui' || x === 'acc-non') { Easy.setAccess(x.slice(4)); return tiktok(); }
    if (x === 'tk') return tiktok();
    if (x === 'tk-image') return addImage();
    if (x === 'tk-camera' || x === 'tk-window') { Easy.setCamera(x === 'tk-camera'); forget(); return sendImage(); }
    if (x === 'tk-added') { try { localStorage.setItem(DONE_ONCE, '1'); } catch { /* remontré la prochaine fois */ } return lastClick(); }
    if (x === 'tk-live') { onTiktok = true; return onAir(run); }
    if (x === 'air') return onAir(run);
    if (x === 'to-twitch') { close(); await Easy.setDest('twitch'); return Home.launch(); }
    b.disabled = true;
    try {
      if (x === 'mic') { await invoke('live_toggle_mute'); return refreshChecks(); }
      if (x === 'cam') { await invoke('live_camera'); return refreshChecks(); }
    } catch (err) { toast(String(err), 'bad'); } finally { b.disabled = false; }
  });
  addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || box.hidden || busy) return;
    e.stopImmediatePropagation();
    close();
  }, true);
  // Réparer un point sans quitter la fenêtre quand c'est possible ; sinon l'écran voulu s'ouvre à sa place.
  box.addEventListener('click', async (e) => {
    const act = e.target.closest('.gl-fix [data-act]')?.dataset.act;
    if (!act) return;
    const stay = ['send_keys', 'start_background', 'install_studio', 'install_obs'].includes(act);
    if (!stay) close();
    await Easy.doAction(act);
    if (stay && !box.hidden && !busy) open();
  });
  document.addEventListener('click', (e) => { if (e.target.closest('[data-golive]')) Home.launch(); });

  window.GoLive = { open };
})();
