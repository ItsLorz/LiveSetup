// Accueil : connexion Twitch au premier lancement (elle donne le pseudo), puis « Ravi de te revoir ».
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

  // Le logo se construit : la tuile, le « L », l'anneau qui s'enroule autour, puis le triangle. L'image
  // finale (logo.webp) vient par-dessus : ce qui reste à l'écran est toujours le vrai logo, au pixel près.
  const PARTS = ['fond', 'l', 'anneau', 'lecture', 'logo'].map((n) => { const i = new Image(); i.src = `logo/${n}.webp`; return i; });
  // Images prêtes avant la première image de l'animation ; au pire 400 ms, elle ne bloque jamais le démarrage.
  const ready = () => Promise.race([Promise.allSettled(PARTS.map((i) => i.decode())), new Promise((r) => setTimeout(r, 400))]);
  // Milieu de l'anneau, de la pointe cyan à la pointe violette (repère de l'image : 1144 × 1144).
  const ORBIT = 'M238 573C170 640 118 700 126 762S200 862 300 860 480 830 598 795 820 705 898 635 992 510 988 435 930 330 850 318 640 330 520 388';
  const part = (n) => `<img class="lg-${n}" src="logo/${n}.webp" alt="" draggable="false">`;
  const LOGO = `<div class="hl-logo" aria-hidden="true"><i class="halo"></i><i class="ring"></i><i class="ring r2"></i>
    <div class="lg">${part('fond')}${part('l')}
      <svg viewBox="0 0 1144 1144"><defs><radialGradient id="lg-spark"><stop offset="0" stop-color="#fff"/><stop offset=".3" stop-color="#D9F6FF" stop-opacity=".9"/><stop offset="1" stop-color="#6BD8FF" stop-opacity="0"/></radialGradient>
        <mask id="lg-mask" maskUnits="userSpaceOnUse" x="0" y="0" width="1144" height="1144"><path class="lg-trace" pathLength="1" d="${ORBIT}"/></mask></defs>
        <image href="logo/anneau.webp" width="1144" height="1144" mask="url(#lg-mask)"/><circle class="lg-spark" r="105" fill="url(#lg-spark)" style="offset-path:path('${ORBIT}')"/></svg>
      ${part('lecture')}${part('logo')}<i class="lg-shine"></i></div></div>`;
  const BARS = `<div class="hl-bars" aria-hidden="true">${'<i></i>'.repeat(21)}</div>`;

  // Animation d'environ 3,4 s. Un clic ou une touche la passe.
  async function play(top, who, ask) {
    const letters = [...who].map((c, i) => `<i style="--i:${i}">${esc(c)}</i>`).join('');
    const size = who.length > 22 ? 'xs' : who.length > 13 ? 'sm' : '';
    const el = open(`<div class="hl-box" role="status" aria-label="${esc([top, who, ask].filter(Boolean).join(' '))}">
      ${LOGO}<p class="hl-top" aria-hidden="true">${esc(top)}</p>
      ${who ? `<p class="hl-name ${size}" aria-hidden="true">${letters}</p>` : ''}
      <p class="hl-ask" aria-hidden="true">${esc(ask)}</p>${BARS}</div>`);
    await new Promise((done) => {
      const end = (e) => {
        if (e && e.repeat) return; // touche encore enfoncée depuis l'écran précédent
        if (e && e.type === 'keydown') e.preventDefault(); // Entrée ne doit pas aussi cliquer dans l'app
        clearTimeout(timer);
        removeEventListener('keydown', end, true);
        el.removeEventListener('pointerdown', end);
        done();
      };
      const timer = setTimeout(end, 3400);
      addEventListener('keydown', end, true);
      el.addEventListener('pointerdown', end);
    });
    await close(el);
  }

  // Premier lancement : le compte Twitch donne le pseudo, la photo, la chaîne et les followers.
  function ask() {
    const el = open(`<div class="hl-box hl-form" role="dialog" aria-modal="true" aria-labelledby="hl-title">
      ${LOGO}<h1 id="hl-title">Bienvenue sur LiveSetup</h1><div class="hl-step" id="hl-step"></div></div>`);
    const step = $('#hl-step');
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
        await play('Bienvenue', who, 'On prépare ton stream !');
        done();
      });
      paint();
    });
  }

  // Une seule fois par ouverture (« Réessayer » relance le démarrage sans rejouer l'accueil).
  async function start() {
    if (shown) return;
    shown = true;
    await ready();
    if (!name()) { // compte déjà lié : son pseudo suffit
      await Twitch.load();
      if (Twitch.linked()) await Twitch.adopt(Twitch.state.login, { quiet: true });
    }
    const who = name();
    const mine = Space.custom(); // nom choisi dans « Mon espace » : il passe avant le pseudo
    if (who) await play('Ravi de te revoir', mine || who, 'Prêt à stream ?');
    else if (store.get() || !Twitch.state?.available) await play(mine ? 'Ravi de te revoir' : 'Ravi de te revoir !', mine, 'Prêt à stream ?');
    else await ask();
  }
  return { start };
})();
