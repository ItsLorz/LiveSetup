// LiveSetup — look « Team NGP » : pinceaux, mots géants, logo et mascotte animés, compte à rebours,
// derniers événements, cadre webcam, alertes. Module ES sans dépendance, aucun réseau.
// Tout est dessiné une fois à la taille affichée, puis animé par le compositeur (CSS) : aucune boucle
// permanente, aucun canevas redessiné, donc rien à libérer et 60 i/s même avec un jeu à côté.
const api = window.LiveSetupOverlay, Ink = window.LiveSetupInk, Art = window.NgpArt, Mascot = window.NgpMascot, Neon = window.NgpNeon;
const root = document.documentElement, body = document.body, THUMB = /[?&]thumb\b/.test(location.search);
const unit = () => Math.min(innerWidth, innerHeight) / 1080;
const portrait = () => innerHeight > innerWidth;
const res = () => (THUMB ? 0.5 : Math.min(devicePixelRatio || 1, 1.5));
const debounce = (fn, ms) => { let id = 0; return () => { clearTimeout(id); id = setTimeout(fn, ms); }; };
const el = (tag, cls = '', inner = []) => { const e = document.createElement(tag); e.className = cls; e.append(...inner); return e; };
const $all = (s) => [...document.querySelectorAll(s)];
const each = (s, fn) => $all(s).forEach(fn);
const image = (src) => { const i = new Image(); i.alt = ''; i.decoding = 'async'; i.src = src; return i; };
const css = (e) => getComputedStyle(e);

