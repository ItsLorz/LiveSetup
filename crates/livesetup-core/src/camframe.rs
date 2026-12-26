//! Fenêtre de la caméra : géométrie exacte de l'ouverture du cadre webcam, par look.
//!
//! La caméra ne remplit pas la source « Cadre Webcam » : elle est posée dans la **fenêtre** du
//! cadre (sous la bordure pleine), puis découpée à la forme de cette fenêtre (coins arrondis ou
//! biseautés). Une seule table, [`shape_of`], sert à :
//! - placer la caméra dans OBS (position, taille, `bounds`) ;
//! - générer l'image du filtre « Masque d'image / mélange » (`mask_filter_v2`) ;
//! - dessiner l'aperçu (`cam-shape.js` de l'interface : mêmes nombres, contrôlés par un test).
//!
//! Pourquoi un groupe OBS : un filtre posé sur la webcam elle-même s'applique à son image native
//! (640×480, 1080p, 4K…) **avant** le recadrage de l'élément de scène ; les coins du masque
//! seraient recadrés avec l'image. Le masque est donc posé sur un groupe qui a la taille exacte de
//! la fenêtre : le résultat ne dépend plus de la résolution ni du format de la caméra.

/// Cote d'un cadre : `clamp(k × petit côté, min, max) + offset`, arrondie au pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dim {
    pub k: f64,
    pub min: f64,
    pub max: f64,
    pub offset: f64,
}

impl Dim {
    const ZERO: Dim = Dim { k: 0.0, min: 0.0, max: 0.0, offset: 0.0 };

    pub fn px(self, w: u32, h: u32) -> u32 {
        ((self.k * w.min(h) as f64).clamp(self.min, self.max) + self.offset).round().max(0.0) as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    Round,
    Cut,
}

/// Forme de l'ouverture : retrait par rapport au bord de la source cadre, puis les 4 coins
/// (haut gauche, haut droit, bas droit, bas gauche).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    pub inset: Dim,
    /// Retrait supplémentaire en haut : oreilles au-dessus du cadre.
    pub head: Dim,
    /// Retrait supplémentaire en bas : barre pleine sous l'image (pseudo, LIVE).
    pub foot: Dim,
    pub kind: Corner,
    pub corners: [Dim; 4],
}

const fn dim(k: f64, min: f64, max: f64, offset: f64) -> Dim {
    Dim { k, min, max, offset }
}

/// Cotes tirées du dessin de chaque cadre (`webcam_frame.html` + `theme.css`).
pub fn shape_of(theme: &str) -> Shape {
    match theme {
        // Contour plein de 2 à 4 px, coins arrondis : l'image s'arrête 1 px sous le contour.
        "relax-deluxe" => Shape { inset: dim(0.0, 1.0, 1.0, 0.0), head: Dim::ZERO, foot: Dim::ZERO, kind: Corner::Round, corners: [dim(0.07, 14.0, 34.0, -1.0); 4] },
        // Trait plein de 2 à 4 px, quatre coins coupés à 45° : l'image s'arrête au milieu du trait
        // (même cote dans `black-white/theme.js`, drawHud).
        "black-white" => Shape { inset: dim(0.0, 1.0, 1.0, 0.0), head: Dim::ZERO, foot: Dim::ZERO, kind: Corner::Cut, corners: [dim(0.07, 12.0, 30.0, 0.0); 4] },
        // Bord noir au pinceau puis filet de dégradé, coins haut gauche et bas droit coupés : l'image
        // s'arrête sous le bord noir (mêmes cotes dans `team-ngp/neon.js`, frame).
        "team-ngp" => Shape {
            inset: dim(0.03, 2.0, 64.0, 0.0),
            head: Dim::ZERO,
            foot: Dim::ZERO,
            kind: Corner::Cut,
            corners: [dim(0.095, 6.0, 200.0, 0.0); 4],
        },
        // Filet blanc fin, coin haut droit coupé à 45° ; l'image s'arrête au-dessus de la barre biseautée.
        "holo-topo" => Shape {
            inset: dim(0.01, 3.0, 5.0, 0.0),
            head: Dim::ZERO,
            foot: dim(0.145, 32.0, 66.0, 0.0),
            kind: Corner::Cut,
            corners: [Dim::ZERO, dim(0.09, 16.0, 46.0, 0.0), Dim::ZERO, Dim::ZERO],
        },
        // Liseré pastel à coins ronds, oreilles au-dessus : l'image s'arrête sous le liseré (mêmes
        // nombres dans `girly/girly-art.js`, CAM).
        "girly" => Shape {
            inset: dim(0.034, 4.0, 24.0, 0.0),
            head: dim(0.115, 14.0, 70.0, 0.0),
            foot: Dim::ZERO,
            kind: Corner::Round,
            corners: [dim(0.115, 12.0, 72.0, 0.0); 4],
        },
        _ => Shape { inset: Dim::ZERO, head: Dim::ZERO, foot: Dim::ZERO, kind: Corner::Round, corners: [Dim::ZERO; 4] },
    }
}

