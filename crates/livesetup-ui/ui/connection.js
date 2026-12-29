/* LiveSetup — test de connexion (3 à 5 s, non bloquant).
   Lancé tout seul après la connexion Twitch ou l'enregistrement d'une clé, ou par un bouton. Rust mesure
   l'envoi, choisit la qualité (débit, 1080p / 720p, 60 / 30 FPS) et la règle dans le profil OBS.
   Un seul test à la fois, affiché à deux endroits : une carte flottante, et « Ta connexion » à
   l'étape « Vérification » (dans ce cas la carte flottante reste cachée).
   Utilise app.js ($, invoke, esc, S, Easy…). */
(function () {
  'use strict';

  const FRESH = 10 * 60e3; // un résultat de moins de 10 min n'est pas refait tout seul
  const KIND = { green: 'ok', orange: 'warn', red: 'fail' };
  const RING = '<svg class="nc-ring" viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17"/><circle class="go" cx="20" cy="20" r="17" pathLength="100"/></svg>';
  const MARK = {
    ok: '<path d="M12.5 20.500l5.500 5.500 10-11"/>',
    warn: '<path d="M12.5 20.500l5.500 5.500 10-11"/>',
    fail: '<path d="M20 12v10M20 27.500v.5"/>',
    off: '<path d="M20 12v10M20 27.500v.5"/>',
  };
  const mark = (k) => `<svg class="nc-mark ${k}" viewBox="0 0 40 40" aria-hidden="true"><circle cx="20" cy="20" r="17" pathLength="100"/>${MARK[k].replace('<path', '<path pathLength="100"')}</svg>`;

  // state : idle (jamais testé) | run | done (résultat) | fail (test impossible)
  let state = 'idle', result = null, error = '', job = null, lastOk = 0, hideTimer = 0;

  function view(inline) {
    if (state === 'run') {
      return `${RING}<div class="nc-txt"><b>Analyse de ta connexion en cours…</b><small>Quelques secondes, tu peux continuer.</small></div>
        <div class="nc-bar" role="progressbar" aria-label="Test de connexion"><i></i></div>`;
    }
    if (state === 'done') {
      const [word, setting] = result.title.split(' · ');
      const both = S.dest === 'both' ? `<small class="nc-both ${KIND[result.both.light]}">${esc(result.both.text)}</small>` : '';
      const tools = inline || result.light === 'red'
        ? `<div class="nc-tools"><button type="button" class="link" data-net="run">Refaire le test</button>${inline ? `<details class="more"><summary>Détails</summary><p class="mini">${esc(result.tech)}</p><button type="button" class="link" data-net="manual">Indiquer mon débit à la main</button></details>` : ''}</div>` : '';
      return `${mark(KIND[result.light])}<div class="nc-txt"><b>${esc(word)} · <span>${esc(setting)}</span></b><small>${esc(result.detail)}</small>${both}</div>${tools}`;
    }
    if (state === 'fail') {
      return `${mark('off')}<div class="nc-txt"><b>${/direct/.test(error) ? 'Tu es en direct' : 'Test impossible pour l\'instant'}</b>
        <small>${/direct/.test(error) ? 'Refais le test une fois ton live terminé.' : 'Rien de bloquant : tu peux continuer, et réessayer quand tu veux.'}</small></div>
        <div class="nc-tools"><button type="button" class="btn small" data-net="run">Réessayer</button>${inline ? '<button type="button" class="link" data-net="manual">Indiquer mon débit à la main</button>' : ''}</div>`;
    }
    return `<div class="nc-txt"><b>Ta connexion</b><small>5 secondes pour régler la meilleure qualité.</small></div>
      <div class="nc-tools"><button type="button" class="btn small soft" data-net="run">Tester ma connexion</button></div>`;
  }

  function paint() {
    const inline = $('#net-test'), card = $('#net-card');
    if (inline) { inline.className = 'net-test nc is-' + state; inline.innerHTML = view(true); }
    // À l'étape « Vérification », le résultat a déjà sa place dans la page. Un test raté en arrière-plan ne dérange personne : il s'y refait.
    const float = !['idle', 'fail'].includes(state) && S.step !== STEP.check && card.dataset.off !== '1';
    card.classList.toggle('on', float);
    card.inert = !float;
    if (float || card.innerHTML) card.innerHTML = `<div class="nc is-${state}">${view(false)}</div>${state === 'run' ? '' : '<button type="button" class="nc-x" data-net="close" aria-label="Fermer">×</button>'}`;
  }

  // Le résultat reste lisible 8 s après l'accueil, puis s'efface (il reste à l'étape « Vérification »). Une connexion trop juste attend un clic.
  function autoHide() {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!$('#hello').hidden || $('#net-card').matches(':hover, :focus-within')) return autoHide();
      if (state !== 'run') close();
    }, 8000);
  }
  function close() {
    clearTimeout(hideTimer);
    const card = $('#net-card');
    card.dataset.off = '1';
    card.classList.remove('on');
    card.inert = true;
  }

  /** Lance le test (ou rejoint celui en cours). Renvoie le résultat, ou null s'il a échoué. */
  function run() {
    if (job) return job;
    clearTimeout(hideTimer);
    state = 'run';
    $('#net-card').dataset.off = '';
    paint();
    job = (async () => {
      const ends = Date.now() + 1200; // un test instantané donnerait l'impression de n'avoir rien fait
      try {
        const r = await invoke('easy_upload_test', { presetId: S.preset });
        // Mêmes valeurs que celles écrites par le test : un « Enregistrer » plus tard ne les efface pas.
        S.cfg.bitrate_kbps = r.supported_kbps ?? null;
        S.cfg.auto_quality = true;
        await sleep(Math.max(0, ends - Date.now()));
        result = r;
        state = 'done';
        lastOk = Date.now();
        // La barre finit sa course avant de laisser la place au résultat.
        document.querySelectorAll('.nc-bar').forEach((b) => b.classList.add('end'));
        await sleep(260);
        return r;
      } catch (err) {
        error = String(err);
        state = 'fail';
        return null;
      } finally {
        job = null;
        paint();
        if (state === 'fail' || result.light !== 'red') autoHide();
        if (state === 'done') { if (S.step === STEP.check) Easy.replan(); else Easy.refresh(); }
      }
    })();
    return job;
  }

  /** Après une connexion Twitch ou une nouvelle clé : seulement si le dernier test n'est pas récent. */
  function auto() {
    if (job || Date.now() - lastOk < FRESH) return;
    run();
  }

  /** Étape « Vérification » : dernier résultat connu, recalculé pour le style choisi (sans nouvelle mesure). */
  async function render() {
    if (!job) {
      let known = null;
      try { known = await invoke('easy_upload_known', { presetId: S.preset }); } catch (e) { /* jamais testé */ }
      if (job) return;
      if (known) { result = known; state = 'done'; } else if (state !== 'fail') state = 'idle';
    }
    paint();
  }

  document.addEventListener('click', (e) => {
    const what = e.target.closest('[data-net]')?.dataset.net;
    if (what === 'run') run();
    if (what === 'close') close();
    if (what === 'manual') Easy.askUploadManual();
  });

  window.Net = { run, auto, render, paint, get running() { return !!job; } };
})();
