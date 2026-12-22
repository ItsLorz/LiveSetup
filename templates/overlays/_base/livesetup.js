/* LiveSetup — comportements des overlays : horloge, compte à rebours, chrono de pause,
   rotation des réseaux. Un seul setInterval d'1 s (coût CPU négligeable), aucune requête réseau.
   OBS relance la source à chaque activation de scène (« restart_when_active ») :
   le compte à rebours repart donc de zéro quand tu passes sur la scène. */
(function () {
  'use strict';
  function pad(n) { return (n < 10 ? '0' : '') + n; }
  function $all(sel) { return Array.prototype.slice.call(document.querySelectorAll(sel)); }

  var start = Date.now();
  var clocks = $all('[data-clock]');
  var down = document.querySelector('[data-countdown]');
  var up = document.querySelector('[data-countup]');
  var bar = document.querySelector('[data-progress]');
  var total = down ? (parseFloat(down.getAttribute('data-countdown')) || 0) * 60000 : 0;

  if (down && !total) {
    down.hidden = true;
    if (bar) bar.parentNode.hidden = true;
  }

  function set(root, secs) {
    root.querySelector('.t-min').textContent = pad(Math.floor(secs / 60));
    root.querySelector('.t-sec').textContent = pad(secs % 60);
  }

  function tick() {
    var now = new Date();
    for (var i = 0; i < clocks.length; i++) clocks[i].textContent = pad(now.getHours()) + ':' + pad(now.getMinutes());
    var elapsed = Date.now() - start;
    if (down && total) {
      var left = Math.max(0, total - elapsed);
      set(down, Math.ceil(left / 1000));
      if (bar) bar.style.transform = 'scaleX(' + (1 - left / total).toFixed(4) + ')';
      if (!left) document.body.classList.add('is-done');
    }
    if (up) set(up, Math.floor(elapsed / 1000));
  }
  tick();
  setInterval(tick, 1000);

  // Contrat LiveSetupOverlay : setCountdown(sec) relance le compte à rebours.
  if (window.LiveSetupOverlay && down) {
    window.LiveSetupOverlay.on('countdown', function (sec) {
      total = sec * 1000;
      start = Date.now();
      down.hidden = !total;
      if (bar) bar.parentNode.hidden = !total;
      document.body.classList.remove('is-done');
      tick();
    });
  }

  // Rotation des réseaux (bandeau) : un réseau visible à la fois, toutes les 6 s.
  $all('[data-rotate]').forEach(function (box) {
    var items = box.children, k = 0;
    if (!items.length) { box.hidden = true; return; }
    items[0].classList.add('on');
    if (items.length < 2) return;
    setInterval(function () {
      items[k].classList.remove('on');
      k = (k + 1) % items.length;
      items[k].classList.add('on');
    }, 6000);
  });

  // Sans réseau renseigné, on masque le bloc (pas de cadre vide à l'écran).
  $all('.socials').forEach(function (s) { if (!s.children.length) s.hidden = true; });
})();