// Police choisie dans LiveSetup : elle remplace celle des titres ; « Segoe UI » (réglage d'origine)
// laisse la police du look.
const chosen = css(root).getPropertyValue('--font').split(',')[0].replace(/["']/g, '').trim();
if (chosen && chosen !== 'Segoe UI') root.style.setProperty('--display', 'var(--font)');
const face = () => (chosen && chosen !== 'Segoe UI' ? `"${chosen}", "Segoe UI"` : 'Bahnschrift, "Arial Narrow", "Segoe UI"');

function colors() {
  const { accent, accent2 } = api.theme;
  if (/^#[0-9a-f]{6}$/i.test(accent) && /^#[0-9a-f]{6}$/i.test(accent2)) root.style.setProperty('--mid', Art.mid(accent, accent2));
}

// ── Masque : la forme du canevas, remplie par le dégradé qui coule derrière ──
function masked(canvas) {
  const m = el('div', 'mk', [el('b')]), url = `url(${canvas.toDataURL()})`;
  canvas.width = canvas.height = 1; // rend la mémoire du dessin
  m.style.cssText = `-webkit-mask:${url} 0 0/100% 100% no-repeat;mask:${url} 0 0/100% 100% no-repeat`;
  return m;
}
const erase = (x, draw) => { x.save(); x.globalCompositeOperation = 'destination-out'; draw(); x.restore(); };

// ── Coups de pinceau : un grand geste, un second plus sec par-dessus, des gouttes ──
function drawBrush(host) {
  const k = res(), w = Math.round(host.offsetWidth * k), h = Math.round(host.offsetHeight * k), seed = +host.dataset.brush;
  if (!w || !h) return;
  const u = unit() * k, c = Ink.surface(w, h), x = c.getContext('2d'), thin = h < 90 * u;
  const a = Ink.stroke(w, Math.round(h * (thin ? 0.9 : 0.8)), u, { seed, dry: thin ? 0.6 : 0.4, head: 60, lip: thin ? 0.2 : 0.13 });
  x.drawImage(a, 0, h * 0.06);
  if (!thin) {
    const b = Ink.stroke(Math.round(w * 0.9), Math.round(h * 0.42), u, { seed: seed + 9, dry: 0.75, head: 40, lip: 0.24 });
    x.drawImage(b, w * 0.1, h * 0.58);
    // Traces sèches : le fond réapparaît par endroits, comme une vraie peinture.
    erase(x, () => { x.globalAlpha = 0.9; x.drawImage(Ink.stroke(Math.round(w * 0.6), Math.round(h * 0.12), u, { seed: seed + 5, dry: 0.95, head: 60, lip: 0.4 }), w * 0.3, h * 0.3); });
    Ink.splatter(x, { n: 70, seed: seed + 2, x: w * 0.55, y: 0, w: w * 0.45, h, r0: 1.2 * u, r1: 11 * u, color: '#fff', stretch: 2.2 });
    Ink.splatter(x, { n: 30, seed: seed + 3, x: 0, y: h * 0.7, w: w * 0.8, h: h * 0.3, r0: u, r1: 7 * u, color: '#fff' });
  }
  host.replaceChildren(el('div', 'in', [masked(c)]));
}

// ── Mots géants, mangés par le pinceau ──
function drawWord(host) {
  const k = res() * 0.8, w = Math.round(host.offsetWidth * k), h = Math.round(host.offsetHeight * k), u = unit() * k, text = host.dataset.wm;
  if (!w || !h) return;
  const c = Ink.surface(w, h), x = c.getContext('2d');
  x.font = `700 ${h}px ${face()}`;
  x.fontStretch = 'condensed';
  const m = x.measureText(text), tall = m.actualBoundingBoxAscent;
  // Lettres étirées à la hauteur du cadre, sur 88 % de la longueur.
  x.save();
  x.scale(Math.min((w * 0.88) / m.width, (h * 0.96) / tall * 1.25), (h * 0.96) / tall);
  x.fillStyle = '#fff';
  x.fillText(text, 0, tall);
  x.restore();
  erase(x, () => {
    const cut = (sx, sy, sw, sh, seed, dry, rot) => { x.save(); x.translate(sx * w, sy * h); x.rotate(rot); x.drawImage(Ink.stroke(Math.round(sw * w), Math.round(sh * h), u, { seed, dry, head: 50, lip: 0.3 }), 0, 0); x.restore(); };
    cut(-0.02, 0.74, 0.5, 0.3, 61, 0.8, -0.05);
    cut(0.46, 0.02, 0.6, 0.2, 71, 0.9, 0.06);
    cut(0.3, 0.46, 0.55, 0.1, 83, 0.95, -0.04);
    Ink.splatter(x, { n: 120, seed: 9, x: 0, y: 0, w: w * 0.95, h, r0: u, r1: 9 * u, color: '#000', stretch: 2 });
  });
  Ink.splatter(x, { n: 60, seed: 19, x: w * 0.5, y: h * 0.1, w: w * 0.5, h: h * 0.8, r0: u, r1: 9 * u, color: '#fff', stretch: 2 });
  host.replaceChildren(el('div', 'in', [masked(c)]));
}

// ── Titre : « a / b » = une ligne chacun ; sinon, coupé au mieux en deux. Dernière ligne en dégradé. ──
function lines(text) {
  const parts = text.split('/').map((s) => s.trim()).filter(Boolean);
  if (parts.length > 1) return parts.slice(0, 3);
  // Une ponctuation seule reste collée au mot précédent (« Merci ! »).
  const words = text.trim().split(/\s+/).reduce((a, v) => { if (a.length && /^[!?:;…»]+$/.test(v)) a[a.length - 1] += '\u00a0' + v; else a.push(v); return a; }, []);
  if (words.length < 2 || text.length < 9) return [words.join(' ')];
  let best = null, score = Infinity;
  for (let i = 1; i < words.length; i++) { const p = [words.slice(0, i).join(' '), words.slice(i).join(' ')], s = Math.max(p[0].length, p[1].length); if (s < score) { score = s; best = p; } }
  return best;
}
function drawTitle(h) {
  const text = (h.dataset.text = h.dataset.text || h.textContent.trim().replace(/\s+/g, ' '));
  if (!text) return;
  h.style.setProperty('--k1', 1);
  const keep = h.hasAttribute('data-keep'), rows = (keep ? [text] : lines(text)).map((t, i) => { const l = el('span', 'ln', [t]); l.style.setProperty('--i', i); return l; });
  h.replaceChildren(...rows);
  const need = Math.max(...rows.map((r) => r.offsetWidth));
  if (need > h.clientWidth) h.style.setProperty('--k1', Math.max(0.3, (h.clientWidth / need) * 0.995).toFixed(3));
  // Le dégradé qui coule passe dans les lettres de la dernière ligne.
  const last = rows[rows.length - 1], s = css(last), size = parseFloat(s.fontSize), k = THUMB ? 0.6 : 1.25, pad = [0.06 * size, 0.02 * size];
  const c = Ink.surface(Math.ceil((last.offsetWidth + 2 * pad[0]) * k), Math.ceil((last.offsetHeight + 2 * pad[1]) * k)), x = c.getContext('2d');
  x.scale(k, k);
  x.font = `700 ${size}px ${face()}`;
  x.fontStretch = 'condensed';
  x.letterSpacing = s.letterSpacing;
  x.textBaseline = 'alphabetic';
  const f = x.measureText('H'), box = last.offsetHeight + 2 * pad[1];
  x.fillText(last.textContent.toLocaleUpperCase('fr'), pad[0], box / 2 + (f.fontBoundingBoxAscent - f.fontBoundingBoxDescent) / 2);
  last.classList.add('g');
  last.append(masked(c));
}

// Texte sous le titre : étiquette s'il est court, phrase sinon. « a / b » sur l'écran de fin : b annonce
// le prochain live.
function drawSubtitle(p) {
  let text = (p.dataset.text = p.dataset.text || p.textContent.trim());
  const next = document.querySelector('[data-nextlive]');
  if (p.hasAttribute('data-next') && next) {
    const i = text.indexOf(' / ');
    if (i >= 0) { next.querySelector('b').textContent = text.slice(i + 3).trim(); next.hidden = false; text = text.slice(0, i).trim(); }
  }
  p.textContent = text;
  p.classList.toggle('long', text.length > 34);
}

// ── Logo et mascotte ──
function mountLogo(host) {
  const mask = `url(${Art.logo})`, sheen = el('div', 'sheen', [el('i')]);
  sheen.style.cssText = `-webkit-mask:${mask} 0 0/100% 100% no-repeat;mask:${mask} 0 0/100% 100% no-repeat`;
  host.replaceChildren(el('div', 'halo', [el('i'), el('i'), el('i')]), el('div', 'fl', [image(Art.logo), sheen]));
}
async function mountMascot(host) {
  if (!Mascot) return;
  const img = image(Mascot.src);
  await img.decode();
  // Marge autour du dessin : le halo dépasse de la silhouette. Même part sur chaque côté, en px.
  const paint = () => {
    const w0 = host.offsetWidth, h0 = host.offsetHeight, k = Math.min(THUMB ? 0.4 : 1, 1500 / w0), pad = Math.round(w0 * 0.03);
    if (!w0) return;
    const W = Math.round((w0 + 2 * pad) * k), H = Math.round((h0 + 2 * pad) * k), P = pad * k, u = unit() * k;
    host.style.setProperty('--px', `${-pad}px`);
    // Contour lumineux d'un côté : silhouette moins elle-même décalée, plus un halo dehors.
    const rim = (color, dx, dy, cls) => {
      const s = Ink.surface(W, H), a = s.getContext('2d'), put = (x, X, Y) => x.drawImage(img, P + X, P + Y, w0 * k, h0 * k);
      put(a, 0, 0);
      erase(a, () => put(a, dx * 6 * u, dy * 6 * u));
      a.globalCompositeOperation = 'source-in'; a.fillStyle = color; a.fillRect(0, 0, W, H);
      const o = el('canvas', `rim ${cls}`); o.width = W; o.height = H;
      const x = o.getContext('2d');
      x.save(); x.shadowColor = color; x.shadowBlur = 26 * u; x.shadowOffsetX = -dx * 9 * u + 4 * W; x.shadowOffsetY = -dy * 6 * u; put(x, -4 * W, 0); put(x, -4 * W, 0); x.restore();
      erase(x, () => put(x, 0, 0));
      x.shadowColor = color; x.shadowBlur = 9 * u; x.drawImage(s, 0, 0); x.shadowBlur = 0; x.drawImage(s, 0, 0);
      s.width = s.height = 1;
      return o;
    };
    const sheen = el('div', 'sheen', [el('i')]);
    sheen.style.cssText = `-webkit-mask:url(${Mascot.src}) 0 0/100% 100% no-repeat;mask:url(${Mascot.src}) 0 0/100% 100% no-repeat`;
    host.replaceChildren(el('div', 'aura', [el('i'), el('i')]), el('div', 'bd3', [rim(api.theme.accent, 1, 0.35, 'r1'), rim(api.theme.accent2, -1, 0.35, 'r2'), img, el('div', 'eye'), sheen]));
    // Les contours passent au-dessus du dessin pour rester visibles sur le trait noir.
    const b = host.lastChild; b.prepend(img);
  };
  paint();
  api.on('theme', debounce(paint, 120));
  addEventListener('resize', debounce(paint, 200));
}
function mountEmbers(host) {
  const r = Ink.random(5), n = THUMB ? 12 : document.querySelector('[data-mascot]') ? 40 : 24, from = portrait() ? 0 : 38;
  host.replaceChildren(...Array.from({ length: n }, (_, i) => {
    const e = el('i'), big = r() < 0.16, d = 6 + 8 * r();
    e.style.cssText = `--x:${(from * (i % 4 ? 1 : 0) + r() * (100 - from)).toFixed(1)}%;--s:${(big ? 1.5 + 1.1 * r() : 0.45 + 0.7 * r()).toFixed(2)}rem;--c:var(--${['accent', 'mid', 'accent-2'][i % 3]});--m:${((r() - 0.4) * 16).toFixed(1)}rem;--d:${d.toFixed(1)}s;--o:${(-d * r()).toFixed(1)}s`;
    return e;
  }));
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
        const t = { duration: 340, easing: 'cubic-bezier(.3, 0, .1, 1)', fill: 'both' };
        next.animate([{ transform: 'translateY(88%)', opacity: 0 }, { transform: 'none', opacity: 1 }], t);
        old.forEach((o) => { o.animate([{ transform: 'none', opacity: 1 }, { transform: 'translateY(-88%)', opacity: 0 }], t).onfinish = () => o.remove(); });
      });
    }
    was = txt;
  };
  box.querySelector('.cd-n').append(wrap);
  sync();
  new MutationObserver(sync).observe(box, { childList: true, characterData: true, subtree: true, attributes: false });
}

