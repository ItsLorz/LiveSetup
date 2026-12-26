/* LiveSetup — fenêtre de la caméra dans l'aperçu : même géométrie que dans OBS.
   Cotes : [part du petit côté, min px, max px, décalage px]. Table identique à
   crates/livesetup-core/src/camframe.rs (un test Rust refuse tout écart). */
(function () {
  'use strict';
  const SHAPES = /*json*/{
    "relax-deluxe": { "inset": [0.0, 1.0, 1.0, 0.0], "head": [0.0, 0.0, 0.0, 0.0], "foot": [0.0, 0.0, 0.0, 0.0], "cut": false, "corners": [[0.07, 14.0, 34.0, -1.0], [0.07, 14.0, 34.0, -1.0], [0.07, 14.0, 34.0, -1.0], [0.07, 14.0, 34.0, -1.0]] },
    "holo-topo": { "inset": [0.01, 3.0, 5.0, 0.0], "head": [0.0, 0.0, 0.0, 0.0], "foot": [0.145, 32.0, 66.0, 0.0], "cut": true, "corners": [[0.0, 0.0, 0.0, 0.0], [0.09, 16.0, 46.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0]] },
    "black-white": { "inset": [0.0, 1.0, 1.0, 0.0], "head": [0.0, 0.0, 0.0, 0.0], "foot": [0.0, 0.0, 0.0, 0.0], "cut": true, "corners": [[0.07, 12.0, 30.0, 0.0], [0.07, 12.0, 30.0, 0.0], [0.07, 12.0, 30.0, 0.0], [0.07, 12.0, 30.0, 0.0]] },
    "team-ngp": { "inset": [0.03, 2.0, 64.0, 0.0], "head": [0.0, 0.0, 0.0, 0.0], "foot": [0.0, 0.0, 0.0, 0.0], "cut": true, "corners": [[0.095, 6.0, 200.0, 0.0], [0.095, 6.0, 200.0, 0.0], [0.095, 6.0, 200.0, 0.0], [0.095, 6.0, 200.0, 0.0]] },
    "girly": { "inset": [0.034, 4.0, 24.0, 0.0], "head": [0.115, 14.0, 70.0, 0.0], "foot": [0.0, 0.0, 0.0, 0.0], "cut": false, "corners": [[0.115, 12.0, 72.0, 0.0], [0.115, 12.0, 72.0, 0.0], [0.115, 12.0, 72.0, 0.0], [0.115, 12.0, 72.0, 0.0]] }
  }/*json*/;
  const px = (d, w, h) => Math.max(0, Math.round(Math.min(d[2], Math.max(d[1], d[0] * Math.min(w, h))) + d[3]));

  // Cadre de w × h px → { x, y, w, h (px), clip (CSS clip-path) }.
  window.camWindow = function (theme, w, h) {
    const s = SHAPES[theme];
    if (!s) return { x: 0, y: 0, w, h, clip: 'none' };
    const i = px(s.inset, w, h), head = px(s.head, w, h), iw = w - 2 * i, ih = h - 2 * i - head - px(s.foot, w, h);
    const [a, b, c, d] = s.corners.map((k) => Math.min(px(k, w, h), Math.floor(Math.min(iw, ih) / 2)));
    const X = (v) => (v / iw) * 100 + '%', Y = (v) => (v / ih) * 100 + '%';
    const clip = s.cut
      ? `polygon(${X(a)} 0, ${X(iw - b)} 0, 100% ${Y(b)}, 100% ${Y(ih - c)}, ${X(iw - c)} 100%, ${X(d)} 100%, 0 ${Y(ih - d)}, 0 ${Y(a)})`
      : `inset(0 round ${[a, b, c, d].map(X).join(' ')} / ${[a, b, c, d].map(Y).join(' ')})`;
    return { x: i, y: i + head, w: iw, h: ih, clip };
  };
})();
