// LiveSetup — alertes « Brush Reveal » du look Black and White.
//
// Un coup de pinceau blanc, calculé à la taille du pseudo, traverse la carte en 0,38 s ; le pseudo
// s'imprime derrière la brosse (CSS). À la fin, un trait vif part de la gauche et l'emporte.
// Coût : une image calculée par alerte, une boucle pendant l'entrée et la sortie seulement. Alerte
// affichée : image fixe, aucun calcul.

const IN = 0.38, SPLASH = 0.5, OUT = 0.46; // s ; la sortie tient dans le délai entre deux alertes (0,7 s)
const SLICES = 46; // lignes de la brosse : chacune avance avec son propre retard
const inOut = (x) => (x < 0.5 ? 2 * x * x : 1 - Math.pow(-2 * x + 2, 2) / 2);
const out = (x) => 1 - Math.pow(1 - x, 3);
const clamp = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);

export function mountAlertBrush(card, api, Ink) {
  const canvas = card.querySelector('.al-canvas'), ctx = canvas.getContext('2d');
  const name = card.querySelector('.al-name');
  let S = null, stop = null, seed = 5;

  const free = () => {
    if (stop) stop();
    stop = null;
    if (S) S.sprite.width = S.sprite.height = 1;
    S = null;
    canvas.width = canvas.height = 1;
  };

  function prepare() {
    free();
    const dpr = Math.min(devicePixelRatio || 1, 2), W = innerWidth, H = innerHeight;
    if (!W || !H) return false;
    // Un pseudo long rétrécit au lieu d'être coupé.
    name.style.fontSize = name.style.clipPath = '';
    const em = parseFloat(getComputedStyle(document.body).fontSize), room = W * 0.62, need = name.scrollWidth;
    if (need > room) {
      const base = parseFloat(getComputedStyle(name).fontSize), k = room / need;
      name.style.fontSize = `${base * k}px`;
      name.style.height = `${2.35 / k}em`; // la brosse garde sa hauteur
    } else name.style.height = '';
    const box = name.getBoundingClientRect(), w = Math.min(W * 0.99, Math.max(box.width + em * 8.4, em * 15)), h = em * 4.75;
    canvas.width = Math.round(W * dpr);
    canvas.height = Math.round(H * dpr);
    const sw = Math.round(w * dpr), sh = Math.round(h * dpr), u = (em * dpr) / 25;
    seed += 6;
    const sprite = Ink.stroke(sw, sh, u, { seed, dry: 0.24, head: 30, lip: 0.13 }), g = sprite.getContext('2d'), far = 0.16 * sw;
    // Gouttes projetées aux deux bouts.
    Ink.splatter(g, { n: 26, seed: seed + 1, x: sw - far, y: sh * 0.05, w: far * 0.95, h: sh * 0.9, r0: 0.7 * u, r1: 5 * u, color: '#fff', stretch: 2.4 });
    Ink.splatter(g, { n: 9, seed: seed + 2, x: 0, y: sh * 0.1, w: far * 0.3, h: sh * 0.8, r0: 0.7 * u, r1: 3.4 * u, color: '#fff' });
    const r = Ink.random(seed), wob = Ink.noise(seed), late = Array.from({ length: SLICES }, (_, i) => 0.6 * wob(1.5, i * 0.16) + 0.4 * r());
    const drops = Array.from({ length: 12 }, () => ({ a: (r() - 0.5) * 1.5, v: 2 + 6 * r(), s: (1 + 4.2 * r() * r()) * u, y: 0.2 + 0.6 * r() }));
    S = { sprite, x: Math.round((box.left + box.width / 2 + em * 0.4) * dpr - sw / 2), y: Math.round((box.top + box.height / 2) * dpr - sh / 2), w: sw, h: sh, u, late, drops, left: box.left * dpr, dpr, phase: 'in', t: 0 };
    return true;
  }

  // Dessine la brosse entre deux fronts (0 → 1), chaque ligne avec son retard.
  function brush(from, to, lag) {
    const { sprite, x, y, w, h, late } = S;
    for (let i = 0; i < SLICES; i++) {
      const y0 = Math.floor((i * h) / SLICES), y1 = Math.floor(((i + 1) * h) / SLICES), d = late[i] * lag;
      const a = Math.floor(clamp(from * (1 + lag) - d) * w), b = Math.ceil(clamp(to * (1 + lag) - d) * w);
      if (b > a) ctx.drawImage(sprite, a, y0, b - a, y1 - y0, x + a, y + y0, b - a, y1 - y0);
    }
  }

  function render() {
    const { t, x, y, w, h, u } = S;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = '#fff';
    if (S.phase === 'in') {
      const p = clamp(t / IN);
      if (p >= 1) ctx.drawImage(S.sprite, x, y);
      else brush(0, inOut(p), 0.2);
      // Gouttes lancées quand la brosse arrive au bout.
      const q = clamp((t - IN * 0.72) / (SPLASH - IN * 0.72 + 0.14));
      if (q > 0 && q < 1) {
        for (const d of S.drops) {
          const k = out(q) * d.v * 9 * u, s = d.s * (1 - q);
          ctx.beginPath();
          ctx.ellipse(x + w * 0.93 + Math.cos(d.a) * k, y + h * d.y + Math.sin(d.a) * k + 26 * u * q * q, s * (1 + d.v * 0.25 * (1 - q)), s, d.a, 0, 7);
          ctx.fill();
        }
      }
      return;
    }
    // Sortie : un trait fin fuse d'abord, la brosse s'efface derrière lui.
    const p = clamp(t / OUT), sweep = inOut(clamp((p - 0.18) / 0.82));
    if (sweep < 1) brush(sweep, 1, 0.16);
    // Bord moyen de la brosse : le texte s'efface au même endroit.
    const gone = (x + w * (sweep * 1.16 - 0.05) - S.left) / S.dpr;
    name.style.clipPath = `inset(-10% -10% -10% ${Math.max(-20, gone).toFixed(1)}px)`;
    const head = x - w * 0.1 + w * 1.3 * out(clamp(p / 0.72)), len = w * 0.42 * Math.sin(Math.PI * clamp(p / 0.95));
    if (len > 1) {
      const g = ctx.createLinearGradient(head - len, 0, head, 0);
      g.addColorStop(0, 'rgba(255,255,255,0)');
      g.addColorStop(1, '#fff');
      ctx.fillStyle = g;
      ctx.fillRect(head - len, y + h * 0.5 - 1.6 * u, len, 3.2 * u);
    }
  }

  function run() {
    if (stop) return;
    stop = api.loop((dt) => {
      if (!S) return;
      S.t += dt;
      render();
      if (S.phase === 'out' ? S.t >= OUT : S.t >= SPLASH + 0.15) {
        if (S.phase === 'out') free();
        else { stop(); stop = null; } // image fixe : plus aucun calcul
      }
    });
  }

  function show() {
    if (!prepare()) return;
    if (api.motion.reduced) S.t = 9; // animations réduites (réglage Windows) : image fixe
    render();
    if (!api.motion.reduced) run();
  }
  // Alerte partie avant le chargement de ce module.
  if (card.classList.contains('show')) show();

  card.addEventListener('ls-alert', (e) => {
    if (e.detail === 'show') show();
    else if (S) {
      S.phase = 'out';
      S.t = 0;
      if (api.motion.reduced) free(); else run(); // le pseudo reste découpé jusqu'à l'alerte suivante
    }
  });
  // Mesures pour les contrôles (?debug).
  if (/[?&]debug\b/.test(location.search)) window.__alertFx = () => ({ phase: S ? S.phase : '', running: !!stop, size: [canvas.width, canvas.height] });
}
