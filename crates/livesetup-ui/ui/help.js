/* LiveSetup — « Aide » : vérifier ma config (guide_check, lecture seule, aucune clé ne revient ici), les
   pannes courantes, les essais dans OBS, et le retour en arrière.
   Utilise app.js ($, $$, invoke, esc, toast, openDrawer, S…), easy.js (doAction, prepare, rollback). */
window.Help = (() => {
  'use strict';

  const FIX = {
    connect_twitch: 'Connecter Twitch', connect_tiktok: 'Ajouter ma clé TikTok', send_keys: 'Envoyer ma clé à OBS', prepare: 'Préparer mon OBS',
    test_upload: 'Tester ma connexion', install_obs: 'Installer OBS', install_vertical: 'Installer le module', install_studio: 'Télécharger LIVE Studio', pick_devices: 'Choisir mon matériel',
    unmute: 'Rétablir le micro', open_live: 'Ouvrir le Streamdeck', open_obs: 'Ouvrir OBS', start_background: 'Activer',
  };
  let body = null, report = null, busy = false;

  /** Contrôle complet d'OBS, des clés, du micro et de la connexion. */
  async function check() {
    const st = await invoke('easy_state', { destination: S.dest, presetId: S.preset });
    return invoke('guide_check', { destination: S.dest, needKbps: st.resolution.upload_needed_kbps ?? 0 });
  }
  const line = (c) => `<div class="alert ${c.level}">${CHECK_ICONS[c.level]}<div><b>${esc(c.title)}</b>${c.detail ? `<span>${esc(c.detail)}</span>` : ''}${c.action && FIX[c.action] ? `<button type="button" class="btn small" data-act="${c.action}">${FIX[c.action]}</button>` : ''}</div></div>`;

  const btn = (h, label, cls = '') => `<button type="button" class="btn small ${cls}" data-h="${h}">${label}</button>`;
  const act = (a, label, cls = '') => `<button type="button" class="btn small ${cls}" data-act="${a}">${label}</button>`;
  const fold = (title, html) => `<details class="g-fold"><summary>${title}</summary><div>${html}</div></details>`;

  function checkBox() {
    let out = '';
    if (report) {
      const bad = report.checks.filter((c) => c.level !== 'ok'), ok = report.checks.filter((c) => c.level === 'ok');
      const todo = bad.filter((c) => c.level !== 'info').length;
      out = `<b class="${todo ? 'g-mid' : 'g-ok'}">${todo ? `${todo} point${todo > 1 ? 's' : ''} à regarder` : 'Tout est bon : tu peux lancer.'}</b>
        <div class="g-checks">${bad.map(line).join('')}</div>
        ${ok.length ? `<details class="more"><summary>${ok.length} point${ok.length > 1 ? 's' : ''} en ordre</summary><div class="g-checks">${ok.map(line).join('')}</div></details>` : ''}`;
    }
    return `<b>Vérifier ma config</b><p>LiveSetup regarde OBS, ta clé, ton micro, tes scènes et ta connexion. Rien n'est diffusé.</p>
      <div class="row start"><button type="button" class="btn ${report ? '' : 'primary'}" data-h="check" ${busy ? 'disabled' : ''}>${busy ? 'Vérification…' : report ? 'Vérifier à nouveau' : 'Vérifier maintenant'}</button></div>
      <div aria-live="polite">${out}</div>`;
  }

  function html() {
    const tk = S.dest !== 'twitch', studio = S.cfg.tiktok_studio, set = !!S.status?.installed_preset;
    return `<div class="guide fixable">
      <div class="g-box" id="hp-check">${checkBox()}</div>
      <h4>J'ai un problème</h4>
      ${fold('Mon live saccade', `<p>Le voyant du Streamdeck dit d'où ça vient :</p><ul><li><b>Connexion</b> : branche un câble réseau, coupe les téléchargements, puis refais le test. LiveSetup adapte la qualité.</li><li><b>Carte graphique ou processeur</b> : limite les images par seconde de ton jeu et ferme ce qui tourne à côté.</li></ul><div class="row start">${act('open_live', 'Ouvrir le Streamdeck')}${act('test_upload', 'Tester ma connexion', 'ghost')}</div>`)}
      ${fold('On ne m\'entend pas', `<ul><li>Regarde la touche micro du Streamdeck : elle devient rouge quand il est coupé.</li><li>Teste ton micro : la barre doit passer au vert quand tu parles.</li></ul><div class="row start">${act('pick_devices', 'Tester mon micro')}</div>`)}
      ${fold('Ma webcam ou mon jeu est noir', `<ul><li><b>Webcam</b> : une autre application l'utilise (Discord, navigateur). Ferme-la, puis relance ton live.</li><li><b>Jeu</b> : vérifie l'écran montré à tes viewers.</li></ul><div class="row start">${act('pick_devices', 'Voir mon matériel')}</div>`)}
      ${fold('Mon chat ou mes alertes ne s\'affichent pas', `<p>Teste-les depuis « Mes comptes » : ce que tu y vois est exactement ce qu'OBS affiche.</p><div class="row start">${btn('accounts', 'Ouvrir mes comptes')}</div>`)}
      ${tk ? fold('TikTok ne démarre pas', studio
        ? `<ul><li>TikTok demande <b>1 000 abonnés</b> pour passer en LIVE. LiveSetup ne peut pas le débloquer.</li><li>Dans TikTok LIVE Studio, ajoute l'image d'OBS une fois :</li></ul>${Easy.studioGuide()}`
        : `<p>TikTok donne une nouvelle clé à chaque live : la dernière a sans doute expiré.</p><div class="row start">${act('connect_tiktok', 'Changer ma clé TikTok')}</div>`) : ''}
      ${fold('Le live se coupe', `<ul><li><b>Twitch</b> : ne touche à rien, OBS se reconnecte tout seul. Après une minute, arrête puis relance le live.</li>${tk ? `<li><b>TikTok</b> : relance-le depuis ${studio ? 'TikTok LIVE Studio' : 'le Streamdeck'}.</li>` : ''}</ul>`)}
      ${set ? `<h4>Essayer dans OBS</h4>
      <p class="mini">À faire hors live : tes viewers verraient le test.</p>
      <div class="row start">${btn('t-alert', 'Une alerte')}${btn('t-countdown', 'Le compte à rebours')}${tk ? btn('t-safe', 'Les zones TikTok') : ''}</div>` : ''}
      <h4>Réglages d'OBS</h4>
      <div class="row start">${set ? act('prepare', 'Préparer mon OBS') : ''}${btn('scenes', 'Scènes automatiques')}${btn('history', 'Revenir en arrière')}${btn('advanced', 'Mode Avancé', 'ghost')}</div>
      <p class="mini">« Préparer mon OBS » réécrit les scènes de LiveSetup. Les tiennes ne bougent pas, et une sauvegarde est prise avant.</p>
      <h4>Parler à quelqu'un</h4>
      <div class="row start">${btn('discord', 'Rejoindre le Discord')}</div></div>`;
  }

  const paintCheck = () => { if (body) $('#hp-check', body).innerHTML = checkBox(); };
  async function runCheck() {
    if (busy) return;
    busy = true;
    paintCheck();
    try { report = await check(); } catch (e) { toast(String(e), 'bad'); } finally { busy = false; paintCheck(); }
  }
  const TEST = {
    alert: () => ['triggerAlert', [DEMO_ALERTS[demoAlert++ % DEMO_ALERTS.length]]],
    countdown: () => ['setCountdown', [10]],
    safe: () => ['setSafeZones', [true]],
  };
  async function test(k) {
    const [method, args] = TEST[k]();
    await invoke('obs_overlay', { method, args });
    // Un repère de contrôle ne reste pas à l'antenne : il s'efface tout seul.
    if (k === 'safe') setTimeout(() => invoke('obs_overlay', { method: 'setSafeZones', args: [false] }).catch(() => {}), 10000);
    toast({ alert: 'Alerte envoyée : regarde OBS.', countdown: 'Compte à rebours relancé sur 10 s, scène « Starting Soon ».', safe: 'Zones affichées 10 s dans OBS.' }[k], 'good');
  }

  function open() {
    if (S.busy) return toast('LiveSetup prépare OBS : un instant.');
    if (!S.preset) return toast('Installe d\'abord OBS Studio, puis clique sur « C\'est fait, vérifier ».');
    report = null;
    openDrawer('Aide', (b) => {
      body = b;
      b.innerHTML = html();
      b.onclick = async (e) => {
        const h = e.target.closest('[data-h]'), k = h?.dataset.h;
        if (!k) return;
        if (k === 'check') return runCheck();
        if (k === 'accounts') return editStep(STEP.accounts);
        if (k === 'history') return openHistory();
        if (k === 'scenes') return openAutoScenes();
        if (k === 'discord') return $('#btn-discord').click();
        if (k === 'advanced') { await editStep(STEP.check); $('#advanced').open = true; return $('#advanced').scrollIntoView({ block: 'start' }); }
        h.disabled = true;
        try { await test(k.slice(2)); } catch (err) { toast(String(err), 'bad'); } finally { h.disabled = false; }
      };
    }, { wide: true });
    drawerClose = () => { body = null; };
  }
  $('#btn-help').addEventListener('click', open);

  /** Réparation lancée depuis ce panneau : l'état affiché est relu. */
  const refresh = () => { if (body && report) runCheck(); };
  return { open, check, line, refresh };
})();
