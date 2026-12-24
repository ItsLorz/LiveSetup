//! Test de connexion : du débit d'envoi mesuré à la qualité vidéo (débit, définition, images/s).
//!
//! La mesure elle-même (envoi HTTPS de données aléatoires pendant ~4 s, voir
//! `livesetup-ui/src/live.rs`) produit `size_upload`, `time_pretransfer` et `time_total` de curl
//! (variables `--write-out` documentées ✅). Tout le reste est ici, pur et testé.
//!
//! Règle : on n'utilise que 75 % de l'envoi mesuré (le reste absorbe les variations, le chat,
//! le jeu en ligne). La qualité ne dépasse jamais celle du style choisi : elle ne fait que baisser
//! quand la connexion ne suit pas, ou quand c'est le processeur qui encode la vidéo.

use crate::destination::Light;
use crate::config::UserConfig;
use crate::ini::IniDoc;
use crate::preset::Preset;
use serde::Serialize;
use std::path::Path;

/// Paliers vidéo (kb/s) : 6000 = maximum recommandé par Twitch pour les chaînes non partenaires.
pub const TIERS: [u32; 4] = [6000, 4500, 3500, 2500];
pub const MIN_VIDEO_KBPS: u32 = 2500;
pub const USABLE: f64 = 0.75;
/// Taille du premier envoi (sonde) puis bornes de l'envoi principal.
pub const PROBE_BYTES: u64 = 1 << 20;
pub const MIN_MAIN_BYTES: u64 = 2 << 20;
pub const MAX_MAIN_BYTES: u64 = 12 << 20;
/// Durée visée pour l'envoi principal.
pub const TARGET_SECS: f64 = 4.0;

/// Définition (petit côté de l'image : 1080 ou 720) et images par seconde.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub struct Quality {
    pub height: u32,
    pub fps: u32,
}

impl std::fmt::Display for Quality {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}p {} FPS", self.height, self.fps)
    }
}

/// Ce que demande le style choisi, et qui encode la vidéo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub video_kbps: u32,
    pub audio_kbps: u32,
    pub quality: Quality,
    /// Carte graphique capable d'encoder la vidéo (sinon : le processeur, moins de marge en jeu).
    pub hw_encoder: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Advice {
    pub upload_kbps: u32,
    /// Débit vidéo conseillé (≤ celui du style).
    pub video_kbps: u32,
    pub preset_kbps: u32,
    /// Palier que la connexion supporte, quel que soit le style (à enregistrer : un style plus
    /// gourmand choisi ensuite sera limité à ce palier). None = aucune limite.
    pub supported_kbps: Option<u32>,
    pub quality: Quality,
    pub light: Light,
    /// Phrase simple : « Connexion excellente · 1080p 60 FPS réglé automatiquement ».
    pub title: String,
    pub detail: String,
    /// Chiffres, pour qui veut les voir (jamais au premier plan).
    pub tech: String,
}

/// Qualité adaptée au débit retenu. Repères de Twitch : 1080p 60 ≈ 6 Mb/s, 1080p 30 et 720p 60
/// ≈ 4,5 Mb/s, 720p 30 ≈ 3 Mb/s. Un style qui garde son débit garde aussi son image.
pub fn quality(style: &Style, video_kbps: u32) -> Quality {
    let Quality { height, fps } = style.quality;
    let low = Quality { height: height.min(720), fps: fps.min(30) };
    if !style.hw_encoder || (video_kbps < style.video_kbps && video_kbps < TIERS[1]) {
        low
    } else if video_kbps < style.video_kbps && video_kbps < TIERS[0] && fps > 30 {
        Quality { height: height.min(720), fps } // la fluidité d'abord : c'est un style de jeu
    } else {
        style.quality
    }
}

fn tier(upload_kbps: u32, audio_kbps: u32) -> (f64, u32) {
    let usable = upload_kbps as f64 * USABLE - audio_kbps as f64;
    (usable, TIERS.into_iter().find(|t| *t as f64 <= usable).unwrap_or(MIN_VIDEO_KBPS))
}

