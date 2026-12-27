// Accueil : connexion Twitch au premier lancement (elle donne le pseudo), puis « Ravi de te revoir »
// sur l'ouverture animée (opening.js).
// Chargé avant app.js, qui l'appelle à la fin du démarrage ($, S, esc… viennent de app.js).
'use strict';

window.Welcome = (() => {
  const SKIP = 'livesetup.sans-twitch';
  const DEFAULT = 'MonPseudo'; // valeur d'origine de la configuration : pas un vrai pseudo
  const store = {
    get: () => { try { return localStorage.getItem(SKIP) === '1'; } catch { return false; } },
    set: () => { try { localStorage.setItem(SKIP, '1'); } catch { /* stockage indisponible : l'écran reviendra */ } },
  };
  const name = () => { const p = (S.cfg.branding.pseudo || '').trim(); return p === DEFAULT ? '' : p; };

  let shown = false;

  function open(html) {
    const el = $('#hello');
    el.innerHTML = `<div class="hl-sky" aria-hidden="true"><i></i><i></i><i></i></div>${html}`;
    el.className = 'hello';
    el.hidden = false;
    $('.app').inert = true; // ni clic ni Tab derrière l'accueil
    return el;
  }
  function close(el) {
    $('.app').inert = false;
    el.classList.add('out');
    return new Promise((done) => setTimeout(() => { el.hidden = true; el.innerHTML = ''; done(); }, 620));
  }

  // Premier lancement : le compte Twitch donne le pseudo, la photo, la chaîne et les followers.
  function ask() {
    const el = open(`<div class="hl-box hl-form" role="dialog" aria-modal="true" aria-labelledby="hl-title">
      <img class="hl-logo" src="logo/logo.webp" alt="" draggable="false"><h1 id="hl-title">Bienvenue sur LiveSetup</h1><div class="hl-step" id="hl-step"></div></div>`);
    const step = $('#hl-step');
    Opening.leave({ logo: $('.hl-logo', el) });
    let err = '', busy = 0, tries = 0, wait = false; // busy : numéro de l'essai en cours
    return new Promise((done) => {
      const leave = async () => { unwatch(); await close(el); done(); };
      function paint() {
        if (wait) {
          step.innerHTML = '<p class="hl-sub" role="status">Compte accepté. On récupère ton pseudo et ta photo…</p><i class="hl-spin" aria-hidden="true"></i>';
        } else if (Twitch.code) {
          step.innerHTML = `<p class="hl-sub">Une page Twitch vient de s'ouvrir dans ton navigateur. Vérifie qu'elle affiche ce code, clique sur « Autoriser », puis reviens ici.</p>
            <p class="hl-code" aria-label="Code Twitch">${esc(Twitch.code)}</p>
            <button type="button" class="btn big" data-hl="reopen">Rouvrir la page Twitch</button>
            <button type="button" class="link discreet" data-hl="cancel">Annuler</button>`;
        } else {
          step.innerHTML = `<p class="hl-sub">Connecte-toi avec Twitch : ton pseudo, ta photo, ton chat et ton nombre de followers se règlent tout seuls.</p>
            <button type="button" class="btn primary big hl-tw" data-hl="connect" ${busy ? 'disabled' : ''}><svg viewBox="0 0 24 24" aria-hidden="true"><path fill-rule="evenodd" d="M5.36 1.5H22v13l-5 5h-4l-3 3H7v-3H2V6.14zM6 3.5v12h3v3l3-3h5l3-3v-9zM11 6.5h2v5h-2zM16 6.5h2v5h-2z"/></svg>${busy ? 'Ouverture de Twitch…' : 'Se connecter avec Twitch'}</button>
            <p class="err" role="alert">${esc(err)}</p>
            <button type="button" class="link discreet" data-hl="without">Je n'ai pas de compte Twitch</button>
            <p class="mini">La connexion se fait sur le site de Twitch : LiveSetup ne voit jamais ton mot de passe.</p>`;
        }
        $('button', step)?.focus();
      }
      let last = null; // redessiné seulement quand l'étape change : le focus reste en place
      const unwatch = Twitch.watch(() => { if (Twitch.code !== last && !wait) { last = Twitch.code; paint(); } });
      step.addEventListener('click', async (e) => {
        const what = e.target.closest('[data-hl]')?.dataset.hl;
        if (what === 'reopen') return Twitch.reopen();
        if (what === 'cancel') { busy = 0; return Twitch.stop(); }
        if (what === 'without') { busy = 0; Twitch.stop(); store.set(); return leave(); }
        if (what !== 'connect' || busy) return;
        const me = busy = ++tries;
        err = '';
        paint();
        const who = await Twitch.connect({
          quiet: true,
          error: (m) => { err = /^réseau/.test(m) ? 'Twitch ne répond pas. Vérifie ta connexion Internet, puis réessaie.' : m; },
          found: () => { wait = true; paint(); },
        });
        if (busy !== me) return; // annulé entre-temps
        busy = 0;
        wait = false;
        if (!who) return paint();
        unwatch();
        if (window.Guide) Guide.sync();
        Opening.replay();
        Opening.greet('Bienvenue', who);
        await sleep(200); // le ciel est en place : l'écran de connexion peut partir dessous
        el.hidden = true;
        el.innerHTML = '';
        $('.app').inert = false;
        await Opening.leave({ read: 700 });
        done();
      });
      paint();
    });
  }

  // Une seule fois par ouverture (« Réessayer » relance le démarrage sans rejouer l'accueil).
  async function start() {
    if (shown) return;
    shown = true;
    if (!name()) { // compte déjà lié : son pseudo suffit
      await Twitch.load();
      if (Twitch.linked()) await Twitch.adopt(Twitch.state.login, { quiet: true });
    }
    const who = name();
    const mine = Space.custom(); // nom choisi dans « Mon espace » : il passe avant le pseudo
    if (!who && !store.get() && Twitch.state?.available) return ask();
    Opening.greet('Ravi de te revoir', mine || who);
    await Opening.leave({ read: 420 });
  }
  return { start };
})();
