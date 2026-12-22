//! Profil **local** de l'utilisateur (Espace Utilisateur) : nom affiché, thème Jour / Nuit, avatar.
//!
//! - Dossier : `%APPDATA%\LiveSetup\profile\` (`profile.json`, `avatar.webp`). Aucun compte, aucun
//!   envoi : rien ici ne part sur Internet ni dans un preset ou un fichier `.livesetup`.
//! - L'image d'origine n'arrive jamais jusqu'ici : la page la décode (dans le bac à sable du
//!   navigateur), la recadre en carré et la réencode en WebP. Rust ne fait **pas confiance** au
//!   résultat : conteneur relu octet par octet, dimensions bornées, puis fichier **reconstruit** avec
//!   les seuls blocs d'image (EXIF, XMP, profil couleur et données ajoutées à la fin disparaissent).
//! - Les noms de fichiers sont fixes : aucune donnée reçue ne devient un chemin.

use crate::error::{Error, IoCtx, Result};
use crate::paths::AppPaths;
use crate::util;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Côté maximal de l'avatar enregistré (px).
pub const AVATAR_SIDE: u32 = 256;
/// Poids maximal accepté (la page vise 24 Ko).
pub const AVATAR_MAX_BYTES: usize = 64 * 1024;
pub const NAME_MAX: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Night,
    Day,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    /// Nom choisi à la main. Vide : le nom affiché suit le pseudo des overlays.
    pub display_name: String,
    pub theme: Theme,
}

pub fn dir(app: &AppPaths) -> PathBuf {
    app.data_dir.join("profile")
}
fn file(app: &AppPaths) -> PathBuf {
    dir(app).join("profile.json")
}
pub fn avatar_file(app: &AppPaths) -> PathBuf {
    dir(app).join("avatar.webp")
}

impl Profile {
    /// Absent ou illisible : profil neuf (rien d'important ne s'y trouve).
    pub fn load(app: &AppPaths) -> Self {
        let mut p: Self = std::fs::read(file(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        p.display_name = clean_name(&p.display_name).unwrap_or_default();
        p
    }

    pub fn save(&self, app: &AppPaths) -> Result<()> {
        util::write_atomic(&file(app), &serde_json::to_vec_pretty(self)?)
    }
}

/// Nom affiché : 40 caractères, sans retour à la ligne ni caractère invisible (contrôle, sens
/// d'écriture forcé, espace de largeur nulle) qui tromperait l'œil.
pub fn clean_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.chars().count() > NAME_MAX {
        return Err(Error::Config(format!("{NAME_MAX} caractères au maximum")));
    }
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}');
    // U+200D relie les emojis composés : utile, sans danger.
    if n.chars().any(|c| hidden(c) && c != '\u{200D}') {
        return Err(Error::Config("ce nom contient un caractère invisible".into()));
    }
    Ok(n.to_string())
}

pub fn set_avatar(app: &AppPaths, bytes: &[u8]) -> Result<usize> {
    let clean = sanitize_webp(bytes)?;
    util::write_atomic(&avatar_file(app), &clean)?;
    Ok(clean.len())
}

pub fn remove_avatar(app: &AppPaths) -> Result<()> {
    let p = avatar_file(app);
    match std::fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).ctx(p),
        _ => Ok(()),
    }
}

/// Avatar enregistré, revérifié à chaque lecture. `None` : absent, supprimé ou remplacé par autre
/// chose qu'un avatar valide (l'interface affiche alors les initiales).
pub fn load_avatar(app: &AppPaths) -> Option<Vec<u8>> {
    let p = avatar_file(app);
    let len = std::fs::metadata(&p).ok()?.len();
    if len > AVATAR_MAX_BYTES as u64 {
        return None;
    }
    sanitize_webp(&std::fs::read(&p).ok()?).ok()
}

fn bad(m: &str) -> Error {
    Error::Config(format!("image refusée : {m}"))
}
fn u24(b: &[u8]) -> u32 {
    b[0] as u32 | (b[1] as u32) << 8 | (b[2] as u32) << 16
}

