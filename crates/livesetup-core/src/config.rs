//! Configuration **locale** de l'utilisateur (`%APPDATA%\LiveSetup\config.toml`) :
//! marque/overlays, mapping audio issu de la calibration, identifiants de périphériques.
//! Jamais partagée, jamais incluse dans un preset. Ne contient aucun secret
//! (les secrets optionnels passent par [`crate::secrets`], chiffrés DPAPI).

use crate::error::{Error, IoCtx, Result};
use crate::overlay::Branding;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DeviceRef {
    /// ID d'endpoint WASAPI (stable tant que le périphérique n'est pas réinstallé).
    pub id: String,
    /// Nom convivial au moment de la calibration (sert au repli par nom si l'ID a changé).
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Devices {
    pub webcam_device_id: Option<String>,
    pub monitor_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct UserConfig {
    pub branding: Branding,
    /// rôle (mic, game, chat, music, monitoring) → périphérique.
    pub audio_mapping: BTreeMap<String, DeviceRef>,
    pub devices: Devices,
    pub calibrated: bool,
    /// Format du stream : `horizontal` (16:9, défaut) ou `vertical` (9:16, TikTok / Shorts).
    pub format: String,
    /// Parcours débutant : `twitch` (défaut), `tiktok` ou `both` (voir [`crate::destination`]).
    /// Vide = ancienne config : déduit de `format`.
    pub destination: String,
    /// TikTok sans clé de stream : l'image part dans TikTok LIVE Studio par la caméra virtuelle d'OBS
    /// (voir [`crate::tiktok_studio`]).
    pub tiktok_studio: bool,
    /// « Exclure ma musique de la rediffusion Twitch » : piste VOD Twitch (piste 2) sans la
    /// source Musique (voir [crate::obs::profile] et [crate::obs::collection]).
    pub vod_safe: bool,
    /// Ne pas ouvrir la fenêtre « Chat Twitch » dans OBS (elle y est par défaut) : voir
    /// [`crate::obs::docks`].
    pub hide_chat_dock: bool,
    /// Débit vidéo conseillé par le test de connexion (Auto-Bitrate), en kb/s. Ne relève jamais
    /// le débit du style : voir [`crate::autobitrate::effective`].
    pub bitrate_kbps: Option<u32>,
    /// Le test de connexion règle aussi la définition et les images par seconde. Faux tant qu'aucun
    /// test n'a été fait, ou si désactivé dans le Mode Avancé : voir [`crate::autobitrate::video`].
    pub auto_quality: bool,
    /// Délai du stream (anti stream-hack) en secondes, 0 = désactivé. Voir [`crate::delay`].
    pub stream_delay_sec: u32,
    /// Raccourcis globaux du Streamdeck (daemon).
    pub hotkeys: crate::hotkeys::Hotkeys,
}

impl UserConfig {
    /// Destination choisie (ancienne config sans champ : 9:16 ⇒ TikTok, sinon Twitch).
    pub fn destination(&self) -> crate::destination::Destination {
        if self.destination.is_empty() && self.format == "vertical" {
            return crate::destination::Destination::Tiktok;
        }
        crate::destination::Destination::parse(&self.destination)
    }
}

impl UserConfig {
    pub fn load(path: &Path) -> Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(s) => {
                let mut cfg: Self = toml::from_str(&s).map_err(|e| Error::Config(format!("{} : {e}", path.display())))?;
                cfg.upgrade();
                Ok(cfg)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).ctx(path),
        }
    }

    /// Réglages d'une version précédente : look renommé (ex. studio → relax-deluxe) et titres anglais
    /// proposés par le premier Relax Deluxe. Un titre écrit par l'utilisateur n'est jamais modifié.
    fn upgrade(&mut self) {
        let b = &mut self.branding;
        if let Some(id) = crate::overlay::canonical_theme(&b.theme) {
            b.theme = id.to_string();
        }
        b.goal.upgrade();
        let fr = crate::overlay::THEMES[0].texts;
        for (title, en, fr) in [
            (&mut b.starting_title, "Stream is / starting.", fr[0]),
            (&mut b.brb_title, "Quick break. / Have a stretch.", fr[2]),
            (&mut b.ending_title, "Thanks for watching. / We had fun!", fr[4]),
        ] {
            if title == en {
                *title = fr.to_string();
            }
        }
    }

    /// Comme [`Self::load`], mais un fichier abîmé (coupure de courant, édition à la main) ne bloque
    /// pas l'application : copie gardée à côté, réglages lisibles conservés, défauts pour le reste.
    /// Renvoie le chemin de la copie s'il y a eu réparation.
    pub fn load_or_repair(path: &Path) -> Result<(Self, Option<PathBuf>)> {
        match Self::load(path) {
            Ok(c) => return Ok((c, None)),
            Err(Error::Config(_)) => {}
            Err(e) if matches!(&e, Error::Io { source, .. } if source.kind() == std::io::ErrorKind::InvalidData) => {}
            Err(e) => return Err(e),
        }
        let raw = std::fs::read(path).ctx(path)?;
        let copy = keep_damaged(path, &raw)?;
        let cfg = Self::salvage(&String::from_utf8_lossy(&raw));
        cfg.save(path)?;
        Ok((cfg, Some(copy)))
    }

    fn salvage(text: &str) -> Self {
        let table = salvage_table(text, |t| t.clone().try_into::<Self>().is_ok());
        let mut cfg: Self = table.try_into().unwrap_or_default();
        cfg.upgrade();
        if !cfg.branding.validate().is_empty() {
            let with_name = Branding { pseudo: cfg.branding.pseudo.clone(), ..Default::default() };
            cfg.branding = if with_name.validate().is_empty() { with_name } else { Branding::default() };
        }
        cfg
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let errs = self.branding.validate();
        if !errs.is_empty() {
            return Err(Error::Config(errs.join(" ; ")));
        }
        let s = toml::to_string_pretty(self).map_err(|e| Error::Config(e.to_string()))?;
        util::write_atomic(path, format!("# LiveSetup — configuration locale (ne pas partager)\n{s}").as_bytes())
    }
}

