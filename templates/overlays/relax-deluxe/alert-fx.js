// LiveSetup — « Relax Deluxe » : alertes en Block Dissolve + effets CRT / glitch (Canvas 2D).
//
// Le texte de l'alerte (éléments [data-fx-text]) est mesuré dans la page puis dessiné une fois dans
// une image. À l'entrée, cette image s'assemble bloc par bloc ; à la sortie, elle se défait ; entre
// les deux elle est parfaitement nette, avec les effets choisis dans LiveSetup (Plus d'options) :
//   bloom  halo lumineux            (image floutée une seule fois)
//   split  franges rouge / bleue    (deux copies teintées une seule fois)
//   crt    balayage, lignes, léger bombé
//   vhs    tranches horizontales décalées, par à-coups
//   ghost  double fantôme coloré, par à-coups
// Coût : rien hors alerte. Pendant une alerte sans effet animé, la boucle s'arrête dès que le texte
// est net ; les copies sont calculées une fois par alerte, jamais à chaque image.

const IN = 0.85, OUT = 0.62; // s ; la sortie tient dans le délai entre deux alertes (0,7 s)
const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);
const ease = (x) => 1 - Math.pow(1 - x, 3);
// Hasard reproductible : le bloc n° i a toujours les mêmes tirages.
const hash = (i, k) => { const x = Math.sin(i * 127.1 + k * 311.7) * 43758.5453; return x - Math.floor(x); };

