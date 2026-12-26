/* LiveSetup — fabrique le Stinger d'OBS sur ce PC : WebM VP9 60 i/s avec vraie transparence.
   Tourne dans un Worker (l'interface reste fluide), une fois par look, couleurs et format.

   La transparence d'un WebM est une seconde vidéo VP9 en niveaux de gris, rangée à côté de chaque
   image (BlockAdditional n° 1, piste marquée AlphaMode = 1). C'est ce que lisent OBS et Chromium.
   Les deux vidéos sont encodées par WebCodecs, puis assemblées ici : aucun outil externe, aucun
   téléchargement. Message reçu : { id, w, h, colors } → { bytes } ou { error }. */
'use strict';
importScripts('stinger.js', 'ink.js', 'ribbon.js', 'ink-slash.js', 'holo-wave.js', 'ngp-art.js', 'brush-slash.js', 'girly-art.js', 'paw-bloom.js');

// ── WebM (EBML) ───────────────────────────────────────────────────────────
const bytes = (n) => { const o = []; do { o.unshift(n & 255); n = Math.floor(n / 256); } while (n > 0); return o; };
const uint = (n) => new Uint8Array(bytes(n));
const text = (s) => new TextEncoder().encode(s);
function join(parts) {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}
function el(id, ...body) {
  const data = join(body), size = new Uint8Array(8);
  // Taille sur 8 octets : 0x01 puis 56 bits.
  let n = data.length;
  for (let i = 7; i > 0; i--) { size[i] = n & 255; n = Math.floor(n / 256); }
  size[0] = 1;
  return join([new Uint8Array(bytes(id)), size, data]);
}
function float64(v) { const b = new Uint8Array(8); new DataView(b.buffer).setFloat64(0, v); return b; }

const TICK_US = 100; // horloge du fichier : 0,1 ms, pour un 60 i/s régulier
function webm(w, h, color, alpha, frameUs) {
  const ticks = (i) => Math.round((i * frameUs) / TICK_US);
  const groups = color.map((c, i) => {
    const t = ticks(i), block = [new Uint8Array([0x81, t >> 8, t & 255, 0]), c.data];
    const more = el(0x75a1, el(0xa6, el(0xee, uint(1)), el(0xa5, alpha[i].data)));
    const ref = i ? [el(0xfb, new Uint8Array(((d) => [(d >> 8) & 255, d & 255])(ticks(i - 1) - t)))] : [];
    return el(0xa0, el(0xa1, ...block), more, el(0x9b, uint(ticks(i + 1) - t)), ...ref);
  });
  return join([
    el(0x1a45dfa3, el(0x4286, uint(1)), el(0x42f7, uint(1)), el(0x42f2, uint(4)), el(0x42f3, uint(8)), el(0x4282, text('webm')), el(0x4287, uint(4)), el(0x4285, uint(2))),
    el(0x18538067,
      el(0x1549a966, el(0x2ad7b1, uint(TICK_US * 1000)), el(0x4489, float64(ticks(color.length))), el(0x4d80, text('LiveSetup')), el(0x5741, text('LiveSetup'))),
      el(0x1654ae6b, el(0xae,
        el(0xd7, uint(1)), el(0x73c5, uint(1)), el(0x83, uint(1)), el(0x9c, uint(0)), el(0x86, text('V_VP9')), el(0x23e383, uint(Math.round(frameUs * 1000))), el(0x55ee, uint(1)),
        el(0xe0, el(0xb0, uint(w)), el(0xba, uint(h)), el(0x53c0, uint(1)),
          el(0x55b0, el(0x55b1, uint(1)), el(0x55b9, uint(1)), el(0x55ba, uint(1)), el(0x55bb, uint(1)))))),
      el(0x1f43b675, el(0xe7, uint(0)), ...groups)),
  ]);
}

