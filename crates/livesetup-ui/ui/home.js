/* LiveSetup — l'accueil de tous les jours : un gros bouton « Lancer mon live », ce qui l'empêche (avec
   « Réparer »), le titre et la catégorie Twitch, et quatre raccourcis vers les réglages.
   Les étapes de la configuration ne servent qu'une fois ; ensuite chacune s'ouvre d'ici (editStep).
   Utilise app.js ($, $$, invoke, esc, toast, S, STEP, editStep, outdated…), easy.js, twitch.js, golive.js. */
window.Home = (() => {
  'use strict';

  const NAME = { twitch: 'Twitch', tiktok: 'TikTok', both: 'Twitch + TikTok' };
  const svg = (d) => `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;
  const ICO = {
    look: svg('M12 3a9 9 0 0 0 0 18c1.400 0 2-.9 2-1.900 0-1.300-1.200-1.500-1.200-2.600 0-.8.7-1.500 1.600-1.500H17a4 4 0 0 0 4-4c0-4.500-4-8-9-8zM7.500 13a1.500 1.500 0 1 1 0-3 1.500 1.500 0 0 1 0 3zm2-4.500a1.500 1.500 0 1 1 0-3 1.500 1.500 0 0 1 0 3zm5 0a1.500 1.500 0 1 1 0-3 1.500 1.500 0 0 1 0 3z'),
    accounts: svg('M9 11a4 4 0 1 1 0-8 4 4 0 0 1 0 8zm0 2c4 0 7 2 7 4.600V20H2v-2.400C2 15 5 13 9 13zm8-2a3.500 3.500 0 0 0 0-7l-.8.1a6 6 0 0 1 0 6.800zm1 9h4v-2.200c0-2-1.700-3.600-4.300-4.200A6 6 0 0 1 18 17.600z'),
    check: svg('M12 2a3 3 0 0 1 3 3v6a3 3 0 0 1-6 0V5a3 3 0 0 1 3-3zm7 9a7 7 0 0 1-6 6.900V21h3v2H8v-2h3v-3.100A7 7 0 0 1 5 11h2a5 5 0 0 0 10 0z'),
    help: svg('M12 2a10 10 0 1 1 0 20 10 10 0 0 1 0-20zm-1 13v2h2v-2zm1-8.500A3.500 3.500 0 0 0 8.500 10h2a1.500 1.500 0 1 1 2.200 1.330c-.8.470-1.700 1.170-1.700 2.670h2c0-.440.2-.660.7-.940A3.500 3.500 0 0 0 12 6.500z'),
  };

  let left = [];       // ce que la dernière préparation n'a pas pu finir
  let fresh = false;   // première configuration à peine terminée
  let live = null, liveAt = 0;
  const shown = () => $('.view.on')?.dataset.view === 'home';
  const name = () => Space.name();

  // ── Ce qui manque, en clair, avec le bouton qui le règle ──
  function issues() {
    const out = [], add = (level, title, text, ...buttons) => out.push({ level, title, text, buttons });
    const t = Twitch.state, tw = S.dest !== 'tiktok', tk = S.dest !== 'twitch', r = S.easy?.resolution;
    const todo = (id) => !!r?.checklist.some((x) => x.id === id && x.status === 'todo');
    if (tw && t?.expired) add('fail', 'Reconnecte ton compte Twitch', 'Twitch le demande de temps en temps. Dix secondes, et c\'est reparti.', ['link_twitch', 'Reconnecter']);
    else if (tw && todo('twitch')) add('fail', 'Ton compte Twitch n\'est pas connecté', 'Sans lui, OBS ne sait pas où envoyer ton live.', ['connect_twitch', 'Connecter']);
    else if (tw && t?.available && Twitch.linked() && !t.can_manage) add('info', 'Nouveau : ton titre et ta clé se règlent tout seuls', 'Twitch te demande juste une autorisation de plus.', ['link_twitch', 'Autoriser']);
    if (tk && todo('tiktok') && Easy.byStudio()) add('fail', 'TikTok LIVE Studio n\'est pas installé', 'C\'est l\'application gratuite de TikTok pour passer en LIVE sur PC.', ['install_studio', 'Télécharger']);
    if (S.dest === 'both' && todo('vertical')) add('fail', 'Il manque le module vertical', 'OBS en a besoin pour l\'image TikTok.', ['install_vertical', 'Installer']);
    // Appareil choisi puis débranché : OBS le reprend tout seul une fois rebranché.
    if (S.det) {
      const mic = S.cfg.audio_mapping.mic, cam = S.cfg.devices.webcam_device_id;
      if (mic?.id && !S.det.audio.inputs.some((d) => d.id === mic.id)) add('warn', 'Ton micro n\'est pas branché', `Rebranche « ${mic.name || 'ton micro'} », ou choisis-en un autre.`, ['pick_devices', 'Choisir']);
      if (cam && !camFound(S.det.webcams ?? [], cam)) add('warn', 'Ta webcam n\'est pas branchée', 'Rebranche-la, ou choisis-en une autre.', ['pick_devices', 'Choisir']);
    }
    left.forEach((x) => add('warn', x.title, x.text, ...x.buttons));
    const why = outdated();
    if (why === 'dest') add('info', `OBS sera réglé pour ${NAME[S.dest]}`, 'LiveSetup s\'en occupe quand tu cliques sur « Lancer mon live ».');
    if (why === 'update') add('info', 'LiveSetup a été mis à jour', 'Tes écrans dans OBS aussi, dès que tu cliques sur « Lancer mon live ».');
    if (why === 'changes') add('info', 'Tes changements sont enregistrés', 'Ils partent dans OBS quand tu cliques sur « Lancer mon live ».', ['prepare', 'Les envoyer maintenant']);
    return out;
  }

  // ── Dessin (seulement ce qui a changé : l'état est relu toutes les 6 s) ──
  const last = {};
  function put(sel, html) {
    if (last[sel] === html && $(sel).innerHTML) return false;
    last[sel] = html;
    $(sel).innerHTML = html;
    return true;
  }

  function paint() {
    if (!shown() || !S.cfg || !S.preset) return;
    const on = !!live?.streaming, list = on ? [] : issues();
    const bad = list.filter((i) => i.level !== 'info').length;
    const status = on ? '<i class="dot live"></i>Tu es en direct'
      : !S.easy ? '<i class="dot"></i>Je regarde si tout est prêt…'
      : bad ? `<i class="dot warn"></i>${bad} point${bad > 1 ? 's' : ''} à regarder`
      : '<i class="dot ok"></i>Tout est prêt';
    const hi = name() ? `Salut ${esc(name())}` : 'Salut';
    put('#hm-main', `${fresh ? '<span class="hm-new">Configuration terminée</span>' : ''}
      <h1>${fresh ? 'C\'est prêt. Vraiment.' : hi}</h1>
      <p class="hm-status">${status}</p>
      ${fresh ? '<p class="hm-fresh">Tu n\'as plus rien à régler. Chaque jour, un seul bouton :</p>' : ''}
      ${on ? '<button type="button" class="hm-go air" data-hm="deck"><i></i>Ouvrir le Streamdeck</button>' : '<button type="button" class="hm-go" data-golive><i></i>Lancer mon live</button>'}
      <p class="hm-where">Sur <b>${NAME[S.dest]}</b>${on ? '' : ' <button type="button" class="link" data-hm="dest">Changer</button>'}</p>`);
    $('#hm-hero').classList.toggle('air', on);
    put('#hm-issues', list.map((i) => `<div class="hm-issue ${i.level}">${CHECK_ICONS[i.level]}<span><b>${esc(i.title)}</b><small>${esc(i.text)}</small></span>${i.buttons.map(([act, label], k) => `<button type="button" class="btn small ${i.level === 'info' ? '' : k ? 'ghost' : 'primary'}" data-act="${act}">${esc(label)}</button>`).join('')}</div>`).join(''));
    const b = S.cfg.branding, t = Twitch.state, mic = S.cfg.audio_mapping.mic?.name;
    const acc = S.dest === 'tiktok' ? 'TikTok' : Twitch.linked() ? `twitch.tv/${t.login}` : t?.key ? 'Clé Twitch enregistrée' : 'Twitch, TikTok, dons';
    put('#hm-tiles', [['look', 'Mon look', look().name], ['accounts', 'Mes comptes', acc], ['check', 'Mon matériel', mic || 'Micro, webcam, écran'], ['help', 'Aide', 'Vérifier, réparer']]
      .map(([k, title, sub]) => `<button type="button" class="hm-tile" data-hm="${k}">${ICO[k]}<b>${title}</b><small>${esc(sub)}</small></button>`).join(''));
    art(b);
    paintChan();
  }

  // Aperçu du vrai look : il s'anime à l'arrivée, puis s'arrête sur son image (aucun coût en jeu).
  let artTimer = 0;
  function art(b) {
    const v = S.dest === 'tiktok', key = [b.theme, b.accent, b.accent2, b.background, b.pseudo, b.starting_title, b.starting_subtitle, v].join('|');
    const el = $('#hm-art');
    if (last.art === key && el.firstChild) return;
    last.art = key;
    el.classList.toggle('v', v);
    const [w, h] = v ? [1080, 1920] : [1920, 1080];
    el.dataset.base = w;
    el.innerHTML = frame(`${OV}/${b.theme}/starting_soon.html?thumb&v=${Date.now()}${v ? '&fmt=v' : ''}`, w, h);
    ro.observe(el);
    fitFrames(el);
    clearTimeout(artTimer);
    $('iframe', el).addEventListener('load', () => { artTimer = setTimeout(() => thumbPause(el, true), 4200); }, { once: true });
  }

  // ── Titre et catégorie Twitch ──
  let chan = null, chanAt = 0, edit = null, chanErr = '', chanHtml = '';
  const canChan = () => S.dest !== 'tiktok' && Twitch.linked() && !!Twitch.state.can_manage;
  async function loadChan(force) {
    if (!canChan() || edit || (!force && Date.now() - chanAt < 60e3)) return;
    chanAt = Date.now();
    try { chan = await invoke('twitch_channel'); chanErr = ''; } catch (e) { chanErr = String(e); }
    paintChan();
  }
  function paintChan() {
    const el = $('#hm-chan');
    el.hidden = !canChan() || (!chan && !chanErr);
    if (el.hidden || edit) return;
    const html = chan
      ? `<span class="chan-txt"><small>Titre de ton live</small><b>${esc(chan.title || 'Pas encore de titre')}</b></span>
         <span class="chan-txt cat"><small>Catégorie</small><b>${esc(chan.category.name || 'Aucune')}</b></span>
         <button type="button" class="btn small" data-chan="edit">Modifier</button>`
      : `<span class="chan-txt"><small>Titre de ton live</small><b>Twitch ne répond pas pour l'instant.</b></span><button type="button" class="btn small" data-chan="retry">Réessayer</button>`;
    if (html !== chanHtml || !el.firstChild) el.innerHTML = chanHtml = html;
  }
  function openEdit() {
    if (!chan) return;
    edit = { category: { ...chan.category }, list: [], n: 0 };
    chanHtml = '';
    $('#hm-chan').innerHTML = `<form class="chan-form" autocomplete="off">
      <label class="field"><span>Titre de ton live <output id="ch-left"></output></span><input id="ch-title" maxlength="140" spellcheck="true" value="${esc(chan.title)}"></label>
      <div class="field"><label for="ch-cat">Catégorie</label><input id="ch-cat" maxlength="60" spellcheck="false" placeholder="Cherche ton jeu" value="${esc(chan.category.name)}" role="combobox" aria-expanded="false" aria-controls="ch-list" aria-autocomplete="list">
        <div class="chan-list" id="ch-list" role="listbox" hidden></div></div>
      <span class="row"><button type="button" class="btn ghost" data-chan="cancel">Annuler</button><button type="submit" class="btn primary">Enregistrer</button></span></form>`;
    const count = () => { $('#ch-left').textContent = `${140 - [...$('#ch-title').value].length}`; };
    count();
    $('#ch-title').oninput = count;
    $('#ch-title').focus();
    $('#ch-title').select();
  }
  let searchTimer = 0;
  const drop = () => { const l = $('#ch-list'); if (l) { l.hidden = true; $('#ch-cat').setAttribute('aria-expanded', 'false'); } };
  function search(q) {
    clearTimeout(searchTimer);
    edit.category = { id: '', name: '' }; // tant qu'aucune ligne n'est choisie
    if (!q.trim()) return drop();
    searchTimer = setTimeout(async () => {
      const n = ++edit.n, here = edit;
      let list;
      try { list = await invoke('twitch_categories', { query: q }); } catch { return; }
      if (edit !== here || n !== here.n) return;
      here.list = list;
      const same = list.find((c) => c.name.toLowerCase() === q.trim().toLowerCase());
      if (same) here.category = same;
      const l = $('#ch-list');
      l.innerHTML = list.length ? list.slice(0, 7).map((c, i) => `<button type="button" role="option" data-cat="${i}">${esc(c.name)}</button>`).join('') : '<p class="mini">Aucune catégorie de ce nom sur Twitch.</p>';
      l.hidden = false;
      $('#ch-cat').setAttribute('aria-expanded', 'true');
    }, 280);
  }
  async function saveChan() {
    const title = $('#ch-title').value, typed = $('#ch-cat').value.trim();
    if (typed && !edit.category.id) return toast('Choisis ta catégorie dans la liste.', 'bad');
    const b = $('#hm-chan [type="submit"]');
    b.disabled = true;
    try {
      await invoke('twitch_set_channel', { title, category: edit.category.id });
      chan = { title: title.trim().replace(/\s+/g, ' '), category: typed ? edit.category : { id: '', name: '' } };
      edit = null;
      paintChan();
      toast('C\'est à jour sur Twitch.', 'good');
    } catch (e) { toast(String(e), 'bad'); b.disabled = false; }
  }
  const chanBox = $('#hm-chan');
  chanBox.addEventListener('click', (e) => {
    const k = e.target.closest('[data-chan]')?.dataset.chan, c = e.target.closest('[data-cat]');
    if (k === 'edit') return openEdit();
    if (k === 'retry') return loadChan(true);
    if (k === 'cancel') { edit = null; return paintChan(); }
    if (c && edit) { edit.category = edit.list[+c.dataset.cat]; $('#ch-cat').value = edit.category.name; drop(); }
  });
  chanBox.addEventListener('input', (e) => { if (e.target.id === 'ch-cat') search(e.target.value); });
  chanBox.addEventListener('keydown', (e) => {
    const rows = $$('#ch-list button'), at = rows.indexOf(document.activeElement), open = rows.length && !$('#ch-list').hidden;
    if (e.key === 'Escape' && edit) { e.stopPropagation(); if (open) return drop(); edit = null; return paintChan(); }
    if (open && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) { e.preventDefault(); (rows[at + (e.key === 'ArrowDown' ? 1 : -1)] ?? $('#ch-cat')).focus(); }
  });
  chanBox.addEventListener('submit', (e) => { e.preventDefault(); saveChan(); });

  // ── État ──
  /** Relit ce qui peut changer hors de LiveSetup : clés, LIVE Studio, direct en cours. */
  async function read() {
    await Promise.all([Easy.refreshStep(), Twitch.state ? 0 : Twitch.load(), readLive()]);
    paint();
    loadChan();
  }
  async function readLive() {
    if (!S.status?.obs_running) { live = null; return; }
    if (Date.now() - liveAt < 5000) return;
    liveAt = Date.now();
    live = await invoke('live_state').catch(() => null);
  }
  setInterval(() => { if (shown() && !S.busy && document.visibilityState === 'visible') readLive().then(paint); }, 6000);
  addEventListener('focus', () => { if (shown() && !S.busy) read(); });
  Twitch.watch(() => { paint(); if (shown()) loadChan(); });

  /** `left` : points laissés par la préparation d'OBS ; `fresh` : première configuration terminée. */
  async function show(o = {}) {
    if (o.left) left = o.left;
    fresh = !!o.fresh;
    edit = null;
    liveAt = 0;
    showView('home');
    paint();
    if (fresh && !CALM.matches) $('#hm-hero').animate([{ transform: 'scale(.97)' }, { transform: 'none' }], { duration: 620, easing: EASE });
    $('#hm-main .hm-go')?.focus({ preventScroll: true });
    read();
  }

  /** « Lancer mon live » : met OBS à jour s'il le faut, puis ouvre le lancement (golive.js). */
  async function launch() {
    if (S.busy) return toast('OBS est en cours de préparation : un instant.');
    closeDrawer();
    if (S.step && !(await leaveStep(false))) return;
    if (!S.status?.installed_preset) return goStep(STEP.dest);
    // Déjà en direct : OBS ne se ferme pas pour un changement de couleur.
    liveAt = 0;
    await readLive();
    if (live?.streaming) return Live.open();
    if (outdated() && !(await Easy.prepare())) return;
    fresh = false;
    GoLive.open();
  }

  /** LiveSetup rouvert pendant un live : le Streamdeck d'abord. */
  async function resume() {
    if (S.info?.open || !S.status?.obs_running) return;
    liveAt = 0;
    await readLive();
    paint();
    if (live?.streaming) Live.open();
  }

  $('.view.home').classList.add('fixable');
  $('.view.home').addEventListener('click', (e) => {
    const k = e.target.closest('[data-hm]')?.dataset.hm;
    if (k === 'deck') return Live.open();
    if (k === 'help') return Help.open();
    if (k) editStep(STEP[k]);
  });

  return { show, paint, resume, launch, editChannel: async () => { if (!shown()) await show(); await loadChan(true); openEdit(); }, get channel() { return canChan() ? chan : null; } };
})();
