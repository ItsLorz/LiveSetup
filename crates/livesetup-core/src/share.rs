//! « Partager ma config » : fichier `.livesetup` (JSON) que l'on peut envoyer à un ami ou garder
//! de côté.
//!
//! **Contient** : le style (preset), la destination, le look complet (thème, couleurs, textes,
//! police, compte à rebours, pseudo et réseaux publics) et l'option « rediffusion sans musique ».
//!
//! **Ne contient jamais** :
//! - clés de stream, URL de serveur ;
//! - URL de widgets tiers (elles portent un jeton) ;
//! - identifiants matériels (micro, webcam, écran) ;
//! - débit mesuré, chemins locaux.
//!
//! Ces données ne sont même pas dans [`UserConfig`] (elles sont chiffrées à part, ou propres au
//! PC). L'export repasse quand même un filtre défensif, et l'import refuse un fichier qui en
//! contiendrait.

use crate::config::UserConfig;
use crate::destination::Destination;
use crate::error::{Error, Result};
use crate::overlay::{Branding, Social};
use serde::{Deserialize, Serialize};

pub const EXTENSION: &str = "livesetup";
pub const FORMAT: &str = "livesetup-config";
pub const VERSION: u32 = 1;
/// Un fichier de config fait quelques Ko : au-delà, ce n'est pas un fichier LiveSetup.
pub const MAX_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shared {
    pub format: String,
    pub version: u32,
    pub generator: String,
    pub exported_utc: String,
    /// Style de stream (`fps-competitif`, `lets-play`…).
    pub preset_id: String,
    /// `twitch` | `tiktok` | `both`.
    pub destination: String,
    pub branding: Branding,
    #[serde(default)]
    pub vod_safe: bool,
    /// Raccourcis du Streamdeck (absents des fichiers de la v1.0 partie 1 → inchangés à l'import).
    #[serde(default)]
    pub hotkeys: Option<crate::hotkeys::Hotkeys>,
}

/// Résultat d'un import : la config locale mise à jour et le style à sélectionner.
#[derive(Debug, Clone)]
pub struct Imported {
    pub cfg: UserConfig,
    pub preset_id: String,
    pub theme: String,
}

/// Réseau public : on ne garde qu'un identifiant propre. Une adresse avec paramètres (`?…`,
/// `#…`) peut cacher un jeton : elle est réduite à son chemin, ou écartée.
fn clean_social(s: &Social) -> Option<Social> {
    let h = s.handle.trim();
    let h = h.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
    if h.is_empty() || looks_secret(h) {
        return None;
    }
    Some(Social { network: s.network.clone(), handle: h.to_string() })
}

/// Repère ce qui ressemble à un secret : clé Twitch (`live_<chiffres>_<≥20 car.>`), adresse
/// d'ingest, jeton ou adresse de widget tiers.
pub fn looks_secret(text: &str) -> bool {
    let t = text.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "rtmp://", "rtmps://", "srt://", "oauth", "token=", "access_token", "key=", "streamkey", "stream_key",
        "streamelements.com/overlay", "streamlabs.com/alert-box", "streamlabs.com/widgets", "streamlabs.com/chat-box",
    ];
    if MARKERS.iter().any(|m| t.contains(m)) {
        return true;
    }
    // Clé Twitch : live_123456789_AbCdEf… (le préfixe seul, ex. pseudo « live_gamer », passe).
    let mut rest = t.as_str();
    while let Some(i) = rest.find("live_") {
        let after = &rest[i + 5..];
        let digits = after.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits >= 5 && after[digits..].starts_with('_') {
            let tail = after[digits + 1..].chars().take_while(|c| c.is_ascii_alphanumeric()).count();
            if tail >= 20 {
                return true;
            }
        }
        rest = after;
    }
    false
}

