// LiveSetup — écrit un fichier TrueType à partir de contours. Partagé par make-wide-font.mjs et
// make-bubble-font.mjs. Contours en lignes droites ; plein = sens horaire.
const UPM = 1000;
const u16 = (v) => [(v >> 8) & 255, v & 255], u32 = (v) => [(v >>> 24) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255];

// glyphs : [{ ch, w, c: contours }], le premier est le glyphe absent (ch: null). Les minuscules reprennent les capitales.
export function trueType(glyphs, { name, weight, half, CAP, ASC, DESC }) {
  const map = new Map();
  glyphs.forEach((g, i) => {
    if (!g.ch) return;
    const c = g.ch.codePointAt(0), low = g.ch.toLowerCase();
    map.set(c, i);
    if (low.length === 1 && low !== g.ch) map.set(low.codePointAt(0), i);
  });
  for (const [a, b] of [['’', "'"], ['‘', "'"], ['“', '"'], ['”', '"'], ['‑', '-'], ['‚', ',']]) map.set(a.codePointAt(0), map.get(b.codePointAt(0)));

  // glyf + loca + hmtx
  const glyf = [], loca = [0], hmtx = [];
  let maxPts = 0, maxCt = 0;
  const all = [Infinity, Infinity, -Infinity, -Infinity];
  for (const g of glyphs) {
    const pts = g.c.flat();
    let xMin = 0;
    if (pts.length) {
      const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]), bb = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
      xMin = bb[0];
      bb.forEach((v, i) => { all[i] = i < 2 ? Math.min(all[i], v) : Math.max(all[i], v); });
      const out = [...u16(g.c.length), ...bb.flatMap((v) => u16(v & 0xffff))];
      let end = -1;
      for (const c of g.c) { end += c.length; out.push(...u16(end)); }
      out.push(0, 0);
      // Coordonnées en un octet quand c'est possible : police plus légère.
      const flags = [], xb = [], yb = [];
      let px = 0, py = 0;
      for (const [x, y] of pts) {
        let f = 1;
        const dx = x - px, dy = y - py;
        if (dx === 0) f |= 16; else if (Math.abs(dx) < 256) { f |= 2 | (dx > 0 ? 16 : 0); xb.push(Math.abs(dx)); } else xb.push(...u16(dx & 0xffff));
        if (dy === 0) f |= 32; else if (Math.abs(dy) < 256) { f |= 4 | (dy > 0 ? 32 : 0); yb.push(Math.abs(dy)); } else yb.push(...u16(dy & 0xffff));
        flags.push(f);
        px = x; py = y;
      }
      out.push(...flags, ...xb, ...yb);
      while (out.length % 4) out.push(0);
      glyf.push(...out);
      maxPts = Math.max(maxPts, pts.length);
      maxCt = Math.max(maxCt, g.c.length);
    }
    loca.push(glyf.length);
    hmtx.push(...u16(g.w), ...u16(xMin & 0xffff));
  }
  // cmap format 4 : un segment par suite de codes consécutifs vers des glyphes quelconques.
  const codes = [...map.keys()].sort((a, b) => a - b), segs = [];
  for (const c of codes) { const s = segs[segs.length - 1]; if (s && c === s.e + 1) { s.e = c; s.g.push(map.get(c)); } else segs.push({ s: c, e: c, g: [map.get(c)] }); }
  segs.push({ s: 0xffff, e: 0xffff, g: null });
  const n = segs.length, ids = [], ro = [];
  segs.forEach((s, i) => { if (!s.g) { ro.push(0); return; } ro.push(2 * (n - i) + 2 * ids.length); ids.push(...s.g); });
  const log = Math.floor(Math.log2(n)), sr = 2 * 2 ** log;
  const sub4 = [...u16(2 * n), ...u16(sr), ...u16(log), ...u16(2 * n - sr), ...segs.flatMap((s) => u16(s.e)), 0, 0, ...segs.flatMap((s) => u16(s.s)), ...segs.flatMap((s) => u16(s.g ? 0 : 1)), ...ro.flatMap(u16), ...ids.flatMap(u16)];
  const cmap = [...u16(0), ...u16(1), ...u16(3), ...u16(1), ...u32(12), ...u16(4), ...u16(sub4.length + 6), 0, 0, ...sub4];
  const names = [[1, name], [2, weight >= 700 ? 'Bold' : 'Regular'], [3, `${name} ${weight}`], [4, `${name} ${weight}`], [5, 'Version 1.0'], [6, `${name.replace(/ /g, '')}-${weight}`]];
  const str = names.map(([, v]) => [...v].flatMap((c) => u16(c.charCodeAt(0))));
  let off = 0;
  const nameT = [...u16(0), ...u16(names.length), ...u16(6 + 12 * names.length), ...names.flatMap(([id], i) => { const r = [...u16(3), ...u16(1), ...u16(0x409), ...u16(id), ...u16(str[i].length), ...u16(off)]; off += str[i].length; return r; }), ...str.flat()];
  const s16 = (v) => u16(v & 0xffff), avg = Math.round(glyphs.reduce((s, g) => s + g.w, 0) / glyphs.length), maxW = Math.max(...glyphs.map((g) => g.w));
  const bold = weight >= 700;
  const T = {
    'OS/2': [...u16(3), ...s16(avg), ...u16(weight), ...u16(7), ...u16(0), ...[650, 600, 0, 75, 650, 600, 0, 350, 2 * half, m50(), 0].flatMap(s16), ...Array(10).fill(0), ...u32(3), ...u32(0), ...u32(0), ...u32(0), ...[...'LSTP'].map((c) => c.charCodeAt(0)), ...u16(bold ? 0x20 : 0x40), ...u16(32), ...u16(Math.min(0xffff, codes[codes.length - 1])), ...s16(ASC), ...s16(DESC), ...s16(0), ...u16(ASC), ...u16(-DESC), ...u32(1), ...u32(0), ...s16(CAP), ...s16(CAP), ...u16(0), ...u16(32), ...u16(0)],
    cmap, glyf,
    head: [...u32(0x10000), ...u32(0x10000), ...u32(0), ...u32(0x5f0f3cf5), ...u16(3), ...u16(UPM), ...Array(16).fill(0), ...all.flatMap(s16), ...u16(bold ? 1 : 0), ...u16(8), ...s16(2), ...s16(1), ...s16(0)],
    hhea: [...u32(0x10000), ...s16(ASC), ...s16(DESC), ...s16(0), ...u16(maxW), ...s16(0), ...s16(0), ...s16(maxW), ...s16(1), ...s16(0), ...s16(0), ...Array(8).fill(0), ...s16(0), ...u16(glyphs.length)],
    hmtx, loca: loca.flatMap(u32),
    maxp: [...u32(0x10000), ...u16(glyphs.length), ...u16(maxPts), ...u16(maxCt), ...u16(0), ...u16(0), ...u16(2), ...Array(16).fill(0)],
    name: nameT,
    post: [...u32(0x30000), ...u32(0), ...s16(-150), ...s16(75), ...u32(0), ...Array(16).fill(0)],
  };
  function m50() { return 350; }
  const tags = Object.keys(T).sort((a, b) => (a < b ? -1 : 1)), nt = tags.length, lg = Math.floor(Math.log2(nt)), se = 16 * 2 ** lg;
  const pad = (a) => { const b = [...a]; while (b.length % 4) b.push(0); return b; };
  const sum = (a) => { let s = 0; for (let i = 0; i < a.length; i += 4) s = (s + ((a[i] << 24) | (a[i + 1] << 16) | (a[i + 2] << 8) | a[i + 3])) >>> 0; return s; };
  let at = 12 + 16 * nt;
  const dir = [...u32(0x10000), ...u16(nt), ...u16(se), ...u16(lg), ...u16(16 * nt - se)], body = [];
  let headAt = 0;
  for (const t of tags) { const p = pad(T[t]); if (t === 'head') headAt = at; dir.push(...[...t].map((c) => c.charCodeAt(0)), ...u32(sum(p)), ...u32(at), ...u32(T[t].length)); for (const v of p) body.push(v); at += p.length; }
  const file = [...dir, ...body], adj = (0xb1b0afba - sum(file)) >>> 0;
  u32(adj).forEach((v, i) => { file[headAt + 8 + i] = v; });
  return Buffer.from(file);
}
