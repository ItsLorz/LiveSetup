/* LiveSetup — transitions animées des looks : registre et lecture dans l'aperçu.
   Chaque transition (ribbon.js, ink-slash.js, holo-wave.js, brush-slash.js, paw-bloom.js) déclare un seul dessin, draw(ctx, w, h, t, couleurs),
   qui sert à deux endroits :
   - l'aperçu de l'étape 2 (Stinger.play, en direct) ;
   - le fichier WebM transparent joué par le Stinger d'OBS (transition-worker.js, image par image).
   load(), facultatif, décode les images du dessin avant la première image.
   Minutage commun : l'écran est entièrement couvert de cover[0] à cover[1] (parts de la durée) et la
   scène change à pointMs, au milieu. Ces nombres sont contrôlés par un test Rust (transition.rs). */
(function (root) {
  'use strict';
  const list = {};
  const define = (id, d) => { list[id] = Object.assign({ durationMs: (d.frames / d.fps) * 1000 }, d); };
  const reduced = () => !!(root.matchMedia && root.matchMedia('(prefers-reduced-motion: reduce)').matches);

  // Joue la transition sur un canevas posé au-dessus de l'aperçu. onCover : au point de coupure,
  // toujours appelé une fois, même si la lecture est interrompue par la fonction retournée.
  function play(id, canvas, colors, onCover, onEnd) {
    const tr = list[id], ctx = canvas.getContext('2d'), dpr = Math.min(root.devicePixelRatio || 1, 2);
    canvas.width = Math.max(2, Math.round(canvas.clientWidth * dpr));
    canvas.height = Math.max(2, Math.round(canvas.clientHeight * dpr));
    let t0 = 0, raf = 0, covered = false, ended = false;
    const cover = () => { if (!covered) { covered = true; onCover && onCover(); } };
    const finish = () => {
      if (ended) return;
      ended = true;
      cancelAnimationFrame(raf);
      cover();
      canvas.width = canvas.height = 1; // rend la mémoire du canevas
      onEnd && onEnd();
    };
    const frame = (now) => {
      t0 = t0 || now;
      const ms = now - t0;
      if (ms >= tr.durationMs) return finish();
      tr.draw(ctx, canvas.width, canvas.height, ms / tr.durationMs, colors);
      if (ms >= tr.pointMs) cover();
      raf = requestAnimationFrame(frame);
    };
    const start = () => {
      if (ended) return;
      if (tr.prepare) tr.prepare(canvas.width, canvas.height, colors); // hors minutage
      raf = requestAnimationFrame(frame);
    };
    // Image illisible : la transition se joue quand même, sans elle.
    if (tr.load) tr.load().then(start, start); else start();
    return finish;
  }

  root.Stinger = { define, get: (id) => list[id], play, reduced };
})(self);