fn all_text(b: &Branding) -> Vec<&str> {
    let mut v = vec![
        b.pseudo.as_str(),
        b.font.as_str(),
        b.starting_title.as_str(),
        b.brb_title.as_str(),
        b.ending_title.as_str(),
        b.starting_subtitle.as_str(),
        b.brb_subtitle.as_str(),
        b.ending_subtitle.as_str(),
        b.goal.label.as_str(),
    ];
    v.extend(b.socials.iter().map(|s| s.handle.as_str()));
    v
}

/// Construit le contenu du fichier `.livesetup`.
pub fn export(cfg: &UserConfig, preset_id: &str) -> Result<String> {
    if crate::preset::find(preset_id, None).is_err() {
        return Err(Error::Config(format!("style « {preset_id} » inconnu")));
    }
    let mut branding = cfg.branding.clone();
    // Le nombre de followers est celui d'un compte, pas d'un look.
    (branding.goal.current, branding.goal.tiktok_current) = (0, 0);
    branding.socials = branding.socials.iter().filter_map(clean_social).collect();
    let errs = branding.validate();
    if !errs.is_empty() {
        return Err(Error::Config(errs.join(" ; ")));
    }
    if all_text(&branding).iter().any(|t| looks_secret(t)) {
        return Err(Error::Config("un texte de ton look ressemble à une clé ou à un lien privé : retire-le avant de partager".into()));
    }
    let shared = Shared {
        format: FORMAT.into(),
        version: VERSION,
        generator: format!("LiveSetup {}", env!("CARGO_PKG_VERSION")),
        exported_utc: crate::util::utc_iso(crate::util::now_unix()),
        preset_id: preset_id.into(),
        destination: cfg.destination().as_str().into(),
        branding,
        vod_safe: cfg.vod_safe,
        hotkeys: cfg.hotkeys.validated().ok(),
    };
    Ok(serde_json::to_string_pretty(&shared)?)
}

/// Lit un fichier `.livesetup` et l'applique à la config locale.
/// `keep_identity` : garde le pseudo et les réseaux actuels (on reprend le style d'un ami
/// sans prendre son nom). Le matériel, la calibration et les secrets ne sont jamais touchés.
pub fn import(text: &str, current: &UserConfig, keep_identity: bool) -> Result<Imported> {
    if text.len() > MAX_BYTES {
        return Err(Error::Config("ce fichier est trop gros pour être une config LiveSetup".into()));
    }
    let text = text.trim_start_matches('\u{feff}');
    let s: Shared = serde_json::from_str(text).map_err(|e| Error::Config(format!("ce fichier n'est pas une config LiveSetup lisible ({e})")))?;
    if s.format != FORMAT {
        return Err(Error::Config("ce fichier n'est pas une config LiveSetup".into()));
    }
    if s.version == 0 || s.version > VERSION {
        return Err(Error::Config(format!("config créée par une version plus récente de LiveSetup (format {}) : mets LiveSetup à jour", s.version)));
    }
    if crate::preset::find(&s.preset_id, None).is_err() {
        return Err(Error::Config(format!("style « {} » inconnu de cette version de LiveSetup", s.preset_id)));
    }
    if !["twitch", "tiktok", "both"].contains(&s.destination.as_str()) {
        return Err(Error::Config(format!("destination « {} » inconnue", s.destination)));
    }
    if all_text(&s.branding).iter().any(|t| looks_secret(t)) {
        return Err(Error::Config("ce fichier contient ce qui ressemble à une clé ou à un lien privé : import refusé".into()));
    }
    let mut branding = s.branding;
    if let Some(theme) = crate::overlay::canonical_theme(&branding.theme) {
        branding.theme = theme.to_string();
    }
    branding.goal.upgrade();
    (branding.goal.current, branding.goal.tiktok_current) = (current.branding.goal.current, current.branding.goal.tiktok_current);
    if keep_identity {
        branding.pseudo = current.branding.pseudo.clone();
        branding.socials = current.branding.socials.clone();
    }
    let errs = branding.validate();
    if !errs.is_empty() {
        return Err(Error::Config(format!("look invalide : {}", errs.join(" ; "))));
    }
    let dest = Destination::parse(&s.destination);
    let mut cfg = current.clone();
    cfg.branding = branding;
    cfg.destination = dest.as_str().into();
    cfg.format = dest.main_format().into();
    cfg.vod_safe = s.vod_safe;
    if let Some(h) = s.hotkeys {
        cfg.hotkeys = h.validated().map_err(|e| Error::Config(format!("raccourcis invalides : {e}")))?;
    }
    Ok(Imported { theme: cfg.branding.theme.clone(), cfg, preset_id: s.preset_id })
}