/// Fenêtre en pixels, relative au coin haut gauche de la source cadre (`w` × `h`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub kind: Corner,
    pub corners: [u32; 4],
}

pub fn window(theme: &str, w: u32, h: u32) -> Window {
    let s = shape_of(theme);
    let i = s.inset.px(w, h).min(w.saturating_sub(2) / 2).min(h.saturating_sub(2) / 2);
    let head = s.head.px(w, h).min((h - 2 * i) / 4);
    let foot = s.foot.px(w, h).min((h - 2 * i) / 2 - head);
    let (iw, ih) = (w - 2 * i, h - 2 * i - head - foot);
    let max = iw.min(ih) / 2;
    Window { x: i, y: i + head, w: iw, h: ih, kind: s.kind, corners: s.corners.map(|c| c.px(w, h).min(max)) }
}

impl Window {
    /// Le point (px, py) est-il dans l'ouverture ?
    fn contains(&self, px: f64, py: f64) -> bool {
        let (w, h) = (self.w as f64, self.h as f64);
        if px < 0.0 || py < 0.0 || px > w || py > h {
            return false;
        }
        let from = [(px, py), (w - px, py), (w - px, h - py), (px, h - py)];
        self.corners.iter().zip(from).all(|(&c, (dx, dy))| {
            let c = c as f64;
            if dx >= c || dy >= c {
                return true;
            }
            match self.kind {
                Corner::Round => (c - dx).powi(2) + (c - dy).powi(2) <= c * c,
                Corner::Cut => dx + dy >= c,
            }
        })
    }

    /// Couverture 0..=255 d'un pixel (suréchantillonnage 8×8, dans les coins seulement).
    fn coverage(&self, x: u32, y: u32) -> u8 {
        let c = *self.corners.iter().max().unwrap_or(&0);
        let edge = |v: u32, len: u32| v < c || v + c >= len;
        if !(edge(x, self.w) && edge(y, self.h)) {
            return 255;
        }
        const N: u32 = 8;
        let mut hit = 0;
        for sy in 0..N {
            for sx in 0..N {
                let at = |v: u32, s: u32| v as f64 + (s as f64 + 0.5) / N as f64;
                hit += self.contains(at(x, sx), at(y, sy)) as u32;
            }
        }
        (hit * 255 / (N * N)) as u8
    }