/// Palier à enregistrer pour un envoi mesuré ou saisi. None = aucune limite.
pub fn supported(upload_kbps: u32, audio_kbps: u32) -> Option<u32> {
    let (_, t) = tier(upload_kbps, audio_kbps);
    (t < TIERS[0]).then_some(t)
}

/// Conseil pour un envoi mesuré et le style choisi.
pub fn recommend(upload_kbps: u32, style: &Style) -> Advice {
    let (usable, tier) = tier(upload_kbps, style.audio_kbps);
    let video = effective(style.video_kbps, Some(tier));
    let q = quality(style, video);
    let light = if usable < MIN_VIDEO_KBPS as f64 {
        Light::Red
    } else if video < style.video_kbps {
        Light::Orange
    } else {
        Light::Green
    };
    let word = match tier {
        _ if light == Light::Red => "Connexion un peu faible",
        6000 => "Connexion excellente",
        4500 => "Bonne connexion",
        _ => "Connexion correcte",
    };
    let detail = match light {
        Light::Red => "Ton live risque de couper. Branche un câble réseau, puis refais le test.",
        Light::Orange => "L'image est ajustée à ta connexion pour éviter les coupures.",
        Light::Green if q != style.quality => "L'image est allégée pour garder tes jeux fluides.",
        Light::Green => "Ton live sera net et fluide.",
    };
    let mb = |k: u32| format!("{:.1} Mb/s", k as f64 / 1000.0).replace('.', ",");
    Advice {
        upload_kbps,
        video_kbps: video,
        preset_kbps: style.video_kbps,
        supported_kbps: supported(upload_kbps, style.audio_kbps),
        quality: q,
        light,
        title: format!("{word} · {q} réglé automatiquement"),
        detail: detail.into(),
        tech: format!("Envoi mesuré : {} · vidéo envoyée : {} (style : {})", mb(upload_kbps), mb(video), mb(style.video_kbps)),
    }
}

/// Style tel que l'injection le voit (`preset` déjà adapté au format, `output` = taille de sortie).
pub fn style_of(preset: &Preset, output: (u32, u32), hw_encoder: bool) -> Style {
    Style {
        video_kbps: preset.output.video_bitrate_kbps,
        audio_kbps: preset.output.audio_bitrate_kbps,
        quality: Quality { height: output.0.min(output.1), fps: preset.video.fps },
        hw_encoder,
    }
}

/// Vidéo écrite dans le profil OBS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Video {
    pub output: (u32, u32),
    pub fps: u32,
    pub kbps: u32,
}

/// Réglages finaux : ceux du style, abaissés par le test de connexion si besoin. Sans test
/// (`auto_quality` faux), l'image du style n'est jamais modifiée.
pub fn video(style: &Style, output: (u32, u32), cfg: &UserConfig) -> Video {
    let kbps = effective(style.video_kbps, cfg.bitrate_kbps);
    if !cfg.auto_quality {
        return Video { output, fps: style.quality.fps, kbps };
    }
    let q = quality(style, kbps);
    Video { output: shrink(output, q.height), fps: q.fps, kbps }
}

/// Réduit une taille pour que son petit côté fasse `height`, proportions gardées, côtés pairs
/// (exigé par le format NV12).
fn shrink((w, h): (u32, u32), height: u32) -> (u32, u32) {
    let short = w.min(h);
    if short <= height {
        return (w, h);
    }
    let fit = |x: u32| ((x as f64 * height as f64 / short as f64 / 2.0).round() as u32) * 2;
    (fit(w), fit(h))
}

/// Met à jour un profil créé par LiveSetup, OBS fermé : débit, taille et images/s seulement, tout le
/// reste est gardé tel quel. Écriture atomique ; un profil absent n'est jamais créé.
pub fn write_profile(basic_ini: &Path, v: &Video) -> crate::Result<()> {
    use crate::error::IoCtx;
    let mut doc = IniDoc::parse(&crate::util::read_text_lossy(basic_ini).ctx(basic_ini)?);
    doc.set("SimpleOutput", "VBitrate", &v.kbps.to_string());
    for (k, val) in crate::obs::profile::video_params(v.output, v.fps) {
        doc.set("Video", k, &val);
    }
    crate::util::write_atomic(basic_ini, doc.to_string().as_bytes())
}

