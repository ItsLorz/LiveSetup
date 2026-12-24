/* LiveSetup — barre d'objectif (followers Twitch, subs, ou followers TikTok). 100 % locale, aucun setInterval.
   Point de départ : les valeurs connues de LiveSetup (attributs data-* générés). Ensuite :
   - followers : le vrai total Twitch, envoyé par le programme de fond une fois le compte lié ;
   - subs : valeur saisie + subs vus depuis par la page des alertes (alerts.js) ;
   - tiktok (pages 9:16) : nombre saisi dans LiveSetup, modifiable pendant le live. Le total Twitch,
     envoyé à toutes les pages, n'y est jamais affiché.
   Ces compteurs sont gardés par le navigateur d'OBS (localStorage) : une scène rouverte
   affiche tout de suite le bon chiffre, et les pages déjà ouvertes suivent (événement storage).
   Aperçu de l'application (iframe isolée) : pas de stockage, les valeurs saisies s'affichent. */
(function () {
  'use strict';
  var bars = Array.prototype.slice.call(document.querySelectorAll('[data-goal]'));
  var api = window.LiveSetupOverlay;
  if (!bars.length || !api) return;
  var manual = {}; // setGoal({ title, now, max }) : remplace les valeurs saisies jusqu'au rechargement

  function num(v) { v = Math.round(+v); return isFinite(v) && v >= 0 ? v : null; }
  function stored(k) {
    try { var v = localStorage.getItem(k); return v === null ? null : num(v); } catch (e) { return null; }
  }

  // Compteur propre au dossier de la page et aux valeurs de départ : voir goal_key (overlay.rs).
  function own(el) { return el.getAttribute('data-goal') + location.pathname.replace(/[^/]*$/, ''); }

  function read(el) {
    var kind = el.getAttribute('data-kind'), now = num(el.getAttribute('data-now')) || 0;
    if (kind === 'followers') {
      var total = stored('livesetup.followers');
      if (total !== null) now = total;
    } else if (kind === 'subs') {
      now += stored(own(el)) || 0;
    } else if (kind === 'tiktok') {
      var mine = stored(own(el));
      if (mine !== null) now = mine;
    }
    return {
      title: manual.title || el.getAttribute('data-title') || '',
      now: manual.now != null ? manual.now : now,
      max: manual.max || num(el.getAttribute('data-max')) || 1,
    };
  }

  function paint() {
    bars.forEach(function (el) {
      var d = read(el), was = el.getAttribute('data-shown'), p = Math.min(1, d.now / d.max);
      el.querySelector('.goal-t').textContent = d.title;
      el.querySelector('.goal-now').textContent = d.now.toLocaleString('fr-FR');
      el.querySelector('.goal-max').textContent = d.max.toLocaleString('fr-FR');
      el.style.setProperty('--p', p.toFixed(4));
      el.classList.toggle('full', p >= 1);
      if (was !== null && +was < d.now) { // nouveau follower ou sub : petit rebond
        el.classList.remove('bump');
        void el.offsetWidth;
        el.classList.add('bump');
      }
      el.setAttribute('data-shown', d.now);
    });
  }

  requestAnimationFrame(paint); // après la première image : la barre se remplit à l'entrée
  addEventListener('storage', paint);
  api.on('goal', function (g) {
    if (g.tiktok != null) {
      bars.forEach(function (el) {
        if (el.getAttribute('data-kind') !== 'tiktok') return;
        try { localStorage.setItem(own(el), String(g.tiktok)); } catch (e) { /* pas de stockage */ }
      });
    }
    if (g.title) manual.title = g.title;
    if (g.now != null) manual.now = g.now;
    if (g.max) manual.max = g.max;
    paint();
  });
})();