export function mountAlertFx(card, api) {
  const canvas = card.querySelector('.al-canvas'), ctx = canvas && canvas.getContext('2d');
  if (!ctx) return;
  const fx = new Set((document.body.dataset.fx || '').split(/\s+/).filter(Boolean));
  const moving = ['split', 'crt', 'vhs', 'ghost'].some((f) => fx.has(f));
  const layer = () => { const c = document.createElement('canvas'); c.width = canvas.width; c.height = canvas.height; return c; };
  let S = null, stop = null;

  const free = () => {
    if (stop) stop();
    stop = null;
    if (S) for (const c of [S.text, S.glow, S.red, S.blue, S.ghost, S.stage]) if (c) c.width = c.height = 0;
    S = null;
  };

  // Teinte une copie de l'image (l'alpha du texte est conservé).
  function tint(src, color) {
    const c = layer(), x = c.getContext('2d');
    x.drawImage(src, 0, 0);
    x.globalCompositeOperation = 'source-in';
    x.fillStyle = color;
    x.fillRect(0, 0, c.width, c.height);
    return c;
  }

  function prepare() {
    free();
    const box = card.getBoundingClientRect(), dpr = Math.min(devicePixelRatio || 1, 2);
    const W = Math.round(box.width * dpr), H = Math.round(box.height * dpr);
    if (!W || !H) return false;
    canvas.width = W;
    canvas.height = H;
    const text = layer(), x = text.getContext('2d', { willReadFrequently: true });
    let b = [W, H, 0, 0], unit = 0;
    for (const el of card.querySelectorAll('[data-fx-text]')) {
      if (!el.textContent) continue;
      el.style.fontSize = '';
      // Un pseudo long rétrécit au lieu d'être coupé.
      const room = Math.min(box.width * 0.86, el.clientWidth), need = el.scrollWidth;
      if (need > room) el.style.fontSize = `${(parseFloat(getComputedStyle(el).fontSize) * room) / need}px`;
      const cs = getComputedStyle(el), r = document.createRange();
      r.selectNodeContents(el);
      const t = r.getBoundingClientRect(), size = parseFloat(cs.fontSize) * dpr, name = el.classList.contains('al-name');
      const str = cs.textTransform === 'uppercase' ? el.textContent.toLocaleUpperCase('fr') : el.textContent;
      x.font = `${cs.fontWeight} ${size}px ${cs.fontFamily}`;
      if ('letterSpacing' in x) x.letterSpacing = `${(parseFloat(cs.letterSpacing) || 0) * dpr}px`;
      x.textBaseline = 'alphabetic';
      const m = x.measureText(str), left = (t.left - box.left) * dpr, top = (t.top - box.top) * dpr, h = t.height * dpr;
      const asc = m.fontBoundingBoxAscent, base = top + (h - asc - m.fontBoundingBoxDescent) / 2 + asc;
      if (name) {
        // Dégradé vertical de la référence : plus dense en haut, lumineux en bas, liseré clair.
        const g = x.createLinearGradient(0, base - size * 0.74, 0, base);
        g.addColorStop(0, `color-mix(in srgb, ${cs.color} 74%, #06121c)`);
        g.addColorStop(0.5, cs.color);
        g.addColorStop(1, `color-mix(in srgb, ${cs.color} 80%, white)`);
        x.fillStyle = g;
        unit = size;
      } else x.fillStyle = cs.color;
      x.fillText(str, left, base);
      if (name) { x.strokeStyle = `color-mix(in srgb, ${cs.color} 55%, white)`; x.globalAlpha = 0.5; x.lineWidth = Math.max(1, size * 0.014); x.strokeText(str, left, base); x.globalAlpha = 1; }
      b = [Math.min(b[0], left), Math.min(b[1], base - asc), Math.max(b[2], left + m.width), Math.max(b[3], base + m.fontBoundingBoxDescent)];
    }
    unit = unit || H * 0.2;
    const kind = getComputedStyle(card.querySelector('.al-name')).color;
    // Blocs : une grille sur le texte, seules les cases qui contiennent du texte sont gardées.
    const cell = Math.max(4, Math.round(unit / 8)), pad = cell;
    const x0 = Math.max(0, Math.floor(b[0] - pad)), y0 = Math.max(0, Math.floor(b[1])), x1 = Math.min(W, Math.ceil(b[2] + pad)), y1 = Math.min(H, Math.ceil(b[3]));
    if (x1 <= x0 || y1 <= y0) return false;
    const px = x.getImageData(x0, y0, x1 - x0, y1 - y0), cells = [];
    for (let cy = 0, i = 0; cy < px.height; cy += cell) {
      for (let cx = 0; cx < px.width; cx += cell, i++) {
        let hit = -1;
        for (let yy = cy; yy < Math.min(cy + cell, px.height) && hit < 0; yy += 2) for (let xx = cx; xx < Math.min(cx + cell, px.width); xx += 2) { const o = (yy * px.width + xx) * 4; if (px.data[o + 3] > 60) { hit = o; break; } }
        if (hit < 0) continue;
        const u = px.width > 1 ? cx / px.width : 0;
        cells.push({
          x: x0 + cx, y: y0 + cy, w: Math.min(cell, x1 - x0 - cx), h: Math.min(cell, y1 - y0 - cy),
          color: `rgb(${px.data[hit]},${px.data[hit + 1]},${px.data[hit + 2]})`,
          // Du centre vers les bords, en désordre.
          in: Math.abs(u - 0.5) * 0.62 + hash(i, 1) * 0.3, out: (0.5 - Math.abs(u - 0.5)) * 0.5 + hash(i, 2) * 0.42,
          dx: (hash(i, 3) - 0.5) * 9 + (u - 0.5) * 6, dy: (hash(i, 4) - 0.5) * 3.4, s: 0.55 + hash(i, 5) * 0.85, z: hash(i, 6),
        });
      }
    }
    S = { W, H, text, cells, cell, unit, kind, box: [x0, y0, x1, y1], phase: 'in', t: 0, seed: Math.random() * 100 };
    if (fx.has('bloom')) {
      S.glow = layer();
      const g = S.glow.getContext('2d');
      for (const [r, a] of [[unit * 0.07, 0.9], [unit * 0.24, 0.85]]) { g.filter = `blur(${r.toFixed(1)}px)`; g.globalAlpha = a; g.drawImage(text, 0, 0); }
    }
    if (fx.has('split')) { S.red = tint(text, '#ff2a4d'); S.blue = tint(text, '#19b4ff'); }
    if (fx.has('ghost')) S.ghost = tint(text, '#5ec4ff');
    if (fx.has('crt')) S.stage = layer();
    return true;
  }

  // Bloc n° c à l'avancement q (0 : dispersé, 1 : en place).
  function block(x, c, q) {
    const e = ease(q), k = (1 - e) * S.cell;
    if (q < 0.62) {
      const s = c.s * (0.45 + 0.75 * e);
      x.globalAlpha = 0.25 + 0.7 * q;
      x.fillStyle = c.color;
      x.fillRect(Math.round(c.x + c.dx * k), Math.round(c.y + c.dy * k), Math.ceil(c.w * s), Math.ceil(c.h * s));
    } else {
      // Le bloc devient un morceau du texte : d'abord éclairci, puis exact.
      x.globalAlpha = 1;
      x.drawImage(S.text, c.x, c.y, c.w, c.h, Math.round(c.x + c.dx * k), Math.round(c.y + c.dy * k), c.w, c.h);
      if (q < 0.86 && c.z > 0.45) { x.globalAlpha = 0.75 * (1 - q); x.fillStyle = '#fff'; x.fillRect(c.x, c.y, c.w, c.h); }
    }
  }

  function text(x, p, out) {
    if (p >= 1 && !out) { x.drawImage(S.text, 0, 0); return; }
    if (!out && p > 0.2 && p < 0.9) { x.globalAlpha = 0.16 * (1 - p); x.drawImage(S.text, 0, S.unit * 0.18 * (1 - p)); } // écho sous les blocs
    for (const c of S.cells) {
      const q = out ? 1 - clamp((p - c.out) / 0.3) : clamp((p - c.in * 0.72) / 0.34);
      if (q > 0) block(x, c, q);
    }
    x.globalAlpha = 1;
  }

  function render() {
    const { W, H } = S, t = S.t, out = S.phase === 'out', p = clamp(t / (out ? OUT : IN));
    const solid = out ? 1 - clamp(p * 1.6) : clamp((p - 0.55) / 0.45); // présence des effets
    const time = S.clock + S.seed;
    const stage = S.stage || canvas, x = stage.getContext('2d');
    x.setTransform(1, 0, 0, 1, 0, 0);
    x.globalCompositeOperation = 'source-over';
    x.globalAlpha = 1;
    x.clearRect(0, 0, W, H);

    // Ghost Rift : un double glisse sur le côté, par à-coups d'un quart de seconde.
    const rift = time % 1.7;
    if (S.ghost && rift < 0.3) {
      const k = Math.sin((rift / 0.3) * Math.PI), d = S.unit * 0.42 * k * (Math.floor(time / 1.7) % 2 ? 1 : -1);
      x.globalAlpha = 0.6 * k * solid;
      x.drawImage(S.ghost, d, S.unit * 0.05 * k);
      x.globalAlpha = 0.28 * k * solid;
      x.drawImage(S.ghost, d * 1.7, -S.unit * 0.04 * k);
    }
    if (S.glow) { x.globalAlpha = 0.8 * solid; x.drawImage(S.glow, 0, 0); }
    if (S.red) {
      const d = S.unit * (0.028 + 0.016 * Math.sin(time * 7.3) + (time % 2.3 < 0.12 ? 0.05 : 0)) * (1 + 3 * (1 - solid));
      x.globalAlpha = 0.85 * Math.max(solid, 0.25 * p);
      x.globalCompositeOperation = 'lighter';
      x.drawImage(S.red, -d, 0);
      x.drawImage(S.blue, d, 0);
      x.globalCompositeOperation = 'source-over';
    }
    x.globalAlpha = 1;
    text(x, p, out);

    // VHS : quelques tranches du résultat glissent, 160 ms toutes les 1,3 s.
    const tape = time % 1.3;
    if (fx.has('vhs') && tape < 0.16 && solid > 0.5) {
      const n = Math.floor(time / 1.3), [, y0, , y1] = S.box, step = Math.floor(tape / 0.04);
      for (let i = 0; i < 4; i++) {
        const h = Math.max(2, Math.round(S.unit * (0.06 + hash(n * 9 + i, step) * 0.16))), y = Math.round(y0 + hash(n * 7 + i, step + 3) * (y1 - y0 - h));
        const d = Math.round((hash(n * 5 + i, step + 6) - 0.5) * S.unit * 0.9);
        x.clearRect(0, y, W, h);
        x.drawImage(S.text, 0, y, W, h, d, y, W, h);
        x.globalAlpha = 0.35;
        x.drawImage(S.text, 0, y, W, h, d * 1.6, y, W, h);
        x.globalAlpha = 1;
      }
    }
    if (S.stage) crt(time);
  }

  // CRT : léger bombé (bandes de 3 px), lignes de balayage découpées dans l'alpha, barre qui défile.
  function crt(time) {
    const { W, H, stage } = S, [, y0, , y1] = S.box, step = Math.max(2, Math.round(S.unit / 30)), m = Math.round(S.unit * 0.3);
    const a = Math.max(0, y0 - m), b = Math.min(H, y1 + m), mid = (a + b) / 2, half = (b - a) / 2 || 1;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.clearRect(0, 0, W, H);
    for (let y = a; y < b; y += step) {
      const n = (y - mid) / half, k = 1.012 - 0.026 * n * n, wob = Math.sin(y * 0.05 + time * 9) * S.unit * 0.0035, h = Math.min(step, b - y);
      ctx.drawImage(stage, 0, y, W, h, (W - W * k) / 2 + wob, y, W * k, h);
    }
    ctx.globalCompositeOperation = 'destination-out';
    ctx.fillStyle = 'rgba(0,0,0,.34)';
    const gap = Math.max(3, Math.round(S.unit / 18)), roll = Math.floor((time * 14) % gap);
    for (let y = a + roll; y < b; y += gap) ctx.fillRect(0, y, W, Math.max(1, gap / 3));
    const bar = a + (((time * 0.55) % 1.4) - 0.2) * (b - a), g = ctx.createLinearGradient(0, bar - S.unit * 0.35, 0, bar + S.unit * 0.35);
    g.addColorStop(0, 'rgba(255,255,255,0)');
    g.addColorStop(0.5, 'rgba(255,255,255,.3)');
    g.addColorStop(1, 'rgba(255,255,255,0)');
    ctx.globalCompositeOperation = 'source-atop';
    ctx.fillStyle = g;
    ctx.fillRect(0, a, W, b - a);
    ctx.globalCompositeOperation = 'source-over';
  }

  function run() {
    if (stop) return;
    stop = api.loop((dt) => {
      if (!S) return;
      S.t += dt;
      S.clock += dt;
      render();
      const done = S.t >= (S.phase === 'out' ? OUT : IN);
      if (S.phase === 'out' && done) { free(); ctx.clearRect(0, 0, canvas.width, canvas.height); canvas.width = canvas.height = 1; }
      else if (done && !moving) { stop(); stop = null; } // texte net et immobile : plus aucun calcul
    });
  }

  card.addEventListener('ls-alert', (e) => {
    if (e.detail === 'show') {
      card.classList.remove('drawn');
      // Animations réduites (réglage Windows) : le texte HTML s'affiche tel quel.
      if (api.motion.reduced || !prepare()) { free(); return; }
      S.clock = 0;
      card.classList.add('drawn');
      render();
      run();
    } else if (S) {
      S.phase = 'out';
      S.t = 0;
      run();
    }
  });
  // Mesures pour les contrôles (?debug) : aucune dépendance dans les autres fichiers.
  if (/[?&]debug\b/.test(location.search)) window.__alertFx = () => (S ? { phase: S.phase, t: S.t, cells: S.cells.length, running: !!stop } : { running: !!stop, size: [canvas.width, canvas.height] });
}