/// Débit vidéo réellement écrit dans le profil : celui du style, abaissé par le test si besoin.
pub fn effective(preset_video_kbps: u32, tested: Option<u32>) -> u32 {
    match tested {
        Some(t) if t > 0 => t.clamp(MIN_VIDEO_KBPS.min(preset_video_kbps), preset_video_kbps),
        _ => preset_video_kbps,
    }
}

/// Sortie de `curl -w "%{size_upload} %{time_pretransfer} %{time_total} %{http_code}"` →
/// (octets envoyés, secondes de transfert pur, code HTTP).
pub fn parse_curl(out: &str) -> Option<(u64, f64, u16)> {
    let mut it = out.split_whitespace();
    let bytes = it.next()?.parse::<f64>().ok()? as u64;
    let pre = it.next()?.replace(',', ".").parse::<f64>().ok()?;
    let total = it.next()?.replace(',', ".").parse::<f64>().ok()?;
    let code = it.next()?.parse::<u16>().ok()?;
    let secs = total - pre;
    (bytes > 0 && secs > 0.0).then_some((bytes, secs, code))
}

/// L'envoi est-il exploitable ? `Some(true)` = interrompu par le délai maximum (connexion lente) :
/// curl n'a pas reçu de réponse (code 0), mais les octets déjà partis donnent bien le débit.
pub fn usable(bytes: u64, secs: f64, code: u16) -> Option<bool> {
    match code {
        200..=299 => Some(false),
        0 if bytes >= 64 * 1024 && secs >= 2.0 => Some(true),
        _ => None,
    }
}

pub fn kbps(bytes: u64, secs: f64) -> u32 {
    (bytes as f64 * 8.0 / 1000.0 / secs).round() as u32
}

/// Taille de l'envoi principal pour durer ~[`TARGET_SECS`] au débit de la sonde.
pub fn main_size(probe_kbps: u32) -> u64 {
    ((probe_kbps as f64 * 1000.0 / 8.0 * TARGET_SECS) as u64).clamp(MIN_MAIN_BYTES, MAX_MAIN_BYTES)
}

