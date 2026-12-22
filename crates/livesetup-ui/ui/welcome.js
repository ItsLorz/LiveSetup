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

  const LOGO = `<div class="hl-logo" aria-hidden="true"><i class="ring"></i><i class="ring r2"></i>
    <svg viewBox="0 0 40 40"><rect x="2" y="2" width="36" height="36" rx="11" fill="url(#lg)"/><path d="M15 12.5v15l12-7.5z" fill="#0B0B12"/><circle class="rec" cx="31" cy="9" r="3.2" fill="#FF4D6D" stroke="#0B0B12" stroke-width="1.6"/></svg></div>`;
  const BARS = `<div class="hl-bars" aria-hidden="true">${'<i></i>'.repeat(21)}</div>`;

  // Animation d'environ 3 s. Un clic ou une touche la passe.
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
      const timer = setTimeout(end, 3000);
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
    const who = name();
    const mine = Space.custom(); // nom choisi dans « Mon espace » : il passe avant le pseudo
    if (who) await play('Ravi de te revoir', mine || who, 'Prêt à stream ?');
    else if (store.get()) await play(mine ? 'Ravi de te revoir' : 'Ravi de te revoir !', mine, 'Prêt à stream ?');
    else await ask();
  }
  return { start };
})();
