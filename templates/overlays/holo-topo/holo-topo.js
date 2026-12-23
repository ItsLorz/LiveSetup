// LiveSetup — « HOLO VIP » : relief topographique. Un champ de hauteur est tracé UNE fois en courbes
// de niveau (Canvas 2D, marching squares), puis plus rien n'est redessiné : le balayage iridescent est
// un dégradé CSS qui glisse derrière ces lignes (masque), déplacé par le compositeur seul.
//
// topo(hote, { w, h, unit, seed, step }) : hote = élément .topo contenant .topo-light.
//   w, h en px CSS (défaut : taille de l'hôte) · unit : px par unité de dessin 1080p.

// Bruit de gradient 2D déterministe : même relief à chaque ouverture, dans l'aperçu et dans OBS.
function noise2(seed) {
  const perm = new Uint8Array(512);
  let s = seed >>> 0 || 1;
  const rnd = () => { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return (s >>> 0) / 4294967296; };
  const p = Array.from({ length: 256 }, (_, i) => i);
  for (let i = 255; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [p[i], p[j]] = [p[j], p[i]]; }
  for (let i = 0; i < 512; i++) perm[i] = p[i & 255];
  const g = (h, x, y) => { const a = (h & 15) * 0.39269908; return Math.cos(a) * x + Math.sin(a) * y; };
  const f = (t) => t * t * t * (t * (t * 6 - 15) + 10);
  return (x, y) => {
    const X = Math.floor(x), Y = Math.floor(y), a = X & 255, b = Y & 255;
    x -= X; y -= Y;
    const u = f(x), v = f(y), A = perm[a] + b, B = perm[a + 1] + b;
    const n0 = g(perm[A], x, y) * (1 - u) + g(perm[B], x - 1, y) * u;
    const n1 = g(perm[A + 1], x, y - 1) * (1 - u) + g(perm[B + 1], x - 1, y - 1) * u;
    return n0 * (1 - v) + n1 * v;
  };
}

// Courbes de niveau : segments [x0, y0, x1, y1] ajoutés au chemin de chaque niveau.
function contours(w, h, cell, height, step, emit) {
  const nx = Math.ceil(w / cell) + 1, ny = Math.ceil(h / cell) + 1;
  let prev = new Float32Array(nx), row = new Float32Array(nx);
  for (let i = 0; i < nx; i++) prev[i] = height(i * cell, 0);
  for (let j = 1; j < ny; j++) {
    const y1 = j * cell, y0 = y1 - cell;
    for (let i = 0; i < nx; i++) row[i] = height(i * cell, y1);
    for (let i = 1; i < nx; i++) {
      const x1 = i * cell, x0 = x1 - cell;
      const a = prev[i - 1], b = prev[i], c = row[i], d = row[i - 1];
      const lo = Math.ceil(Math.min(a, b, c, d) / step), hi = Math.floor(Math.max(a, b, c, d) / step);
      for (let k = lo; k <= hi; k++) {
        const l = k * step, pts = [];
        if ((a < l) !== (b < l)) pts.push(x0 + cell * (l - a) / (b - a), y0);
        if ((b < l) !== (c < l)) pts.push(x1, y0 + cell * (l - b) / (c - b));
        if ((d < l) !== (c < l)) pts.push(x0 + cell * (l - d) / (c - d), y1);
        if ((a < l) !== (d < l)) pts.push(x0, y0 + cell * (l - a) / (d - a));
        if (pts.length >= 4) emit(k, pts[0], pts[1], pts[2], pts[3]);
        if (pts.length === 8) emit(k, pts[4], pts[5], pts[6], pts[7]);
      }
    }
    [prev, row] = [row, prev];
  }
}

export function topo(host, opts = {}) {
  const w = Math.round(opts.w || host.clientWidth), h = Math.round(opts.h || host.clientHeight);
  if (w < 2 || h < 2) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2), u = opts.unit || 1;
  const n = noise2(opts.seed || 7), size = 300 * u * (opts.size || 1);
  const height = (x, y) => {
    x /= size; y /= size;
    const wx = n(x * 0.8 + 11.3, y * 0.8) * 0.9, wy = n(x * 0.8, y * 0.8 + 7.7) * 0.9;
    return n(x + wx, y + wy) + 0.32 * n(x * 2.1 + 31, y * 2.1 + wy);
  };
  const thin = new Path2D(), bold = new Path2D();
  contours(w, h, Math.max(3, 6 * u), height, opts.step || 0.1, (k, x0, y0, x1, y1) => {
    const p = k % 4 === 0 ? bold : thin; // une courbe maîtresse sur quatre, comme sur une carte
    p.moveTo(x0, y0);
    p.lineTo(x1, y1);
  });
  const draw = (a, b, width) => {
    const c = document.createElement('canvas');
    c.width = Math.round(w * dpr);
    c.height = Math.round(h * dpr);
    const x = c.getContext('2d');
    x.scale(dpr, dpr);
    x.lineCap = 'round';
    x.lineWidth = Math.max(0.8, width * u);
    x.strokeStyle = `rgba(255,255,255,${a})`;
    x.stroke(thin);
    x.strokeStyle = `rgba(255,255,255,${b})`;
    x.stroke(bold);
    return c;
  };
  const lines = draw(opts.a || 0.1, opts.b || 0.17, 1.15);
  lines.className = 'topo-lines';
  const old = host.querySelector('.topo-lines');
  if (old) old.remove();
  host.prepend(lines);
  const light = host.querySelector('.topo-light');
  if (light) {
    const m = draw(0.8, 1, 1.7), url = `url(${m.toDataURL('image/png')})`;
    m.width = m.height = 1; // mémoire rendue tout de suite
    light.style.webkitMaskImage = url;
    light.style.maskImage = url;
  }
}