/// Dimensions lues dans le flux d'image lui-même (pas dans l'en-tête étendu, qui peut mentir).
fn image_size(kind: &[u8], d: &[u8]) -> Result<(u32, u32)> {
    match kind {
        // RFC 6386 § 9.1 : image clé (bit 0 = 0), code de départ 9D 01 2A, puis largeur et hauteur.
        b"VP8 " if d.len() >= 10 && d[0] & 1 == 0 && d[3..6] == [0x9D, 0x01, 0x2A] => {
            let side = |i: usize| (u16::from_le_bytes([d[i], d[i + 1]]) & 0x3FFF) as u32;
            Ok((side(6), side(8)))
        }
        // Format sans perte : signature 2F, puis (largeur - 1) et (hauteur - 1) sur 14 bits.
        b"VP8L" if d.len() >= 5 && d[0] == 0x2F => {
            let bits = u32::from_le_bytes([d[1], d[2], d[3], d[4]]);
            Ok(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        _ => Err(bad("contenu illisible")),
    }
}

/// Vérifie un WebP fixe et carré, et le reconstruit sans aucune métadonnée.
pub fn sanitize_webp(b: &[u8]) -> Result<Vec<u8>> {
    if b.len() > AVATAR_MAX_BYTES {
        return Err(bad("trop lourde"));
    }
    if b.len() < 20 || &b[..4] != b"RIFF" || &b[8..12] != b"WEBP" {
        return Err(bad("ce n'est pas un fichier WebP"));
    }
    if u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize + 8 != b.len() {
        return Err(bad("taille annoncée fausse"));
    }
    let (mut image, mut alpha) = (None, None);
    let mut at = 12;
    while at < b.len() {
        let head = b.get(at..at + 8).ok_or_else(|| bad("fichier tronqué"))?;
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let end = (at + 8).checked_add(len).ok_or_else(|| bad("fichier tronqué"))?;
        let data = b.get(at + 8..end).ok_or_else(|| bad("fichier tronqué"))?;
        match &head[..4] {
            k @ (b"VP8 " | b"VP8L") if image.is_none() => image = Some((k, data)),
            b"ALPH" if alpha.is_none() && image.is_none() => alpha = Some(data),
            b"VP8X" if at == 12 => {}
            b"EXIF" | b"XMP " | b"ICCP" => {}
            _ => return Err(bad("contenu inattendu")),
        }
        at = end + (len & 1);
    }
    let (kind, data) = image.ok_or_else(|| bad("aucune image"))?;
    let (w, h) = image_size(kind, data)?;
    if w != h || w == 0 || w > AVATAR_SIDE {
        return Err(bad("dimensions inattendues"));
    }

    let mut body = Vec::with_capacity(b.len());
    body.extend_from_slice(b"WEBP");
    let mut chunk = |k: &[u8], d: &[u8]| {
        body.extend_from_slice(k);
        body.extend_from_slice(&(d.len() as u32).to_le_bytes());
        body.extend_from_slice(d);
        if d.len() % 2 == 1 {
            body.push(0);
        }
    };
    if let (Some(a), b"VP8 ") = (alpha, kind) {
        // La transparence d'une image avec perte exige l'en-tête étendu : seul son bit est posé.
        let side = (w - 1).to_le_bytes();
        chunk(b"VP8X", &[0x10, 0, 0, 0, side[0], side[1], side[2], side[0], side[1], side[2]]);
        chunk(b"ALPH", a);
    }
    chunk(kind, data);
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Dimensions annoncées par l'en-tête étendu, pour les tests de reconstruction.
#[doc(hidden)]
pub fn extended_side(b: &[u8]) -> Option<u32> {
    (b.len() > 30 && &b[12..16] == b"VP8X").then(|| u24(&b[24..27]) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff(chunks: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut body = b"WEBP".to_vec();
        for (k, d) in chunks {
            body.extend_from_slice(*k);
            body.extend_from_slice(&(d.len() as u32).to_le_bytes());
            body.extend_from_slice(d);
            if d.len() % 2 == 1 {
                body.push(0);
            }
        }
        let mut out = b"RIFF".to_vec();
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    }
    fn vp8(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0x10, 0, 0, 0x9D, 0x01, 0x2A];
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&[7; 41]);
        d
    }
    fn app() -> AppPaths {
        AppPaths::at(&std::env::temp_dir().join(format!("ls-profile-{}", util::short_id())))
    }

    #[test]
    fn metadata_and_trailing_data_never_reach_the_disk() {
        let gps = b"Exif GPS 48.8566 2.3522".to_vec();
        let src = riff(&[
            (b"VP8X", vec![0x2C, 0, 0, 0, 255, 0, 0, 255, 0, 0]),
            (b"ICCP", vec![1; 9]),
            (b"VP8 ", vp8(256, 256)),
            (b"EXIF", gps.clone()),
            (b"XMP ", b"<x:xmpmeta>secret</x:xmpmeta>".to_vec()),
        ]);
        let out = sanitize_webp(&src).unwrap();
        assert!(!out.windows(3).any(|w| w == b"GPS") && !out.windows(6).any(|w| w == b"secret"));
        assert_eq!(out, riff(&[(b"VP8 ", vp8(256, 256))]), "un seul bloc : l'image");
        assert_eq!(sanitize_webp(&out).unwrap(), out, "stable");
        let mut tail = out.clone();
        tail.extend_from_slice(b"MZ programme cache");
        assert!(sanitize_webp(&tail).is_err());
    }

    #[test]
    fn transparency_is_kept_with_a_rebuilt_header() {
        let out = sanitize_webp(&riff(&[(b"VP8X", vec![0xFF; 10]), (b"ALPH", vec![1, 2, 3]), (b"VP8 ", vp8(128, 128))])).unwrap();
        assert_eq!(extended_side(&out), Some(128), "l'en-tête annonce la vraie taille");
        assert_eq!(out[20], 0x10, "ni EXIF, ni XMP, ni profil couleur, ni animation annoncés");
    }

    #[test]
    fn only_small_square_still_webp_is_accepted() {
        let png = [&[0x89, b'P', b'N', b'G', 13, 10, 26, 10][..], &[0; 40]].concat();
        for (why, b) in [
            ("vide", vec![]),
            ("PNG", png),
            ("page web", b"<html><script>alert(1)</script></html>".to_vec()),
            ("trop grand", riff(&[(b"VP8 ", vp8(4096, 4096))])),
            ("pas carré", riff(&[(b"VP8 ", vp8(256, 128))])),
            ("taille nulle", riff(&[(b"VP8 ", vp8(0, 0))])),
            ("animé", riff(&[(b"ANIM", vec![0; 6]), (b"VP8 ", vp8(64, 64))])),
            ("deux images", riff(&[(b"VP8 ", vp8(64, 64)), (b"VP8 ", vp8(64, 64))])),
            ("sans image", riff(&[(b"EXIF", vec![0; 6])])),
            ("trop lourd", riff(&[(b"VP8 ", [vp8(64, 64), vec![0; AVATAR_MAX_BYTES]].concat())])),
        ] {
            assert!(sanitize_webp(&b).is_err(), "{why}");
        }
        let ok = riff(&[(b"VP8 ", vp8(64, 64))]);
        for cut in 0..ok.len() {
            assert!(sanitize_webp(&ok[..cut]).is_err(), "tronqué à {cut}");
        }
        let mut huge = ok.clone();
        huge[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(sanitize_webp(&huge).is_err());
        // Sans perte : 64 × 64.
        let bits = 63u32 | 63 << 14;
        assert!(sanitize_webp(&riff(&[(b"VP8L", [&[0x2F][..], &bits.to_le_bytes(), &[0; 9]].concat())])).is_ok());
    }

    #[test]
    fn avatar_falls_back_when_the_file_is_gone_or_replaced() {
        let app = app();
        assert!(load_avatar(&app).is_none());
        set_avatar(&app, &riff(&[(b"VP8 ", vp8(256, 256))])).unwrap();
        assert!(load_avatar(&app).is_some());
        assert!(set_avatar(&app, b"RIFF....WEBP").is_err());
        assert!(load_avatar(&app).is_some(), "un refus garde l'avatar précédent");
        std::fs::write(avatar_file(&app), b"autre chose").unwrap();
        assert!(load_avatar(&app).is_none());
        remove_avatar(&app).unwrap();
        remove_avatar(&app).unwrap();
        std::fs::remove_dir_all(&app.data_dir).unwrap();
    }

    #[test]
    fn profile_survives_damage_and_refuses_hidden_characters() {
        let app = app();
        assert_eq!(Profile::load(&app), Profile::default());
        assert_eq!(Profile::default().theme, Theme::Night, "la nuit reste le thème d'origine");
        let p = Profile { display_name: "Lorzkr 🎮".into(), theme: Theme::Day };
        p.save(&app).unwrap();
        assert_eq!(Profile::load(&app), p);
        std::fs::write(file(&app), "{ abime").unwrap();
        assert_eq!(Profile::load(&app), Profile::default());
        assert!(clean_name("a\nb").is_err() && clean_name("moi\u{202E}fdp").is_err() && clean_name(&"x".repeat(41)).is_err());
        assert_eq!(clean_name("  Léa  ").unwrap(), "Léa");
        std::fs::remove_dir_all(&app.data_dir).unwrap();
    }
}