// ── Barre d'objectif : bloc logo ; « subs » s'écrit « abonnés » dans ce look 100 % français ──
function mountGoal(g) {
  const fr = (g.dataset.title || '').replace(/\bsubs?\b/gi, 'abonnés');
  g.dataset.title = fr;
  g.querySelector('.goal-t').textContent = fr;
  g.prepend(el('span', 'goal-ic', [image(Art.logo)]));
}

// ── Derniers événements : la page des alertes les note, les écrans les affichent. Jamais de faux en live. ──
const KEY = 'livesetup.ngp.events';
const PATHS = {
  sub: 'M2.5 18.5 1 6.2l6 4.2L12 3l5 7.4 6-4.2-1.5 12.3zM3 20h18v2.2H3z',
  gift: 'M20 7h-2.2A3 3 0 0 0 12 4a3 3 0 0 0-5.8 3H4a1 1 0 0 0-1 1v3h18V8a1 1 0 0 0-1-1zM9 7a1 1 0 1 1 1-1v1zm5 0V6a1 1 0 1 1 1 1zM4 13v7a1 1 0 0 0 1 1h6v-8zm9 8h6a1 1 0 0 0 1-1v-7h-7z',
  raid: 'M13.8 1 4 13.6h6.2L8.2 23 20 9.4h-6.6z',
  bits: 'M6.4 3h11.2L23 9.2 12 22 1 9.2zm.9 2.4L4.4 8.7h4L10 5.4zm9.4 0H14l1.6 3.3h4zM12 6l-1.4 2.7h2.8zM8.6 10.6H4.8l5 5.9zm6.8 0h3.8l-5 5.9zm-4.6 0L12 17.2l1.2-6.6z',
  follow: 'M12 21s-8.5-5.4-8.5-11.6A4.9 4.9 0 0 1 12 6.2a4.9 4.9 0 0 1 8.5 3.2C20.5 15.6 12 21 12 21z',
};
const icon = (kind) => { const s = new DOMParser().parseFromString('<svg viewBox="0 0 24 24"/>', 'text/html').body.firstChild, p = document.createElementNS(s.namespaceURI, 'path'); p.setAttribute('d', PATHS[kind] || PATHS.sub); s.append(p); return s; };
const SHORT = { sub: 'Abonné', gift: 'Abonnements offerts', raid: 'Raid', bits: 'Bits', follow: 'Follower' };
const DEMO = [{ k: 'sub', n: 'Kaelyn' }, { k: 'follow', n: 'Lunaa' }, { k: 'raid', n: 'StreamerAmi' }];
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