// ── Encodage ──────────────────────────────────────────────────────────────
async function encoder(w, h, bitrate, fps) {
  const chunks = [];
  let failed = null;
  const enc = new VideoEncoder({
    output: (c) => { const data = new Uint8Array(c.byteLength); c.copyTo(data); chunks.push({ data, key: c.type === 'key' }); },
    error: (e) => { failed = e; },
  });
  const base = { codec: 'vp09.00.41.08', width: w, height: h, bitrate, framerate: fps, latencyMode: 'quality', bitrateMode: 'variable' };
  // Logiciel d'abord : même résultat sur tous les PC, et la carte graphique reste au jeu.
  const configs = [{ ...base, hardwareAcceleration: 'prefer-software' }, base];
  let config = null;
  for (const c of configs) if (!config && (await VideoEncoder.isConfigSupported(c)).supported) config = c;
  if (!config) throw new Error('encodeur VP9 indisponible');
  enc.configure(config);
  return {
    chunks,
    async push(data, i, us) {
      if (failed) throw failed;
      while (enc.encodeQueueSize > 3) await new Promise((r) => setTimeout(r, 2));
      const f = new VideoFrame(data, { format: 'I420', codedWidth: w, codedHeight: h, timestamp: Math.round(i * us), duration: Math.round(us), colorSpace: { matrix: 'bt709', primaries: 'bt709', transfer: 'bt709', fullRange: false } });
      enc.encode(f, { keyFrame: i === 0 });
      f.close();
    },
    async end() {
      await enc.flush();
      enc.close();
      if (failed) throw failed;
      return chunks;
    },
  };
}

// RVBA → deux images I420 : couleur (BT.709, plage limitée) et transparence (Y = alpha brut).
function split(px, w, h, fill, color, alpha) {
  const n = w * h, cw = w >> 1, U = n, V = n + (n >> 2);
  const [fr, fg, fb] = fill;
  for (let y = 0; y < h; y += 2) {
    for (let x = 0; x < w; x += 2) {
      let r4 = 0, g4 = 0, b4 = 0;
      for (let k = 0; k < 4; k++) {
        const p = (y + (k >> 1)) * w + x + (k & 1), i = p * 4, a = px[i + 3];
        // Pixel vide : couleur du bord, pour que la compression ne bave pas en noir sur les bords.
        const r = a ? px[i] : fr, g = a ? px[i + 1] : fg, b = a ? px[i + 2] : fb;
        alpha[p] = a;
        color[p] = 16.5 + 0.1826 * r + 0.6142 * g + 0.062 * b;
        r4 += r; g4 += g; b4 += b;
      }
      const c = (y >> 1) * cw + (x >> 1);
      color[U + c] = 128.5 + (-0.1006 * r4 - 0.3386 * g4 + 0.4392 * b4) / 4;
      color[V + c] = 128.5 + (0.4392 * r4 - 0.3989 * g4 - 0.0403 * b4) / 4;
    }
  }
}

async function build({ id, w, h, colors }) {
  const { frames: FRAMES, fps: FPS, draw, edge, load } = Stinger.get(id), us = 1e6 / FPS;
  if (load) await load();
  const ctx = new OffscreenCanvas(w, h).getContext('2d', { willReadFrequently: true });
  const color = new Uint8Array((w * h * 3) / 2), alpha = new Uint8Array((w * h * 3) / 2).fill(128);
  const fill = [1, 3, 5].map((i) => parseInt(edge(colors).substr(i, 2), 16));
  const [ec, ea] = [await encoder(w, h, 14e6, FPS), await encoder(w, h, 7e6, FPS)];
  for (let i = 0; i < FRAMES; i++) {
    // Première et dernière images : entièrement transparentes, aucun saut avant ou après.
    draw(ctx, w, h, i / (FRAMES - 1), colors);
    split(ctx.getImageData(0, 0, w, h).data, w, h, fill, color, alpha);
    await ec.push(color, i, us);
    await ea.push(alpha, i, us);
  }
  const [c, a] = [await ec.end(), await ea.end()];
  if (c.length !== FRAMES || a.length !== FRAMES || !c[0].key || !a[0].key) throw new Error(`images encodées : ${c.length} et ${a.length} sur ${FRAMES}`);
  return webm(w, h, c, a, us);
}

self.onmessage = async (e) => {
  try {
    const out = await build(e.data);
    self.postMessage({ bytes: out }, [out.buffer]);
  } catch (err) {
    self.postMessage({ error: String((err && err.message) || err) });
  }
};
