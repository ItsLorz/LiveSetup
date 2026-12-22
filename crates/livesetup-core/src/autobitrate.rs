//! Auto-Bitrate : du débit d'envoi mesuré au débit vidéo conseillé (3500 / 4500 / 6000 kb/s).
//!
//! La mesure elle-même (envoi HTTPS de données aléatoires pendant ~4 s, voir
//! `livesetup-ui/src/live.rs`) produit `size_upload`, `time_pretransfer` et `time_total` de curl
//! (variables `--write-out` documentées ✅). Tout le reste est ici, pur et testé.
//!
//! Règle : on n'utilise que 75 % de l'envoi mesuré (le reste absorbe les variations, le chat,
//! le jeu en ligne). Le débit conseillé ne dépasse jamais celui du style choisi.

use crate::destination::Light;
use serde::Serialize;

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

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Advice {
    pub upload_kbps: u32,
    /// Débit vidéo conseillé (≤ celui du style).
    pub video_kbps: u32,
    pub preset_kbps: u32,
    /// Palier que la connexion supporte, quel que soit le style (à enregistrer : un style plus
    /// gourmand choisi ensuite sera limité à ce palier). None = aucune limite.
    pub supported_kbps: Option<u32>,
    pub light: Light,
    pub title: String,
    pub detail: String,
}

/// Conseil pour un envoi mesuré, le débit vidéo du style et son débit audio.
pub fn recommend(upload_kbps: u32, preset_video_kbps: u32, audio_kbps: u32) -> Advice {
    let usable = upload_kbps as f64 * USABLE - audio_kbps as f64;
    let tier = TIERS.into_iter().find(|t| *t as f64 <= usable).unwrap_or(MIN_VIDEO_KBPS);
    let video = tier.min(preset_video_kbps).max(MIN_VIDEO_KBPS.min(preset_video_kbps));
    let mb = |k: u32| format!("{:.1}", k as f64 / 1000.0).replace('.', ",");
    let (light, title, detail) = if usable < MIN_VIDEO_KBPS as f64 {
        (
            Light::Red,
            format!("Connexion trop faible ({} Mb/s)", mb(upload_kbps)),
            format!("Il faut au moins {} Mb/s d'envoi pour un live fluide. Débit réglé au minimum ({} Mb/s) : passe en câble ou coupe les autres appareils, puis refais le test.", mb(((MIN_VIDEO_KBPS + audio_kbps) as f64 / USABLE) as u32), mb(video)),
        )
    } else if video < preset_video_kbps {
        (
            Light::Orange,
            format!("Débit adapté : {} Mb/s", mb(video)),
            format!("Ta connexion envoie {} Mb/s : LiveSetup règle OBS sur {} Mb/s au lieu de {} pour éviter les coupures.", mb(upload_kbps), mb(video), mb(preset_video_kbps)),
        )
    } else {
        (
            Light::Green,
            format!("Ça passe : qualité maximale ({} Mb/s)", mb(video)),
            format!("Ta connexion envoie {} Mb/s, largement assez pour ce style.", mb(upload_kbps)),
        )
    };
    Advice { upload_kbps, video_kbps: video, preset_kbps: preset_video_kbps, supported_kbps: (tier < TIERS[0]).then_some(tier), light, title, detail }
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

    #[test]
    fn tiers_follow_the_upload() {
        let a = recommend(20_000, 6000, 160);
        assert_eq!((a.video_kbps, a.light), (6000, Light::Green));
        assert_eq!(recommend(7_000, 6000, 160).video_kbps, 4500); // 5250 - 160 = 5090
        assert_eq!(recommend(7_000, 4500, 160).supported_kbps, Some(4500));
        assert_eq!(recommend(20_000, 4500, 160).supported_kbps, None, "aucune limite");
        assert_eq!(recommend(5_500, 6000, 160).video_kbps, 3500); // 4125 - 160 = 3965
        let a = recommend(5_500, 6000, 160);
        assert_eq!(a.light, Light::Orange);
        assert!(a.detail.contains("3,5 Mb/s au lieu de 6,0"), "{}", a.detail);
        let a = recommend(2_000, 6000, 160);
        assert_eq!((a.video_kbps, a.light), (2500, Light::Red));
    }

    #[test]
    fn never_raises_the_preset() {
        let a = recommend(50_000, 4500, 160);
        assert_eq!((a.video_kbps, a.light), (4500, Light::Green));
        assert_eq!(effective(4500, Some(6000)), 4500);
        assert_eq!(effective(6000, Some(3500)), 3500);
        assert_eq!(effective(6000, None), 6000);
        assert_eq!(effective(6000, Some(100)), 2500, "jamais sous le minimum");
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
