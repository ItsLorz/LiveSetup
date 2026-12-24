// Compte Twitch lié au profil LiveSetup : connexion, vrai nombre de followers, photo. Partagé par « Mon
// espace », la barre d'objectif (étape 2) et la carte « Tes Alertes & Chatbox » (étape 4). La page ne voit
// jamais de jeton : tout passe par twitch.rs ($, S, invoke, toast… viennent de app.js).
'use strict';

window.Twitch = (() => {
  const EVERY = 60e3;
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
    if (ok && !quiet) toast(`Compte Twitch lié : followers, chat et alertes de twitch.tv/${login}.`, 'good');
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
    if (S.step === 2) pushPreview();
    return S.cfg.branding.pseudo;
  }

  // Étape 2 : remplace le pseudo par celui de Twitch, en liant le compte si besoin.
  async function takeName() {
    if (!linked()) { Space.open(); return connect({ rename: true }); }
    const p = await adopt(state.login, { quiet: true, rename: true });
    toast(`Pseudo repris de Twitch : ${p}.`, 'good');
  }

  async function usePhoto() {
    try { await Space.usePhoto(new Blob([new Uint8Array((await invoke('twitch_identity')).picture)]), 'Photo Twitch enregistrée.'); }
    catch (e) { toast(String(e), 'bad'); }
  }

  async function unlink() {
    if (!(await confirmBox('Délier ton compte Twitch ?', 'Ton nombre de followers et les alertes de follow ne sont plus mis à jour. Le chat et les autres alertes continuent.', 'Délier'))) return;
    try { await invoke('twitch_disconnect'); toast('Compte Twitch délié.', 'good'); } catch (err) { toast(String(err), 'bad'); }
    return load();
  }

  return {
    load, sync, connect, adopt, takeName, stop, unlink, usePhoto, linked,
    reopen: () => invoke('twitch_reopen').catch((err) => toast(String(err), 'bad')),
    /** Redessine à chaque changement de compte, de code ou de total. */
    watch: (f) => { views.add(f); return () => views.delete(f); },
    get state() { return state; },
    get code() { return code; },
  };
})();