// ── Cadres néon (neon.js) : webcam, puis écran partagé et chat de la scène de discussion ──
const sharp = () => (THUMB ? 0.5 : Math.max(1, Math.min(devicePixelRatio || 1, 2)));
function drawCam(host) {
  if (innerWidth && innerHeight) Neon.frame(host, innerWidth, innerHeight, api.theme, { density: sharp() });
}
function drawPanel(host) {
  const w = host.offsetWidth, h = host.offsetHeight, tall = host.dataset.frame === 'tall';
  if (w && h) Neon.frame(host, w, h, api.theme, { density: sharp(), k: (tall ? 0.36 : 0.75) * unit(), word: false, flames: false, fill: tall });
}

// ── Plaque du pseudo : mascotte, bord en dégradé qui coule, textes toujours entiers ──
let bust = null;
async function drawPlate(bar) {
  if (!bust) bust = image(Neon.BUST);
  await bust.decode();
  bar.querySelectorAll('.ib-back, .ib-bust, .ib-edge, .ib-clip').forEach((e) => e.remove());
  const w = innerWidth, h = innerHeight, plate = w / h <= 10;
  if (!w || !h) return;
  if (plate) {
    const p = Neon.plate(w, h, api.theme, bust, sharp()), edge = el('div', 'ib-edge', [masked(p.edge)]), clip = el('div', 'ib-clip', [p.bust]);
    bar.style.setProperty('--u', `${p.u}px`);
    clip.style.bottom = `${p.foot}px`;
    bar.prepend(p.back, edge, clip);
  } else {
    // Bande étroite : le buste de la mascotte, à la place du logo.
    const clip = el('div', 'ib-clip', [image(Neon.BUST)]);
    bar.prepend(clip);
  }
  bar.classList.toggle('plate', plate);
  const fit = (e, room) => { e.style.fontSize = ''; const n = e.scrollWidth; if (n > room && room > 0) e.style.fontSize = `${(parseFloat(css(e).fontSize) * room * 0.985) / n}px`; };
  const name = bar.querySelector('.ib-name'), rot = bar.querySelector('.ib-rot');
  name.style.fontSize = '';
  if (plate) fit(name, name.clientWidth);
  rot.querySelectorAll('.social').forEach((e) => fit(e, rot.clientWidth));
}

