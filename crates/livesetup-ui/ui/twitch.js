// Compte Twitch lié à LiveSetup : connexion, clé, vrai nombre de followers, photo. Une seule fenêtre de
// connexion (`dialog`) pour toute l'application. La page ne voit jamais de jeton ni de clé : tout passe par
// twitch.rs ($, S, invoke, toast… viennent de app.js).
'use strict';

window.Twitch = (() => {
  const EVERY = 60e3;
  const ICON = '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M5.36 1.5H22v13l-5 5h-4l-3 3H7v-3H2V6.14zM6 3.5v12h3v3l3-3h5l3-3v-9zM11 6.5h2v5h-2zM16 6.5h2v5h-2z"/></svg>';
  let state = null, code = '';
  let asking = 0, asks = 0; // demande en cours (0 : aucune)
  const views = new Set();

  const linked = () => !!(state && state.login && !state.expired);
  function emit() {
    views.forEach((f) => f());
    if (S.cfg) renderDeluxe();
  }
  async function load() {
    try { state = await invoke('twitch_state'); } catch (e) { state = null; }
    emit();
  }
  // Total relu chez Twitch, ou repris du programme de fond quand il surveille déjà. Sans Internet, le
  // dernier total connu reste affiché.
  async function sync() {
    try { state = await invoke('twitch_sync'); } catch (e) { return load(); }
    emit();
    if (linked()) await setFollowers(state.followers);
  }
  setInterval(() => { if (linked() && !S.busy && document.visibilityState === 'visible') sync(); }, EVERY);

  function stop() { asking = 0; code = ''; invoke('twitch_cancel'); emit(); }

  /** Renvoie le pseudo du compte une fois lié, sinon rien (annulé, refusé, expiré).
      `error` : où écrire un échec (toast par défaut) ; `found` : compte accepté, profil en cours de
      lecture ; `quiet` : pas de toast de réussite ; `rename` : remplace le pseudo déjà choisi. */
  async function connect({ error = (m) => toast(m, 'bad'), found, quiet, rename } = {}) {
    const me = asking = ++asks;
    const fail = (err) => { if (me === asking) { stop(); error(String(err)); } };
    let c;
    try { c = await invoke('twitch_start'); } catch (e) { return fail(e); }
    if (me !== asking) return;
    code = c.code;
    emit();
    const end = Date.now() + c.expires_in * 1000;
    let miss = 0;
    while (me === asking) {
      await new Promise((r) => setTimeout(r, c.interval * 1000));
      if (me !== asking) return;
      if (Date.now() > end) return fail('Le code Twitch a expiré : recommence la connexion.');
      let login = null;
      try { login = await invoke('twitch_poll'); miss = 0; } catch (e) {
        // Coupure d'Internet passagère : la demande reste valable.
        if (/^réseau/.test(String(e)) && ++miss < 5) continue;
        return fail(e);
      }
      if (me !== asking) return;
      if (!login) continue;
      asking = 0;
      code = '';
      if (found) found();
      Net.auto(); // en parallèle : règle la qualité d'OBS sans faire attendre
      return adopt(login, { quiet, rename });
    }
  }

  // Compte lié : la chaîne du chat, le total, puis le pseudo et la photo s'il n'y en a pas encore.
  async function adopt(login, { quiet, rename } = {}) {
    const noName = rename || ['', 'MonPseudo'].includes((S.cfg.branding.pseudo || '').trim());
    if (noName) S.cfg.branding.pseudo = login; // une config sans pseudo ne s'enregistre pas
    window.useChannel(login);
    fillBrandForm();
    const ok = await saveCfg();
    await sync();
    if (ok && !quiet) toast(`Twitch connecté : clé, chat, alertes et followers de ${login}.`, 'good');
    if (!noName && Space.hasPhoto()) return S.cfg.branding.pseudo;
    try {
      const id = await invoke('twitch_identity');
      if (noName) {
        S.cfg.branding.pseudo = id.name;
        fillBrandForm();
        await saveCfg();
      }
      if (!Space.hasPhoto()) await Space.usePhoto(new Blob([new Uint8Array(id.picture)]));
    } catch (e) { console.warn('profil Twitch', e); } // déjà lié : le nom de la chaîne sert de pseudo
    emit();
    if (S.step === STEP.look) pushPreview();
    return S.cfg.branding.pseudo;
  }

  // ── Fenêtre de connexion : la page Twitch s'ouvre, l'utilisateur accepte, tout se règle ──
  let box = null;
  async function dialog(opts = {}) {
    if (box) return;
    const el = box = document.createElement('div');
    el.className = 'modal tw-dlg';
    el.innerHTML = '<div class="modal-card panel" role="dialog" aria-modal="true" aria-labelledby="tw-title"><button type="button" class="icon-btn gl-x" data-tw="close" aria-label="Fermer">✕</button><h3 id="tw-title"></h3><div class="tw-body" aria-live="polite"></div></div>';
    document.body.append(el);
    let step = '', err = '', me = 0, who;
    const paint = () => {
      const now = err ? 'err' : step === 'found' ? 'found' : code || 'wait';
      if (el.dataset.now === now) return;
      el.dataset.now = now;
      $('h3', el).textContent = err ? 'La connexion n\'a pas abouti' : step === 'found' ? 'Compte accepté' : 'Autorise LiveSetup sur Twitch';
      $('.tw-body', el).innerHTML = err ? `<p>${esc(err)}</p><div class="row"><button type="button" class="btn primary" data-tw="retry">Réessayer</button></div>`
        : step === 'found' ? '<p>Je récupère ta clé, ton pseudo et tes followers…</p><i class="hl-spin" aria-hidden="true"></i>'
        : code ? `<p>Une page Twitch s'est ouverte dans ton navigateur. Vérifie qu'elle affiche ce code, puis clique sur « Autoriser ».</p>
            <p class="hl-code" aria-label="Code Twitch">${esc(code)}</p>
            <div class="row"><button type="button" class="btn" data-tw="reopen">Rouvrir la page Twitch</button></div>
            <p class="mini">LiveSetup pourra remplir ta clé, changer ton titre et compter tes followers. Il ne voit jamais ton mot de passe, et tu peux tout retirer quand tu veux.</p>`
        : '<p>Ouverture de Twitch…</p><i class="hl-spin" aria-hidden="true"></i>';
      $('.tw-body button', el)?.focus();
    };
    const off = (views.add(paint), () => views.delete(paint));
    const done = new Promise((end) => {
      const attempt = async () => {
        const n = ++me;
        step = err = '';
        paint();
        const login = await connect({ ...opts, error: (m) => { err = /^réseau/.test(m) ? 'Twitch ne répond pas. Vérifie ta connexion Internet, puis réessaie.' : m; paint(); }, found: () => { step = 'found'; paint(); } });
        if (n === me && login) end(login);
      };
      const close = () => { if (step === 'found') return; me++; stop(); end(); };
      el.addEventListener('click', (e) => {
        const k = e.target.closest('[data-tw]')?.dataset.tw;
        if (k === 'reopen') invoke('twitch_reopen').catch((x) => toast(String(x), 'bad'));
        if (k === 'retry') attempt();
        if (k === 'close') close();
      });
      el.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } });
      attempt();
    });
    try { who = await done; } finally { off(); el.remove(); box = null; }
    if (who) { await Easy.refreshStep(); emit(); }
    return who;
  }

  // Étape « Look » : remplace le pseudo par celui de Twitch, en liant le compte si besoin.
  async function takeName() {
    if (!linked()) return dialog({ rename: true });
    const p = await adopt(state.login, { quiet: true, rename: true });
    toast(`Pseudo repris de Twitch : ${p}.`, 'good');
  }

  async function usePhoto() {
    try { await Space.usePhoto(new Blob([new Uint8Array((await invoke('twitch_identity')).picture)]), 'Photo Twitch enregistrée.'); }
    catch (e) { toast(String(e), 'bad'); }
  }

  async function unlink() {
    if (!(await confirmBox('Déconnecter ton compte Twitch ?', 'La clé reçue de Twitch est effacée de ce PC. Ton titre, tes followers et les alertes de follow ne suivent plus. Ton chat continue.', 'Déconnecter'))) return;
    try { await invoke('twitch_disconnect'); toast('Compte Twitch déconnecté.', 'good'); } catch (err) { toast(String(err), 'bad'); }
    await load();
    return Easy.refreshStep();
  }

  return {
    ICON, load, sync, dialog, adopt, takeName, unlink, usePhoto, linked,
    /** Redessine à chaque changement de compte ou de total. */
    watch: (f) => { views.add(f); return () => views.delete(f); },
    get state() { return state; },
  };
})();
