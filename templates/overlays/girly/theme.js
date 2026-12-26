// LiveSetup — look « Girly » : chatons animés, pattes en relief, oreilles de chat, titres « bulle ».
// Module ES sans dépendance, aucun réseau. Tout est dessiné une fois à la taille affichée, puis animé
// par le compositeur (CSS) : aucune boucle permanente, aucun canevas redessiné, donc rien à libérer.
const api = window.LiveSetupOverlay, Art = window.GirlyArt, Cats = window.GirlyCats || {};
const root = document.documentElement, body = document.body, THUMB = /[?&]thumb\b/.test(location.search);
const unit = () => Math.min(innerWidth, innerHeight) / 1080;
const portrait = () => innerHeight > innerWidth;
const res = () => (THUMB ? 0.5 : Math.max(1, Math.min(devicePixelRatio || 1, 1.5)));
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };
const el = (tag, cls = '', inner = []) => { const e = document.createElement(tag); e.className = cls; e.append(...inner); return e; };
const each = (s, fn) => document.querySelectorAll(s).forEach(fn);
const image = (src) => { const i = new Image(); i.alt = ''; i.decoding = 'async'; i.src = src; return i; };
const css = (e) => getComputedStyle(e);

// Police choisie dans LiveSetup : elle remplace celle des titres ; « Segoe UI » (réglage d'origine)
// laisse la police ronde du look.
const chosen = css(root).getPropertyValue('--font').split(',')[0].replace(/["']/g, '').trim();
const own = !chosen || chosen === 'Segoe UI';
if (!own) root.style.setProperty('--display', 'var(--font)');
const FACE = own ? '"LiveSetup Bubble", "Segoe UI"' : `"${chosen}", "Segoe UI"`;

let T = Art.tints(api.theme);
// Petites images communes (patte, cœur, étoile, éclat), en variables CSS : une seule copie par page.
function colors() {
  T = Art.tints(api.theme);
  const s = 64, put = (name, kind, top, low, line) => root.style.setProperty(name, `url(${Art.sprite(s, 0.16, (x) => Art.puffy(x, kind, s, top, low, { line, width: 9 })).toDataURL()})`);
  put('--i-paw', 'paw', '#FFFFFF', T.p1, '');
  put('--i-paw2', 'paw', Art.mix(T.a, '#FFFFFF', 0.25), T.a, '');
  put('--i-heart', 'heart', Art.mix(T.a, '#FFFFFF', 0.35), T.a, '#FFFFFF');
  put('--i-star', 'star', '#FFFFFF', T.l1, '');
  put('--i-gold', 'star', '#FFF2B8', '#FFC23D', '#FFFFFF');
  put('--i-spark', 'spark', '#FFFFFF', '#FFFFFF', '');
  put('--i-gem', 'spark', '#FFFFFF', T.l2, '');
}

// ── Décor : grandes pattes et oreilles en relief, posées dans les coins ──
function drawArt(host) {
  const k = res(), s = host.offsetWidth * k, kind = host.dataset.art;
  if (!s) return;
  const c = Art.sprite(s, 0.12, (x) => {
    if (kind === 'ear') Art.ear(x, s, T);
    else if (kind === 'puffy') Art.puffy(x, 'paw', s, T.p0, T.p1, { shadow: Art.rgba(T.deep, 0.22), shade: Art.rgba(T.a, 0.3) });
    else Art.carved(x, 'paw', s, T.p2, Art.rgba(T.deep, 0.5), 'rgba(255,255,255,.95)');
  });
  host.replaceChildren(c);
}
// Petites pattes, étoiles et cœurs qui flottent.
function mountFloats(host) {
  const r = Art.random(11), n = THUMB ? 14 : portrait() ? 26 : 30, kinds = ['paw', 'star', 'paw', 'heart', 'spark'];
  host.replaceChildren(...Array.from({ length: n }, (_, i) => {
    const e = el('i'), d = 13 + 14 * r(), s = i % 5 === 4 ? 1.6 + 1.6 * r() : 2.4 + 3.6 * r();
    e.style.cssText = `--img:var(--i-${kinds[i % 5]});--x:${((i + r()) / n * 100).toFixed(1)}%;--s:${s.toFixed(1)}rem;--m:${((r() - 0.5) * 18).toFixed(1)}rem;--r:${Math.round((r() - 0.5) * 80)}deg;--d:${d.toFixed(1)}s;--o:${(-d * r()).toFixed(1)}s`;
    return e;
  }));
}

// ── Titres « bulle » : une image par lettre, haut crème et bas rose séparés par une vague ──
function lines(text) {
  const parts = text.split('/').map((s) => s.trim()).filter(Boolean), flat = parts.join(' ');
  // 16:9 : une seule ligne, comme une enseigne ; 9:16 : « a / b » donne deux lignes.
  if (!portrait()) return [flat];
  if (parts.length > 1) return parts.slice(0, 3);
  const words = flat.split(/\s+/);
  if (words.length < 2 || flat.length < 11) return [flat];
  let best = [flat], score = Infinity;
  for (let i = 1; i < words.length; i++) { const p = [words.slice(0, i).join(' '), words.slice(i).join(' ')], s = Math.max(p[0].length, p[1].length); if (s < score) { score = s; best = p; } }
  return best;
}
const GAP = 0.075, PAD = 0.24; // espace entre deux lettres et marge autour, en em
function drawTitle(h) {
  const text = (h.dataset.text = h.dataset.text || h.textContent.trim().replace(/\s+/g, ' ')).toLocaleUpperCase('fr');
  if (!text) return;
  h.setAttribute('aria-label', text.replace(/\s*\/\s*/g, ' '));
  h.style.fontSize = '';
  const rows = (h.hasAttribute('data-keep') ? [text] : lines(text)).map((t) => [...t]), probe = Art.surface(8, 8).getContext('2d');
  probe.font = `700 100px ${FACE}`;
  const adv = (ch) => probe.measureText(ch).width / 100 + GAP, total = Math.max(...rows.map((r) => r.reduce((n, ch) => n + adv(ch), 0) + 0.5));
  const room = h.clientWidth, want = parseFloat(css(h).fontSize), size = Math.min(want, room / total), k = res();
  h.style.fontSize = `${size}px`;
  let n = 0;
  const top = Math.max(0.74, probe.measureText('H').actualBoundingBoxAscent / 100);
  const cell = (ch, w, front) => {
    const W = (w + 2 * PAD) * size * k, H = (1.02 + 2 * PAD) * size * k, c = Art.surface(W, H), x = c.getContext('2d'), e = size * k;
    x.font = `700 ${e}px ${FACE}`;
    x.lineJoin = x.lineCap = 'round';
    const X = (PAD + GAP / 2) * e, Y = (PAD + 0.94) * e;
    if (!front) {
      // Dos : ombre douce, bord blanc façon autocollant, puis contour framboise.
      x.shadowColor = Art.rgba(T.deep, 0.45); x.shadowBlur = 0.09 * e; x.shadowOffsetY = 0.07 * e;
      x.lineWidth = 0.27 * e; x.strokeStyle = '#FFFFFF'; x.strokeText(ch, X, Y);
      x.shadowColor = 'transparent';
      x.lineWidth = 0.15 * e; x.strokeStyle = T.ink; x.strokeText(ch, X, Y + 0.02 * e); x.strokeText(ch, X, Y);
      return c;
    }
    x.fillStyle = '#fff'; x.fillText(ch, X, Y);
    x.globalCompositeOperation = 'source-atop';
    const up = x.createLinearGradient(0, Y - top * e, 0, Y - 0.3 * e);
    up.addColorStop(0, '#FFFFFF'); up.addColorStop(1, T.p0);
    x.fillStyle = up; x.fillRect(0, 0, W, H);
    // La vague continue d'une lettre à l'autre : sa phase suit la place dans la ligne.
    const low = x.createLinearGradient(0, Y - 0.4 * e, 0, Y);
    low.addColorStop(0, Art.mix(T.a, '#FFFFFF', 0.36)); low.addColorStop(0.55, T.a); low.addColorStop(1, Art.mix(T.a, T.b, 0.3));
    const wave = (px) => Y - (0.34 + 0.055 * Math.sin((px / e + cell.at) * 5.2)) * e;
    x.beginPath(); x.moveTo(0, H);
    for (let px = 0; px <= W; px += 2) x.lineTo(px, wave(px));
    x.lineTo(W, H); x.closePath(); x.fillStyle = low; x.fill();
    x.beginPath(); for (let px = 0; px <= W; px += 2) x.lineTo(px, wave(px));
    x.lineWidth = 0.022 * e; x.strokeStyle = 'rgba(255,255,255,.9)'; x.stroke();
    return c;
  };
  h.replaceChildren(...rows.map((r) => {
    let at = 0;
    const letters = r.map((ch) => {
      const w = adv(ch), s = el('span', 'lt');
      s.style.cssText = `width:${w.toFixed(4)}em;--i:${n++}`;
      cell.at = at; at += w;
      if (ch.trim()) s.append(...[0, 1].map((f) => { const c = cell(ch, w - GAP, f); c.className = f ? 'f' : 'b'; c.style.width = `${(w - GAP + 2 * PAD).toFixed(4)}em`; return c; }));
      return s;
    });
    return el('span', 'ln', letters);
  }));
  // Deux petites oreilles encadrent la première ligne et remuent.
  const first = h.firstChild, s = 0.62 * size * k;
  first.prepend(...['l', 'r'].map((side) => el('i', `te ${side}`, [Art.sprite(s, 0.2, (x) => Art.ear(x, s, T, { top: Art.mix(T.a, '#FFFFFF', 0.45), low: T.a, in0: T.p0, in1: T.p1, line: '#FFFFFF', width: 14, shadow: Art.rgba(T.deep, 0.4) }))])));
}

// Texte sous le titre. « a / b » sur l'écran de fin : b annonce le prochain live.
function drawSubtitle(p) {
  let text = (p.dataset.text = p.dataset.text || p.textContent.trim());
  const next = document.querySelector('[data-nextlive]');
  if (p.hasAttribute('data-next') && next) {
    const i = text.indexOf(' / ');
    if (i >= 0) { next.querySelector('b').textContent = text.slice(i + 3).trim(); next.hidden = false; text = text.slice(0, i).trim(); }
  }
  p.replaceChildren(...(text ? [el('span', '', [text])] : []));
}

// ── Chatons ──
// Paupières posées sur les yeux ouverts : [centre x, centre y, demi-largeur, demi-hauteur] en %.
const EYES = {
  main: [[48, 40, 13, 7.4]], live: [[40.2, 43.6, 7.4, 7.2]], cocoa: [[33.6, 42.4, 10.6, 7.4]],
  raid: [[55.5, 35.4, 10.4, 6.4], [78, 30.3, 5.4, 5.9]], sub: [[43, 41, 11, 7], [73, 36.6, 8, 6.8]], box: [[37.8, 46.3, 9.4, 7.4], [65.6, 45.6, 8.8, 7.4]],
};
const svg = (view, inner) => new DOMParser().parseFromString(`<svg viewBox="${view}" preserveAspectRatio="none">${inner}</svg>`, 'text/html').body.firstChild;
const lids = (name) => (EYES[name] || []).map(([x, y, w, h]) => {
  const e = el('i', 'lid', [svg('0 0 100 100', '<ellipse cx="50" cy="50" rx="49" ry="49" fill="#FBE7EB"/><path d="M9 70Q50 14 92 64" fill="none" stroke="#1d0b1a" stroke-width="13" stroke-linecap="round"/>')]);
  e.style.cssText = `left:${x - w}%;top:${y - h}%;width:${2 * w}%;height:${2 * h}%`;
  return e;
});
const times = (n, cls, style = () => '') => Array.from({ length: n }, (_, i) => { const e = el('i', cls); e.style.cssText = `--i:${i};${style(i)}`; return e; });
const STEAM = '<path d="M50 100C10 78 90 62 50 42C22 26 66 14 50 0" fill="none" stroke="#fff" stroke-width="15" stroke-linecap="round"/>';
// Effets propres à chaque chaton, derrière (0) et devant (1) lui.
const EXTRA = {
  main: [() => [el('i', 'glow')], () => times(3, 'hs', (i) => `left:${[-6, 92, 100][i]}%;top:${[30, 18, 52][i]}%`)],
  live: [() => [], () => times(4, 'up', (i) => `left:${[80, 90, 72, 86][i]}%`)],
  sleep: [() => [el('i', 'glow')], () => []],
  cocoa: [() => [el('i', 'glow')], () => [0, 1, 2].map((i) => { const e = el('i', 'steam', [svg('0 0 100 100', STEAM)]); e.style.cssText = `--i:${i};left:${[49, 55, 61][i]}%`; return e; })],
  star: [() => [el('i', 'halo'), el('i', 'rays')], () => times(5, 'tw', (i) => `left:${[63, 80, 72, 88, 55][i]}%;top:${[56, 62, 86, 78, 74][i]}%`)],
  follow: [() => times(12, 'bh', (i) => { const a = (i / 12) * Math.PI * 2 + 0.3, d = 2.3 + (i % 3) * 0.7; return `--dx:${(Math.cos(a) * d).toFixed(2)}em;--dy:${(Math.sin(a) * d * 0.72 - 1).toFixed(2)}em;--s:${(0.62 + (i % 4) * 0.2).toFixed(2)}em`; }), () => []],
  sub: [() => [el('i', 'halo'), el('i', 'rays')], () => times(10, 'gs', (i) => `left:${8 + ((i * 37) % 86)}%;--s:${(0.42 + (i % 3) * 0.2).toFixed(2)}em`)],
  tip: [() => [], () => times(4, 'tw', (i) => `left:${[77, 90, 83, 58][i]}%;top:${[90, 82, 95, 76][i]}%`)],
  bits: [() => [el('i', 'flash')], () => []],
  raid: [() => times(9, 'tr', (i) => `--y:${[62, 78, 50, 86, 70, 58, 90, 46, 80][i]}%;--s:${(0.5 + (i % 3) * 0.24).toFixed(2)}em`), () => []],
};
async function mountCat(host) {
  const name = host.dataset.cat, c = Cats[name];
  if (!c) return;
  host.classList.add('cat', `c-${name}`);
  host.style.aspectRatio = `${c.w} / ${c.h}`;
  const [back, front] = EXTRA[name] || [() => [], () => []];
  const sats = c.sat.map((s, i) => { const e = el('i', 'sat', [image(s.src)]); e.style.cssText = `--i:${i};left:${s.x}%;top:${s.y}%;width:${s.w}%`; return e; });
  let bodyOf;
  if (c.layers) {
    // Carton : la tête et les pattes montent et descendent entre le fond et la face avant.
    const l = c.layers, head = el('div', 'hd', [el('div', 'hm', [image(l.head), ...lids(name)])]);
    bodyOf = el('div', 'bdy', [image(l.back), head, image(l.front), el('div', 'pw', [image(l.paws)])]);
  } else bodyOf = el('div', 'bdy', [image(c.src), ...lids(name)]);
  const all = [el('i', 'ground'), ...back(), el('div', 'mv', [bodyOf]), ...sats, ...front()];
  // Toutes les couches décodées avant de paraître : jamais un chaton à moitié affiché.
  // Deux secondes au plus : une page chargée en arrière-plan peut retarder le décodage.
  const ready = all.flatMap((e) => [...e.querySelectorAll('img')]).map((i) => i.decode().catch(() => {}));
  await Promise.race([Promise.all(ready), new Promise((r) => setTimeout(r, 2000))]);
  host.replaceChildren(...all);
}

// ── Compte à rebours : chaque chiffre qui change roule vers le haut ──
function mountDigits(box) {
  const min = box.querySelector('.t-min'), sec = box.querySelector('.t-sec'), wrap = el('span', 'dg'), cells = [];
  let was = '';
  const sync = () => {
    const txt = `${min.textContent}:${sec.textContent}`;
    if (txt === was) return;
    if (txt.length !== was.length) {
      cells.length = 0;
      wrap.replaceChildren(...[...txt].map((ch) => { const b = el('b', ch === ':' ? 'c' : '', [el('s', '', [ch])]); cells.push(b); return b; }));
    } else {
      [...txt].forEach((ch, i) => {
        if (ch === was[i]) return;
        const cell = cells[i], next = el('s', '', [ch]), old = [...cell.children];
        cell.append(next);
        if (api.motion.reduced || api.paused) return old.forEach((o) => o.remove());
        const t = { duration: 420, easing: 'cubic-bezier(.34, 1.4, .5, 1)', fill: 'both' };
        next.animate([{ transform: 'translateY(90%) scale(.6)', opacity: 0 }, { transform: 'none', opacity: 1 }], t);
        old.forEach((o) => { o.animate([{ transform: 'none', opacity: 1 }, { transform: 'translateY(-90%) scale(.6)', opacity: 0 }], t).onfinish = () => o.remove(); });
      });
    }
    was = txt;
  };
  box.querySelector('.cd-n').append(wrap);
  sync();
  new MutationObserver(sync).observe(box, { childList: true, characterData: true, subtree: true });
}

// ── Barre d'objectif : la patte avance au bout de la barre ; « subs » s'écrit « abonnés » ──
function mountGoal(g) {
  const fr = (g.dataset.title || '').replace(/\bsubs?\b/gi, 'abonnés');
  g.dataset.title = fr;
  g.querySelector('.goal-t').textContent = fr;
  g.querySelector('.goal-b').after(el('span', 'goal-p', [el('i')]));
}

// ── Derniers événements : la page des alertes les note, les écrans les affichent. Jamais de faux en live. ──
const KEY = 'livesetup.girly.events';
const PATHS = {
  sub: 'M2.5 18.5 1 6.2l6 4.2L12 3l5 7.4 6-4.2-1.5 12.3zM3 20h18v2.2H3z',
  gift: 'M20 7h-2.2A3 3 0 0 0 12 4a3 3 0 0 0-5.8 3H4a1 1 0 0 0-1 1v3h18V8a1 1 0 0 0-1-1zM9 7a1 1 0 1 1 1-1v1zm5 0V6a1 1 0 1 1 1 1zM4 13v7a1 1 0 0 0 1 1h6v-8zm9 8h6a1 1 0 0 0 1-1v-7h-7z',
  tip: 'M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm3.6 14.2-1 1.5a5.6 5.6 0 0 1-7.4-3.9H5.8v-1.6h1.1v-.9H5.8V9.7h1.5a5.5 5.5 0 0 1 7.2-3.4l-.8 1.7a3.5 3.5 0 0 0-4.3 1.7h3.7v1.6H8.9v.9h4v1.6H9.4a3.6 3.6 0 0 0 6.2 2.4z',
  raid: 'M2 13.5 22 3l-5.5 18-4.3-6.2L18 7.5l-8.3 6.3zM9.8 16l2.3 3.3-2.7 2.3z',
  bits: 'M6.4 3h11.2L23 9.2 12 22 1 9.2zm.9 2.4L4.4 8.7h4L10 5.4zm9.4 0H14l1.6 3.3h4zM12 6l-1.4 2.7h2.8zM8.6 10.6H4.8l5 5.9zm6.8 0h3.8l-5 5.9zm-4.6 0L12 17.2l1.2-6.6z',
  follow: 'M12 21s-8.5-5.4-8.5-11.6A4.9 4.9 0 0 1 12 6.2a4.9 4.9 0 0 1 8.5 3.2C20.5 15.6 12 21 12 21z',
};
const icon = (kind) => svg('0 0 24 24', `<path d="${PATHS[kind] || PATHS.sub}"/>`);
const SHORT = { sub: 'Abonné', gift: 'Abonnements offerts', tip: 'Don', raid: 'Raid', bits: 'Bits', follow: 'Follower' };
const DEMO = [{ k: 'follow', n: 'Lunaa' }, { k: 'sub', n: 'Kaelyn' }, { k: 'raid', n: 'StreamerAmi' }];
function readEvents() {
  if (location.hostname === 'overlay.localhost') return DEMO; // aperçu dans LiveSetup
  try {
    const l = JSON.parse(localStorage.getItem(KEY) || '[]');
    return Array.isArray(l) ? l.filter((e) => e && PATHS[e.k] && typeof e.n === 'string').slice(0, 5) : [];
  } catch { return []; }
}
function noteEvent(kind, name) {
  try { localStorage.setItem(KEY, JSON.stringify([{ k: kind, n: name.slice(0, 40) }, ...readEvents()].slice(0, 5))); } catch { /* pas de stockage */ }
}
function mountEvents(host) {
  const paint = (fresh) => {
    const list = readEvents();
    host.hidden = !list.length;
    host.replaceChildren(el('h2', '', ['Derniers événements']), ...list.slice(0, 3).map((e, i) => el('p', fresh === true && !i ? 'new' : '', [el('i', '', [icon(e.k)]), el('b', '', [e.n]), el('span', '', [SHORT[e.k]])])));
  };
  paint();
  addEventListener('storage', (e) => { if (e.key === KEY) paint(true); });
}

// ── Cadres : liseré pastel lumineux, oreilles sur les coins hauts, pattes sur les coins bas ──
const clamp3 = ([k, a, b], m) => Math.round(Math.min(b, Math.max(a, k * m)));
// box : ouverture (px dans la source). o : { ring (épaisseur), glow (halo), r (rayon), ear, paw, over (recouvrement), hang }
function frame(host, W, H, box, o) {
  const k = res(), { ring, r, over = 1.5 } = o, c = Art.surface(W * k, H * k), x = c.getContext('2d');
  x.scale(k, k);
  const rr = (d, rad) => { const p = new Path2D(); p.roundRect(box.x - d, box.y - d, box.w + 2 * d, box.h + 2 * d, Math.max(0, rad + d)); return p; };
  const band = (a, b) => { const p = rr(a, r); p.addPath(rr(b, r)); return p; };
  const g = x.createLinearGradient(box.x, box.y, box.x + box.w, box.y + box.h);
  g.addColorStop(0, T.p1); g.addColorStop(0.35, Art.mix(T.a, '#FFFFFF', 0.3)); g.addColorStop(0.65, T.p2); g.addColorStop(1, T.l2);
  x.shadowColor = Art.rgba(T.a, 0.9); x.shadowBlur = (o.glow ?? ring * 1.1) * k; x.fillStyle = T.p2;
  x.fill(band(ring, -over), 'evenodd');
  x.shadowColor = 'transparent';
  x.clearRect(box.x + r * 0.3 + over, box.y + over, box.w - r * 0.6 - 2 * over, box.h - 2 * over);
  x.clearRect(box.x + over, box.y + r * 0.3 + over, box.w - 2 * over, box.h - r * 0.6 - 2 * over);
  x.save(); x.clip(rr(-over, r)); x.clearRect(0, 0, W, H); x.restore();
  x.fillStyle = g; x.fill(band(ring, -over), 'evenodd');
  const rim = Math.max(1, ring * 0.16);
  x.fillStyle = T.ink; x.fill(band(ring + rim * 0.4, ring - rim * 0.6), 'evenodd');
  x.fillStyle = 'rgba(255,255,255,.92)'; x.fill(band(ring - rim * 1.1, ring - rim * 2.4), 'evenodd');
  x.fillStyle = Art.rgba(T.deep, 0.5); x.fill(band(-over + rim * 0.7, -over), 'evenodd');
  const put = (cls, cx, cy, s, rot, draw) => { const pad = 0.2, w = s * (1 + 2 * pad), e = el('div', cls, [Art.sprite(s * k, pad, draw)]); e.style.cssText = `left:${cx - w / 2}px;top:${cy - w / 2}px;width:${w}px;height:${w}px;--r:${rot}deg`; return e; };
  const E = o.ear, P = o.paw, ex = box.x + E * 0.5 + r * 0.42, ey = box.y - ring - E * 0.27;
  const earOf = (x2, s) => Art.ear(x2, s, T, { top: T.p1, low: Art.mix(T.a, '#FFFFFF', 0.36), line: T.ink, width: 7 }), pawOf = (x2, s) => Art.puffy(x2, 'paw', s, '#FFFFFF', T.p2, { line: T.ink, width: 9, shadow: Art.rgba(T.deep, 0.4), shade: Art.rgba(T.a, 0.35) });
  const run = el('div', 'run', [el('i')]), m = Art.surface(W, H), mx = m.getContext('2d');
  mx.fill(band(ring, 0), 'evenodd');
  const url = `url(${m.toDataURL()}) 0 0/100% 100% no-repeat`;
  run.style.webkitMask = run.style.mask = url;
  const inX = o.hang ? P * 0.75 : ring * 0.2, dy = o.hang ? ring + P * 0.4 : H - box.y - box.h - P * 0.7;
  // Bande du haut : la base des oreilles ne descend jamais sur l'image.
  const ears = el('div', 'ew', [put('fe l', ex, ey, E, -13, earOf), put('fe r', 2 * box.x + box.w - ex, ey, E, 13, earOf)]);
  ears.style.height = `${box.y}px`;
  host.replaceChildren(ears, c, run,
    put('fp l', box.x + inX + (o.hang ? 0 : P * 0.3), box.y + box.h + dy, P, -14, pawOf), put('fp r', box.x + box.w - inX - (o.hang ? 0 : P * 0.3), box.y + box.h + dy, P, 14, pawOf));
}
function drawCam(host) {
  const W = innerWidth, H = innerHeight, m = Math.min(W, H);
  if (!m) return;
  // Même géométrie que l'image découpée dans OBS (camframe.rs) et l'aperçu (cam-shape.js).
  const i = clamp3(Art.CAM.inset, m), head = clamp3(Art.CAM.head, m), r = clamp3(Art.CAM.corner, m);
  frame(host, W, H, { x: i, y: i + head, w: W - 2 * i, h: H - 2 * i - head }, { ring: i * 0.62, glow: i * 0.34, r, ear: (head + i * 0.38) * 1.1, paw: m * 0.115, over: Math.max(1, i * 0.22) });
}
function drawPanel(host) {
  const m = +host.dataset.pad * unit() * 10, W = host.offsetWidth, H = host.offsetHeight, u = unit();
  if (W && H) frame(host, W, H, { x: m, y: m, w: W - 2 * m, h: H - 2 * m }, { ring: 11 * u, r: 0, ear: 60 * u, paw: 58 * u, hang: true });
}

// ── Chat : oreilles sur l'en-tête, message coupé retiré ──
function drawEars(host) {
  const s = host.offsetHeight, k = res();
  if (s) host.replaceChildren(...['l', 'r'].map((side) => el('i', side, [Art.sprite(s * k, 0.2, (x, z) => Art.ear(x, z, T, { top: T.p1, low: Art.mix(T.a, '#FFFFFF', 0.3), line: T.ink, width: 8 }))])));
}
function mountChat(box) {
  const trim = () => { while (box.children.length > 1 && box.firstElementChild.offsetTop < 0) box.firstElementChild.remove(); };
  new MutationObserver(trim).observe(box, { childList: true });
  addEventListener('resize', debounce(trim, 160));
  trim();
}

// ── Bandeau : textes toujours entiers ──
function fitBar(bar) {
  const fit = (e, room) => { e.style.fontSize = ''; const n = e.scrollWidth; if (n > room && room > 0) e.style.fontSize = `${(parseFloat(css(e).fontSize) * room * 0.985) / n}px`; };
  const name = bar.querySelector('.ib-name'), rot = bar.querySelector('.ib-rot');
  fit(name, name.clientWidth);
  rot.querySelectorAll('.social').forEach((e) => fit(e, rot.clientWidth));
}

// ── Alertes : le chaton du type d'alerte à gauche, bandeau prune à oreilles à droite ──
// Textes en français, quel que soit l'expéditeur (chat Twitch, LiveSetup).
const KICKER = { sub: 'Nouvel abonné', follow: 'Nouveau follower', tip: 'Nouveau don', raid: 'Raid en approche', bits: 'Cheer / Bits', gift: 'Abonnements offerts' };
const kicker = (kind, k) => (/^resub$|^réabonnement$/i.test(k) ? 'Réabonnement' : /^(sub|abonnement) offert$/i.test(k) ? 'Abonnement offert' : /prolongé/i.test(k) ? 'Abonnement prolongé' : KICKER[kind] || k);
const detail = (t) => t.replace(/^Sub Tier (\d)/i, 'Abonnement niveau $1').replace(/^Sub avec/i, 'Abonnement avec').replace(/mois de sub\b/i, "mois d'abonnement").replace(/\bsubs offerts/i, 'abonnements offerts').replace(/\bsub offert/i, 'abonnement offert').replace(/\braiders? débarquent/i, 'spectateurs débarquent').replace(/un viewer/i, 'un spectateur');
function mountAlerts(card) {
  const ears = card.querySelector('.al-ears');
  let size = '';
  // Un texte long rétrécit au lieu d'être coupé.
  const fit = (s) => { const e = card.querySelector(s); e.style.fontSize = ''; const need = e.scrollWidth, room = e.parentNode.clientWidth * 0.98; if (need > room) e.style.fontSize = `${(parseFloat(css(e).fontSize) * room) / need}px`; };
  function show() {
    const kind = (/\bk-(\w+)/.exec(card.className) || [])[1] || 'sub', set = (s, f) => { const e = card.querySelector(s), t = f(e.textContent); if (t !== e.textContent) e.textContent = t; };
    set('.al-kicker', (t) => kicker(kind, t));
    set('.al-detail', detail);
    card.querySelector('.al-icon').replaceChildren(icon(kind));
    card.classList.toggle('has-msg', !card.querySelector('.al-msg').hidden);
    fit('.al-name');
    fit('.al-detail');
    // Oreilles du bandeau : dessinées à la première alerte (le bandeau n'a pas de taille avant).
    const now = `${innerWidth}x${innerHeight}|${api.theme.accent}`;
    if (now !== size) { size = now; drawEars(ears); }
    if (card.getAttribute('data-test') !== '1' && !/[?&]demo\b/.test(location.search)) noteEvent(kind, card.querySelector('.al-name').textContent);
  }
  if (card.classList.contains('show')) show(); // alerte partie avant le chargement de ce module
  card.addEventListener('ls-alert', (e) => { if (e.detail === 'show') show(); });
}

// ── Mise en place ──
function layout() {
  each('[data-art]', drawArt);
  each('.title', drawTitle);
  each('[data-cam]', drawCam);
  each('[data-frame]', drawPanel);
  each('[data-ears]', drawEars);
  each('.ib', fitBar);
}
colors();
each('.subtitle', drawSubtitle);
// Retour de pause : un titre « Je reviens » montre le chaton dans son carton, sinon le chaton endormi.
each('[data-cat="pause"]', (h) => { const back = /revien|retour|brb/i.test((document.querySelector('.title') || {}).textContent || ''); h.dataset.cat = back ? 'box' : 'sleep'; body.classList.toggle('is-back', back); });
each('[data-cat]', mountCat);
each('[data-floats]', mountFloats);
each('.goal', mountGoal);
each('[data-events]', mountEvents);
each('[data-chat]', mountChat);
each('.cd[data-countdown], .cd[data-countup]', mountDigits);
each('[data-alert]', mountAlerts);
// La police est dans font.css : décodée avant de dessiner les lettres et de mesurer les textes.
try { await Promise.all([document.fonts.load(`700 40px ${FACE}`), document.fonts.load(`500 40px ${FACE}`)]); } catch { /* police de secours */ }
layout();
body.classList.add('ready');
api.on('theme', debounce(() => { colors(); layout(); }, 60));
let seen = `${innerWidth}x${innerHeight}`;
addEventListener('resize', debounce(() => { const now = `${innerWidth}x${innerHeight}`; if (now !== seen) { seen = now; layout(); } }, 160));

// Micro coupé (programme de fond de LiveSetup) : signalé dans le coin du cadre webcam.
const mic = () => body.classList.toggle('mic-off', api.state.mic === false);
api.on('state', mic);
mic();