/// Données incompressibles (xorshift) : aucun proxy ne peut « tricher » en les compressant.
pub fn noise(len: usize, seed: u64) -> Vec<u8> {
    let mut x = seed | 1;
    let mut v = Vec::with_capacity(len + 8);
    while v.len() < len {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.truncate(len);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: Style = Style { video_kbps: 6000, audio_kbps: 160, quality: Quality { height: 1080, fps: 60 }, hw_encoder: true };
    const CHAT: Style = Style { video_kbps: 4500, quality: Quality { height: 1080, fps: 30 }, ..GAME };

    #[test]
    fn tiers_follow_the_upload() {
        let got = |up, s: &Style| { let a = recommend(up, s); (a.video_kbps, a.quality.to_string(), a.light) };
        assert_eq!(got(20_000, &GAME), (6000, "1080p 60 FPS".into(), Light::Green));
        assert_eq!(got(7_000, &GAME), (4500, "720p 60 FPS".into(), Light::Orange)); // 5250 - 160 = 5090
        assert_eq!(got(5_500, &GAME), (3500, "720p 30 FPS".into(), Light::Orange)); // 4125 - 160 = 3965
        assert_eq!(got(2_000, &GAME), (2500, "720p 30 FPS".into(), Light::Red));
        assert_eq!(got(7_000, &CHAT), (4500, "1080p 30 FPS".into(), Light::Green), "le style garde son image");
        assert_eq!((supported(7_000, 160), supported(20_000, 160)), (Some(4500), None));
        let a = recommend(20_000, &GAME);
        assert_eq!(a.title, "Connexion excellente · 1080p 60 FPS réglé automatiquement");
        for up in [1_000, 5_500, 7_000, 20_000] {
            let a = recommend(up, &GAME);
            assert!(!format!("{}{}", a.title, a.detail).contains("Mb/s") && a.tech.contains("Mb/s"), "chiffres au second plan");
        }
    }

    #[test]
    fn never_raises_the_preset() {
        let a = recommend(50_000, &CHAT);
        assert_eq!((a.video_kbps, a.quality, a.light), (4500, CHAT.quality, Light::Green));
        assert_eq!(effective(4500, Some(6000)), 4500);
        assert_eq!(effective(6000, Some(3500)), 3500);
        assert_eq!(effective(6000, None), 6000);
        assert_eq!(effective(6000, Some(100)), 2500, "jamais sous le minimum");
        let small = Style { quality: Quality { height: 480, fps: 24 }, ..GAME };
        assert_eq!(recommend(1_000, &small).quality, small.quality);
    }

    #[test]
    fn processor_encoding_gets_a_lighter_image() {
        let a = recommend(50_000, &Style { hw_encoder: false, ..GAME });
        assert_eq!((a.quality.to_string().as_str(), a.light), ("720p 30 FPS", Light::Green));
        assert!(a.detail.contains("allégée"));
    }

    #[test]
    fn profile_video_keeps_the_picture_shape() {
        let cfg = |bitrate_kbps, auto_quality| UserConfig { bitrate_kbps, auto_quality, ..Default::default() };
        let hd = (1920, 1080);
        assert_eq!(video(&GAME, hd, &cfg(Some(4500), true)), Video { output: (1280, 720), fps: 60, kbps: 4500 });
        assert_eq!(video(&GAME, (1080, 1920), &cfg(Some(3500), true)), Video { output: (720, 1280), fps: 30, kbps: 3500 });
        assert_eq!(video(&GAME, hd, &cfg(None, true)), Video { output: hd, fps: 60, kbps: 6000 });
        assert_eq!(video(&GAME, hd, &cfg(Some(4500), false)), Video { output: hd, fps: 60, kbps: 4500 }, "ancienne config : image inchangée");
        assert_eq!(shrink((3440, 1440), 720), (1720, 720));
        assert!([(2559, 1079), (1366, 768)].iter().all(|s| { let (w, h) = shrink(*s, 720); w % 2 == 0 && h == 720 }));
    }

    #[test]
    fn closed_obs_profile_keeps_every_other_setting() {
        let p = std::env::temp_dir().join(format!("ls-video-{}.ini", crate::util::short_id()));
        assert!(write_profile(&p, &Video { output: (1280, 720), fps: 60, kbps: 4500 }).is_err() && !p.exists(), "jamais de profil créé");
        std::fs::write(&p, "[Output]\r\nDelaySec=15\r\n\r\n[SimpleOutput]\r\nVBitrate=6000\r\nABitrate=160\r\n\r\n[Video]\r\nBaseCX=1920\r\nOutputCX=1920\r\nOutputCY=1080\r\nFPSCommon=60\r\n").unwrap();
        write_profile(&p, &Video { output: (1280, 720), fps: 30, kbps: 3500 }).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        for want in ["DelaySec=15", "VBitrate=3500", "ABitrate=160", "BaseCX=1920", "OutputCX=1280", "OutputCY=720", "FPSCommon=30"] {
            assert!(t.contains(want), "{want} absent : {t}");
        }
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn curl_output_and_sizes() {
        assert_eq!(parse_curl("1048576 0.120 0.920 200"), Some((1_048_576, 0.8, 200)));
        assert_eq!(parse_curl("1048576,000 0,1 0,9 200").map(|x| x.0), None, "nombre invalide");
        assert_eq!(parse_curl("0 0.1 0.2 000"), None);
        let (b, s, c) = parse_curl("393216 0.2 6.2 000").unwrap();
        assert_eq!((usable(b, s, c), kbps(b, s)), (Some(true), 524), "connexion lente : mesure partielle gardée");
        assert_eq!((usable(1 << 20, 0.8, 200), usable(1 << 20, 0.8, 0), usable(1 << 20, 3.0, 403)), (Some(false), None, None));
        assert_eq!(parse_curl(""), None);
        let (b, s, _) = parse_curl("5000000 0.5 4.5 200").unwrap();
        assert_eq!(kbps(b, s), 10_000);
        assert_eq!(main_size(10_000), 5_000_000);
        assert_eq!(main_size(100), MIN_MAIN_BYTES);
        assert_eq!(main_size(1_000_000), MAX_MAIN_BYTES);
        let n = noise(1000, 42);
        assert_eq!(n.len(), 1000);
        assert!(n.iter().filter(|b| **b == 0).count() < 20);
    }
}