/// Nom de fichier proposé : `<pseudo>-<style>.livesetup`, réduit à [A-Za-z0-9_-].
pub fn file_name(cfg: &UserConfig, preset_id: &str) -> String {
    let clean = |s: &str| -> String {
        let s = crate::util::ascii_fold(s);
        let s: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
        s.trim_matches('-').chars().take(40).collect()
    };
    let who = clean(&cfg.branding.pseudo);
    let who = if who.is_empty() { "config".to_string() } else { who };
    format!("{who}-{}.{EXTENSION}", clean(preset_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DeviceRef, Devices};

    fn sample() -> UserConfig {
        let mut c = UserConfig::default();
        c.branding.pseudo = "ItsLorz".into();
        c.branding.theme = "holo-topo".into();
        c.branding.accent = "#FF3366".into();
        c.branding.socials = vec![
            Social { network: "twitch".into(), handle: "https://twitch.tv/ItsLorz".into() },
            Social { network: "web".into(), handle: "https://exemple.fr/page?token=abc123".into() },
        ];
        c.audio_mapping.insert("mic".into(), DeviceRef { id: "{0.0.1.00000000}.{secret-device}".into(), name: "Micro USB".into() });
        c.devices = Devices { webcam_device_id: Some("HD Pro Webcam C920:\\\\?\\usb#vid".into()), monitor_id: Some("\\\\?\\DISPLAY#GSM".into()) };
        c.calibrated = true;
        c.destination = "both".into();
        c.vod_safe = true;
        c
    }

    #[test]
    fn export_keeps_the_look_and_drops_everything_local_or_private() {
        let txt = export(&sample(), "lets-play").unwrap();
        assert!(txt.contains("ItsLorz") && txt.contains("#FF3366") && txt.contains("\"holo-topo\""));
        assert!(txt.contains("\"vod_safe\": true") && txt.contains("\"both\""));
        for leak in ["token", "secret-device", "C920", "DISPLAY", "audio_mapping", "calibrated", "devices"] {
            assert!(!txt.contains(leak), "« {leak} » ne doit pas sortir du PC");
        }
        assert!(txt.contains("https://exemple.fr/page\""), "adresse réduite à son chemin");
    }

    #[test]
    fn export_refuses_a_look_containing_a_key() {
        let mut c = sample();
        c.branding.ending_title = "live_123456789_abcdefghijklmnopqrstuvwxyz".into();
        assert!(export(&c, "lets-play").is_err());
        c.branding.ending_title = "live_gamer merci !".into();
        assert!(export(&c, "lets-play").is_ok(), "un pseudo qui commence par live_ n'est pas une clé");
    }

    #[test]
    fn import_roundtrip_never_touches_hardware() {
        let src = sample();
        let txt = export(&src, "lets-play").unwrap();
        let mut mine = UserConfig::default();
        mine.branding.pseudo = "Moi".into();
        mine.audio_mapping.insert("mic".into(), DeviceRef { id: "mon-micro".into(), name: "Mon micro".into() });
        mine.calibrated = true;

        let got = import(&txt, &mine, false).unwrap();
        assert_eq!(got.preset_id, "lets-play");
        assert_eq!(got.cfg.branding.pseudo, "ItsLorz");
        assert_eq!(got.cfg.branding.accent, "#FF3366");
        assert_eq!(got.cfg.destination, "both");
        assert_eq!(got.cfg.format, "horizontal");
        assert!(got.cfg.vod_safe);
        assert_eq!(got.cfg.hotkeys.camera, "F9", "raccourcis transportés");
        assert_eq!(got.cfg.hotkeys, src.hotkeys);
        let cut = txt.find(",\n  \"hotkeys\"").unwrap();
        let old_file = format!("{}\n}}", &txt[..cut]);
        assert!(!old_file.contains("hotkeys"), "fichier partie 1 simulé");
        let mut custom = mine.clone();
        custom.hotkeys.mute = "Ctrl+M".into();
        assert_eq!(import(&old_file, &custom, false).unwrap().cfg.hotkeys.mute, "Ctrl+M", "fichier sans raccourcis : les miens restent");
        assert_eq!(import(&txt.replace("\"F10\"", "\"Num4\""), &mine, false).unwrap().cfg.hotkeys.mute, "Num4", "touche seule acceptée");
        assert_eq!(import(&txt.replace("\"F10\"", "\"G3\""), &mine, false).unwrap().cfg.hotkeys.mute, "G3", "touche macro transportée");
        assert!(import(&txt.replace("\"F10\"", "\"F9\""), &mine, false).is_err(), "touche en double refusée");
        assert!(import(&txt.replace("\"F10\"", "\"<b>\""), &mine, false).is_err(), "texte inconnu refusé");
        // Fichier de la v1.0 : Pause et Micro seulement.
        let v1 = format!("{},\n  \"hotkeys\": {{ \"enabled\": true, \"pause\": \"F2\", \"mute\": \"F10\" }}\n}}", &txt[..cut]);
        let h = import(&v1, &mine, false).unwrap().cfg.hotkeys;
        assert_eq!((h.starting.as_str(), h.game.as_str(), h.camera.as_str()), ("F1", "", "F2"));
        assert_eq!(got.cfg.audio_mapping["mic"].id, "mon-micro", "le matériel local est conservé");
        assert!(got.cfg.calibrated);

        let kept = import(&txt, &mine, true).unwrap();
        assert_eq!(kept.cfg.branding.pseudo, "Moi");
        assert!(kept.cfg.branding.socials.is_empty());
        assert_eq!(kept.cfg.branding.accent, "#FF3366");
    }

    #[test]
    fn import_rejects_foreign_newer_or_dangerous_files() {
        let base = UserConfig::default();
        assert!(import("pas du json", &base, false).is_err());
        assert!(import(&"x".repeat(MAX_BYTES + 1), &base, false).is_err());
        let good = export(&sample(), "lets-play").unwrap();
        assert!(import(&good.replace(FORMAT, "autre-chose"), &base, false).is_err());
        assert!(import(&good.replace("\"version\": 1", "\"version\": 99"), &base, false).is_err());
        assert!(import(&good.replace("\"lets-play\"", "\"inexistant\""), &base, false).is_err());
        assert!(import(&good.replace("\"vod_safe\"", "\"stream_key\": \"x\", \"vod_safe\""), &base, false).is_err(), "champ inconnu refusé");
        let with_key = good.replace("ItsLorz\"", "live_123456789_abcdefghijklmnopqrstuvwxyz\"");
        assert!(import(&with_key, &base, false).is_err());
        assert!(import(&format!("\u{feff}{good}"), &base, false).is_ok(), "BOM toléré");
    }

    #[test]
    fn file_name_is_safe() {
        let mut c = UserConfig::default();
        c.branding.pseudo = "Lörz ✨ <x>".into();
        let n = file_name(&c, "fps-competitif");
        assert!(n.starts_with("Lorz") && n.ends_with("-fps-competitif.livesetup"), "{n}");
        assert!(n.chars().all(|ch| ch.is_ascii_alphanumeric() || "-_.".contains(ch)), "{n}");
        c.branding.pseudo = "✨".into();
        assert_eq!(file_name(&c, "lets-play"), "config-lets-play.livesetup");
    }
}