    /// Image du masque : PNG RVBA blanc, transparence = forme de l'ouverture.
    pub fn mask_png(&self) -> Vec<u8> {
        let mut raw = Vec::with_capacity(((self.w * 4 + 1) * self.h) as usize);
        for y in 0..self.h {
            raw.push(0); // filtre de ligne « aucun »
            for x in 0..self.w {
                raw.extend_from_slice(&[255, 255, 255, self.coverage(x, y)]);
            }
        }
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&self.w.to_be_bytes());
        ihdr.extend_from_slice(&self.h.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bits par canal, RVBA
        chunk(&mut png, b"IHDR", &ihdr);
        chunk(&mut png, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
        chunk(&mut png, b"IEND", &[]);
        png
    }

    /// Nom de fichier du masque : contient la forme, pour que deux tailles ne se remplacent pas et
    /// qu'OBS recharge l'image quand la forme change.
    pub fn mask_name(&self, theme: &str) -> String {
        let c = self.corners.iter().max().unwrap_or(&0);
        format!("masque-camera-{theme}-{}x{}-{c}.png", self.w, self.h)
    }
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |mut c, b| {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        c
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: &[(u32, u32)] = &[(355, 254), (326, 233), (499, 335), (720, 405), (1000, 562), (1080, 576), (240, 135), (960, 540)];

    fn alpha(w: &Window) -> Vec<u8> {
        (0..w.h).flat_map(|y| (0..w.w).map(move |x| (x, y))).map(|(x, y)| w.coverage(x, y)).collect()
    }

    /// Garantie « zéro débordement » : la fenêtre tient dans le cadre, le masque est nul hors de la
    /// forme et plein au centre, à toutes les tailles utilisées.
    #[test]
    fn window_never_leaves_the_frame_and_mask_follows_the_shape() {
        for th in crate::overlay::THEMES {
            for &(w, h) in SIZES {
                let win = window(th.id, w, h);
                assert!(win.x + win.w <= w && win.y + win.h <= h && win.w > w / 2 && win.h > h / 2, "{} {w}x{h} {win:?}", th.id);
                let a = alpha(&win);
                let at = |x: u32, y: u32| a[(y * win.w + x) as usize];
                assert_eq!(at(win.w / 2, win.h / 2), 255);
                for y in 0..win.h {
                    for x in 0..win.w {
                        // Un pixel entièrement hors de la forme est totalement transparent.
                        let inside = [(0, 0), (1, 0), (0, 1), (1, 1)].iter().any(|(i, j)| win.contains((x + i) as f64, (y + j) as f64));
                        assert!(inside || at(x, y) == 0, "{} {w}x{h} : pixel ({x},{y}) hors forme visible", th.id);
                    }
                }
                let corner = [(0, 0), (win.w - 1, 0), (win.w - 1, win.h - 1), (0, win.h - 1)];
                for (c, (x, y)) in win.corners.iter().zip(corner) {
                    assert_eq!(at(x, y) == 0, *c > 1, "{} coin de {c} px", th.id);
                }
            }
        }
    }

    #[test]
    fn mask_is_a_valid_png_of_the_window_size() {
        assert_eq!(crc32(b"IEND"), 0xAE42_6082, "CRC de référence (spécification PNG)");
        let win = window("relax-deluxe", 355, 254);
        let png = win.mask_png();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!((&png[16..20], &png[20..24]), (&win.w.to_be_bytes()[..], &win.h.to_be_bytes()[..]));
        let len = u32::from_be_bytes(png[33..37].try_into().unwrap()) as usize;
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&png[41..41 + len]).unwrap();
        assert_eq!(raw.len(), ((win.w * 4 + 1) * win.h) as usize);
        assert_eq!(raw[4], 0, "coin transparent");
        assert!(png.len() < 40_000, "masque léger : {} octets", png.len());
    }

    /// Parité aperçu ⇄ OBS : l'aperçu lit exactement les mêmes cotes.
    #[test]
    fn preview_uses_the_same_numbers() {
        let js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../livesetup-ui/ui/cam-shape.js"));
        let json = js.split("/*json*/").nth(1).expect("table JSON");
        let v: serde_json::Value = serde_json::from_str(json).expect("JSON valide");
        for th in crate::overlay::THEMES {
            let s = shape_of(th.id);
            let d = |d: Dim| serde_json::json!([d.k, d.min, d.max, d.offset]);
            let want = serde_json::json!({ "inset": d(s.inset), "head": d(s.head), "foot": d(s.foot), "cut": s.kind == Corner::Cut, "corners": s.corners.map(d) });
            assert_eq!(v[th.id], want, "{} : cam-shape.js différent de camframe.rs", th.id);
        }
        assert_eq!(v.as_object().unwrap().len(), crate::overlay::THEMES.len());
        // Le cadre de Girly est dessiné avec ces mêmes nombres.
        let (s, art) = (shape_of("girly"), include_str!("../../../templates/overlays/girly/girly-art.js"));
        let d = |d: Dim| format!("[{}, {}, {}]", d.k, d.min, d.max);
        let want = format!("CAM = {{ inset: {}, head: {}, corner: {} }}", d(s.inset), d(s.head), d(s.corners[0]));
        assert!(art.contains(&want), "girly-art.js ≠ {want}");
    }
}
