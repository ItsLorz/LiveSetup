/* LiveSetup — barre d'objectif (followers, abonnés ou libre). 100 % locale, aucun setInterval.
   Point de départ : les valeurs saisies dans LiveSetup (attributs data-* générés). Ensuite :
   - followers : le vrai total, envoyé par le programme de fond une fois Twitch connecté ;
   - abonnés : valeur saisie + abonnements vus depuis par la page des alertes (alerts.js).
   Ces deux compteurs sont gardés par le navigateur d'OBS (localStorage) : une scène rouverte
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

  function read(el) {
    var kind = el.getAttribute('data-kind'), now = num(el.getAttribute('data-now')) || 0;
    if (kind === 'followers') {
      var total = stored('livesetup.followers');
      if (total !== null) now = total;
    } else if (kind === 'subs') {
      now += stored(el.getAttribute('data-goal') + location.pathname.replace(/[^/]*$/, '')) || 0;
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
      if (was !== null && +was < d.now) { // nouveau follower ou abonné : petit rebond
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
    if (g.title) manual.title = g.title;
    if (g.now != null) manual.now = g.now;
    if (g.max) manual.max = g.max;
    paint();
  });
})();