/// Copie du fichier abîmé, à côté de l'original (`config.abime-<horodatage>.toml`).
pub fn keep_damaged(path: &Path, raw: &[u8]) -> Result<PathBuf> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let copy = path.with_file_name(format!("{stem}.abime-{}.toml", util::now_unix()));
    util::write_atomic(&copy, raw)?;
    Ok(copy)
}

/// Plus grand sous-ensemble lisible d'un TOML abîmé : les lignes illisibles sont retirées, puis
/// chaque réglage refusé par `valid` est écarté seul (sections comprises).
pub fn salvage_table(text: &str, valid: impl Fn(&toml::Table) -> bool) -> toml::Table {
    let mut lines: Vec<&str> = text.lines().collect();
    let table = loop {
        let doc = lines.join("\n");
        match doc.parse::<toml::Table>() {
            Ok(t) => break t,
            Err(_) if lines.is_empty() => break toml::Table::new(),
            Err(e) => {
                let at = e.span().map(|s| s.start.min(doc.len())).unwrap_or(doc.len());
                let n = doc.as_bytes()[..at].iter().filter(|b| **b == b'\n').count();
                lines.remove(n.min(lines.len() - 1));
            }
        }
    };
    let mut good = toml::Table::new();
    for (k, v) in table {
        let mut next = good.clone();
        next.insert(k.clone(), v.clone());
        if valid(&next) {
            good = next;
            continue;
        }
        let toml::Value::Table(section) = v else { continue };
        let mut kept = toml::Table::new();
        for (sk, sv) in section {
            let mut s = kept.clone();
            s.insert(sk, sv);
            let mut next = good.clone();
            next.insert(k.clone(), toml::Value::Table(s.clone()));
            if valid(&next) {
                kept = s;
            }
        }
        good.insert(k, toml::Value::Table(kept));
    }
    good
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_file_is_copied_and_readable_settings_survive() {
        let dir = std::env::temp_dir().join(format!("ls-cfg-{}", util::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("config.toml");
        // Une valeur du mauvais type, un champ inconnu, une ligne coupée.
        let bad = "format = \"vertical\"\nbitrate_kbps = \"beaucoup\"\n\n[branding]\npseudo = \"Lorzkr\"\ninconnu = 3\n\n[hotkeys]\nenabled = false\npause = \"F8\"\nmute = \"F1";
        std::fs::write(&p, bad).unwrap();
        assert!(UserConfig::load(&p).is_err(), "lecture stricte : erreur");
        let (c, copy) = UserConfig::load_or_repair(&p).unwrap();
        assert_eq!((c.format.as_str(), c.branding.pseudo.as_str(), c.bitrate_kbps), ("vertical", "Lorzkr", None));
        assert!(!c.hotkeys.enabled && c.hotkeys.camera == "F8", "raccourcis désactivés : ils le restent");
        assert_eq!(std::fs::read_to_string(copy.unwrap()).unwrap(), bad, "original gardé");
        assert_eq!(UserConfig::load_or_repair(&p).unwrap(), (c, None), "fichier réparé");
        // Coupure de courant : fichier rempli de zéros.
        std::fs::write(&p, [0u8; 300]).unwrap();
        let (c, copy) = UserConfig::load_or_repair(&p).unwrap();
        assert!(c == UserConfig::default() && copy.is_some());
        std::fs::write(&p, [0xFFu8, 0xFE, 0x00]).unwrap();
        assert_eq!(UserConfig::load_or_repair(&p).unwrap().0, UserConfig::default(), "pas de l'UTF-8");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn roundtrip() {
        let p = std::env::temp_dir().join(format!("ls-cfg-{}.toml", util::short_id()));
        let mut c = UserConfig::default();
        c.audio_mapping.insert("mic".into(), DeviceRef { id: "{0.0.1.00000000}.{x}".into(), name: "Micro USB".into() });
        c.save(&p).unwrap();
        assert_eq!(UserConfig::load(&p).unwrap(), c);
        std::fs::remove_file(p).unwrap();
        assert_eq!(UserConfig::load(&std::env::temp_dir().join("ls-absent-dir").join("none.toml")).unwrap(), UserConfig::default());
    }

    #[test]
    fn old_english_titles_become_french() {
        let dir = std::env::temp_dir().join(format!("ls-titres-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("config.toml");
        std::fs::write(&f, "[branding]\ntheme = \"tryhard\"\nstarting_title = \"Stream is / starting.\"\nbrb_title = \"Je mange / une pomme\"\n").unwrap();
        let b = UserConfig::load(&f).unwrap().branding;
        assert_eq!((b.theme.as_str(), b.starting_title.as_str(), b.brb_title.as_str()), ("black-white", "Le live / commence bientôt.", "Je mange / une pomme"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
