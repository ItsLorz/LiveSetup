// Première ouverture : un mot de bienvenue, puis les quatre étapes. Ensuite, « Ravi de te revoir » sur
// l'ouverture animée (opening.js).
// Chargé avant app.js, qui l'appelle à la fin du démarrage ($, S, esc… viennent de app.js).
'use strict';

window.Welcome = (() => {
  const STEPS = [['Ta plateforme', 'Twitch, TikTok ou les deux'], ['Tes comptes', 'Une connexion, aucune clé à copier'], ['Ton look', 'Choisis, tout est déjà dessiné'], ['Une vérification', 'Micro, webcam, connexion et OBS']];
  let shown = false;

  function hello() {
    const el = $('#hello');
    el.innerHTML = `<div class="hl-sky" aria-hidden="true"><i></i><i></i><i></i></div>
      <div class="hl-box hl-form" role="dialog" aria-modal="true" aria-labelledby="hl-title">
        <img class="hl-logo" src="logo/logo.webp" alt="" draggable="false">
        <h1 id="hl-title">Bienvenue sur LiveSetup</h1>
        <p class="hl-sub">On règle tout une seule fois. Ensuite, tu lances ton live en un clic, tous les jours.</p>
        <ol class="hl-list">${STEPS.map(([a, b]) => `<li><span><b>${a}</b><small>${b}</small></span></li>`).join('')}</ol>
        <button type="button" class="btn primary big" id="hl-go">Commencer</button>
      </div>`;
    el.className = 'hello';
    el.hidden = false;
    $('.app').inert = true; // ni clic ni Tab derrière l'accueil
    Opening.leave({ logo: $('.hl-logo', el) });
    const go = $('#hl-go');
    go.focus({ preventScroll: true });
    return new Promise((done) => {
      go.onclick = async () => {
        go.disabled = true;
        $('.app').inert = false;
        el.classList.add('out');
        await sleep(620);
        el.hidden = true;
        el.innerHTML = '';
        done();
      };
    });
  }

  // Une seule fois par ouverture (« Réessayer » relance le démarrage sans rejouer l'accueil).
  async function start() {
    if (shown) return;
    shown = true;
    if (!S.status?.installed_preset) return hello();
    Opening.greet('Ravi de te revoir', Space.name());
    await Opening.leave({ read: 420 });
  }
  return { start };
})();