// ── Chat : un message coupé par l'en-tête s'en va, seuls les messages entiers restent ──
function mountChat(box) {
  const trim = () => { while (box.children.length > 1 && box.firstElementChild.offsetTop < 0) box.firstElementChild.remove(); };
  new MutationObserver(trim).observe(box, { childList: true });
  addEventListener('resize', debounce(trim, 160));
  trim();
}

// ── Alertes ──
// Textes en français, quel que soit l'expéditeur (chat Twitch, LiveSetup).
const KICKER = { sub: 'Nouvel abonné', follow: 'Nouveau follower', raid: 'Raid en approche', bits: 'Don de bits', gift: 'Abonnements offerts' };
const kicker = (kind, k) => (/^resub$/i.test(k) ? 'Réabonnement' : /^sub offert$/i.test(k) ? 'Abonnement offert' : /prolongé/i.test(k) ? 'Abonnement prolongé' : KICKER[kind] || k);
const detail = (t) => t.replace(/^Sub Tier (\d)/i, 'Abonnement niveau $1').replace(/^Sub avec/i, 'Abonnement avec').replace(/mois de sub\b/i, "mois d'abonnement").replace(/\bsubs offerts/i, 'abonnements offerts').replace(/\bsub offert/i, 'abonnement offert').replace(/\braiders? débarquent/i, 'spectateurs débarquent').replace(/un viewer/i, 'un spectateur');
function mountAlerts(card) {
  const name = card.querySelector('.al-name'), bk = card.querySelector('.al-bk .mk'), dk = card.querySelector('.al-dk canvas'), px = card.querySelector('.al-px'), hero = card.querySelector('.al-hero'), sh = card.querySelector('.al-sh');
  let size = '';
  // Les deux pinceaux : calculés une fois par taille, réutilisés par toutes les alertes.
  function brushes() {
    const W = innerWidth, H = innerHeight, key = `${W}x${H}|${api.theme.bg}`;
    if (key === size || !W || !H) return;
    size = key;
    const k = Math.min(devicePixelRatio || 1, 1.5), u = (Math.max(W * 0.4, H) / 330) * k, w = Math.round(W * 0.97 * k), h = Math.round(H * 0.77 * k);
    const c = Ink.stroke(w, h, u, { seed: 12, dry: 0.3, head: 26, lip: 0.1 }), x = c.getContext('2d');
    Ink.splatter(x, { n: 34, seed: 4, x: w * 0.78, y: h * 0.05, w: w * 0.21, h: h * 0.9, r0: 0.8 * u, r1: 6 * u, color: '#fff', stretch: 2.6 });
    const m = masked(c);
    bk.style.cssText = m.style.cssText;
    bk.replaceChildren(el('b'));
    const s = Ink.stroke(Math.round(W * 0.915 * k), Math.round(H * 0.62 * k), u, { seed: 31, dry: 0.16, head: 16, lip: 0.08, color: [255, 255, 255] }), g = s.getContext('2d');
    g.globalCompositeOperation = 'source-in';
    const f = g.createLinearGradient(0, 0, s.width, s.height);
    f.addColorStop(0, '#1b1f36'); f.addColorStop(0.45, '#0b0d17'); f.addColorStop(1, '#14172a');
    g.fillStyle = f; g.fillRect(0, 0, s.width, s.height);
    g.globalCompositeOperation = 'source-atop';
    const r = Ink.random(3);
    for (let i = 0; i < 70; i++) { g.fillStyle = `rgba(255,255,255,${0.015 + 0.04 * r()})`; g.fillRect(r() * s.width, r() * s.height, s.width * (0.1 + 0.4 * r()), (0.5 + 1.6 * r()) * u); }
    dk.width = s.width; dk.height = s.height;
    dk.getContext('2d').drawImage(s, 0, 0);
    // Le reflet qui balaie ne sort pas du pinceau noir.
    const on = `url(${s.toDataURL()}) 0 0/100% 100% no-repeat`;
    sh.style.webkitMask = on;
    sh.style.mask = on;
    s.width = s.height = 1;
  }
  // Éclats de peinture projetés à l'impact.
  const r = Ink.random(21);
  px.replaceChildren(...Array.from({ length: 22 }, (_, i) => {
    const e = el('i'), a = r() * Math.PI * 2, d = 4 + 10 * r();
    e.style.cssText = `--x:${8 + 14 * r() + (i % 3 ? 0 : 60 * r())}%;--y:${30 + 45 * r()}%;--s:${(0.25 + 0.7 * r() * r()).toFixed(2)}em;--c:var(--${['accent', 'mid', 'accent-2'][i % 3]});--r:${Math.round(r() * 180)}deg;--dx:${(Math.cos(a) * d).toFixed(1)}em;--dy:${(Math.sin(a) * d * 0.6).toFixed(1)}em`;
    return e;
  }));
  if (hero && Mascot) hero.append(image(Mascot.src));

  function show() {
    const kind = (/\bk-(\w+)/.exec(card.className) || [])[1] || 'sub', set = (s, f) => { const e = card.querySelector(s), t = f(e.textContent); if (t !== e.textContent) e.textContent = t; };
    brushes();
    set('.al-kicker', (t) => kicker(kind, t));
    set('.al-detail', detail);
    card.querySelector('.al-icon').replaceChildren(kind === 'follow' ? image(Art.logo) : icon(kind));
    card.classList.toggle('has-msg', !card.querySelector('.al-msg').hidden);
    // Un pseudo long rétrécit au lieu d'être coupé.
    name.style.fontSize = '';
    const need = name.offsetWidth, room = name.parentNode.clientWidth * 0.97;
    if (need > room) name.style.fontSize = `${(parseFloat(css(name).fontSize) * room) / need}px`;
    if (card.getAttribute('data-test') !== '1' && !/[?&]demo\b/.test(location.search)) noteEvent(kind, name.textContent);
  }
  brushes();
  if (card.classList.contains('show')) show(); // alerte partie avant le chargement de ce module
  card.addEventListener('ls-alert', (e) => { if (e.detail === 'show') show(); });
  addEventListener('resize', debounce(brushes, 160));
}

