// Accueil : pseudo Twitch demandé au premier lancement, puis « Ravi de te revoir » aux suivants.
// Chargé avant app.js, qui l'appelle à la fin du démarrage ($, S, esc… viennent de app.js).
'use strict';

window.Welcome = (() => {
  const SKIP = 'livesetup.pseudo-plus-tard';
  const DEFAULT = 'MonPseudo'; // valeur d'origine de la configuration : pas un vrai pseudo
  const store = {
    get: () => { try { return localStorage.getItem(SKIP) === '1'; } catch { return false; } },
    set: () => { try { localStorage.setItem(SKIP, '1'); } catch { /* stockage indisponible : la question reviendra */ } },
  };
  const name = () => { const p = (S.cfg.branding.pseudo || '').trim(); return p === DEFAULT ? '' : p; };
  // Accepte « Pseudo », « @Pseudo » ou le lien de la chaîne.
  const clean = (v) => v.trim().replace(/\/+$/, '').split('/').pop().replace(/^@/, '');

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

  function ask() {
    const el = open(`<form class="hl-box hl-form" role="dialog" aria-modal="true" aria-labelledby="hl-title" autocomplete="off" novalidate>
      ${LOGO}<h1 id="hl-title">Bienvenue sur LiveSetup</h1>
      <p class="hl-sub">C'est quoi ton pseudo Twitch&nbsp;? Il s'affichera sur ton stream et reliera ton chat et tes alertes.</p>
      <label class="hl-field"><span>twitch.tv/</span><input id="hl-pseudo" maxlength="60" spellcheck="false" placeholder="tonpseudo" aria-label="Ton pseudo Twitch" aria-describedby="hl-err"></label>
      <p class="err" id="hl-err" role="alert"></p>
      <button type="submit" class="btn primary big">C'est parti</button>
      <button type="button" class="link discreet" id="hl-later">Plus tard</button>
      <p class="mini">Aucun mot de passe demandé. Tu pourras le changer à l'étape 2.</p></form>`);
    const input = $('#hl-pseudo'), err = $('#hl-err');
    input.focus();
    input.addEventListener('input', () => { err.textContent = ''; });
    return new Promise((done) => {
      let busy = false;
      const later = async () => {
        if (busy) return;
        busy = true;
        removeEventListener('keydown', esc_);
        store.set();
        await close(el);
        done();
      };
      const esc_ = (e) => { if (e.key === 'Escape') later(); };
      addEventListener('keydown', esc_);
      $('#hl-later').addEventListener('click', later);
      $('form', el).addEventListener('submit', async (e) => {
        e.preventDefault();
        if (busy) return;
        const p = clean(input.value);
        if (!/^[A-Za-z0-9_]{2,25}$/.test(p)) {
          err.textContent = p ? 'Un pseudo Twitch contient 2 à 25 lettres, chiffres ou « _ », sans espace ni accent.' : 'Écris ton pseudo, ou choisis « Plus tard ».';
          input.focus();
          return;
        }
        busy = true;
        const old = structuredClone(S.cfg.branding);
        S.cfg.branding.pseudo = p;
        useChannel(p);
        fillBrandForm();
        if (!(await saveCfg())) { // rien n'est enregistré : on ne fait pas semblant
          S.cfg.branding = old;
          fillBrandForm();
          err.textContent = 'Ton pseudo n\'a pas pu être enregistré. Réessaie, ou choisis « Plus tard ».';
          busy = false;
          return;
        }
        removeEventListener('keydown', esc_);
        if (window.Guide) Guide.sync();
        await play('Bienvenue', p, 'On prépare ton stream !');
        done();
      });
    });
  }

  // Une seule fois par ouverture (« Réessayer » relance le démarrage sans rejouer l'accueil).
  async function start() {
    if (shown) return;
    shown = true;
    await ready();
    const who = name();
    const mine = Space.custom(); // nom choisi dans « Mon espace » : il passe avant le pseudo
    if (who) await play('Ravi de te revoir', mine || who, 'Prêt à stream ?');
    else if (store.get()) await play(mine ? 'Ravi de te revoir' : 'Ravi de te revoir !', mine, 'Prêt à stream ?');
    else await ask();
  }
  return { start };
})();
