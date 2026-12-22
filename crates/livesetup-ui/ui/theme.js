// Thème Jour / Nuit. Chargé dans <head>, avant style.css : le thème est posé avant le premier affichage.
// Rust fait foi : il lit la préférence avant d'ouvrir la fenêtre et la transmet dans __LS_THEME.
'use strict';

window.Theme = (() => {
  const KEY = 'livesetup.theme';
  const root = document.documentElement;
  // Rechargement de la page dans la même fenêtre : __LS_THEME date de l'ouverture, la session non.
  let saved = null;
  try { saved = sessionStorage.getItem(KEY); } catch { /* stockage indisponible */ }
  root.dataset.theme = (saved || window.__LS_THEME) === 'day' ? 'day' : 'night';

  let running = null;

  // Le nouveau thème s'ouvre en cercle depuis `from` (≈ 420 ms). La page est figée en deux images
  // composées par la carte graphique : aucun recalcul de couleur pendant l'animation.
  async function set(next, from) {
    if (next === root.dataset.theme) return;
    if (running) running.skipTransition();
    try { sessionStorage.setItem(KEY, next); } catch { /* idem */ }
    const apply = () => { root.dataset.theme = next; };
    root.classList.add('theme-now'); // coupe les transitions CSS : sinon chaque élément change à son rythme
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches || !document.startViewTransition;
    let mine = null;
    try {
      if (still) { apply(); return; }
      mine = running = document.startViewTransition(apply);
      await mine.ready;
      const r = from?.getBoundingClientRect();
      const x = r ? r.left + r.width / 2 : innerWidth / 2, y = r ? r.top + r.height / 2 : 0;
      const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
      root.animate(
        { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] },
        { duration: 420, easing: 'cubic-bezier(.45, 0, .2, 1)', pseudoElement: '::view-transition-new(root)' },
      );
      await mine.finished;
    } catch { /* fenêtre masquée ou animation passée : le thème est appliqué quand même */ } finally {
      if (mine === running) {
        running = null;
        requestAnimationFrame(() => { if (!running) root.classList.remove('theme-now'); });
      }
    }
  }
  return { get: () => root.dataset.theme, set };
})();