// ── Mise en place ──
function layout() {
  each('[data-brush]', drawBrush);
  each('[data-wm]', drawWord);
  each('.title', drawTitle);
  each('[data-cam]', drawCam);
  each('[data-frame]', drawPanel);
  each('.ib', drawPlate);
}
colors();
each('.subtitle', drawSubtitle);
layout();
each('[data-logo]', mountLogo);
each('[data-mascot]', mountMascot);
each('[data-embers]', mountEmbers);
each('.cd[data-countdown], .cd[data-countup]', mountDigits);
each('.goal', mountGoal);
each('[data-events]', mountEvents);
each('[data-chat]', mountChat);
each('[data-alert]', mountAlerts);
// Couleurs changées à chaud : le dégradé suit tout seul (variables CSS), seuls les cadres et la plaque sont redessinés.
api.on('theme', () => { colors(); each('[data-cam]', drawCam); each('[data-frame]', drawPanel); each('.ib', drawPlate); });
let seen = `${innerWidth}x${innerHeight}`;
addEventListener('resize', debounce(() => { const now = `${innerWidth}x${innerHeight}`; if (now !== seen) { seen = now; layout(); } }, 160));

// Micro coupé (programme de fond de LiveSetup) : signalé dans le coin du cadre webcam.
const mic = () => body.classList.toggle('mic-off', api.state.mic === false);
api.on('state', mic);
mic();
