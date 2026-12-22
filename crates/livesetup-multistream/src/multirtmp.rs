//! Pont optionnel `obs-multi-rtmp` (plugin tiers « Multiple RTMP outputs »).
//!
//! Ce que LiveSetup fait :
//! - détection de la DLL ([`livesetup_core::obs::plugins`]) ;
//! - compatibilité **constatée** avec l'OBS installé : lecture du dernier journal d'OBS
//!   (`logs/*.txt`, aucune donnée secrète — OBS n'y écrit pas les clés) ; un module chargé
//!   apparaît dans la section « Loaded Modules: » ✅ (format du journal d'OBS) ; un échec de
//!   chargement est journalisé par OBS sous la forme `Failed to load module file '…'` ✅ ;
//! - alerte d'upload / débit cumulé (pré-vol, `Mode::MultiRtmp`) ;
//! - sauvegarde de `plugin_config/obs-multi-rtmp` dans chaque snapshot (rollback).
//!
//! Ce que LiveSetup ne fait pas : écrire la configuration du plugin. Son format est interne et
//! a changé entre versions (VERIFY : emplacement `plugin_config/obs-multi-rtmp/` vs données de
//! la collection). Les cibles s'ajoutent dans le dock « Multiple output » du plugin, guidées
//! par [`guide`].

use crate::target::{Config, Feed};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LogCheck {
    pub log_file: Option<PathBuf>,
    /// `Some(true)` chargé ; `Some(false)` échec de chargement ; `None` : indéterminé.
    pub loaded: Option<bool>,
    pub obs_version: Option<String>,
}

/// Journal d'OBS le plus récent.
pub fn latest_log(obs_config_dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(obs_config_dir.join("logs")).ok()?;
    rd.flatten()
        .filter(|e| e.path().extension().map(|x| x == "txt").unwrap_or(false))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

pub fn check_log_text(text: &str, module: &str) -> (Option<bool>, Option<String>) {
    let dll = format!("{module}.dll");
    let failed = text.lines().any(|l| l.contains("Failed to load module") && l.contains(&dll));
    // Section des modules chargés : lignes indentées après « Loaded Modules: ».
    let mut in_loaded = false;
    let mut loaded = false;
    for l in text.lines() {
        let body = l.split_once(": ").map(|(_, b)| b).unwrap_or(l);
        if body.trim_start().starts_with("Loaded Modules:") {
            in_loaded = true;
            continue;
        }
        if in_loaded {
            let item = body.trim();
            if item.is_empty() || item.starts_with("==") {
                in_loaded = false;
            } else if item == dll {
                loaded = true;
            }
        }
    }
    let version = text.lines().find_map(|l| l.split_once("OBS ").and_then(|(_, r)| r.split_whitespace().next()).filter(|v| v.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)).map(String::from));
    let state = if failed { Some(false) } else if loaded { Some(true) } else { None };
    (state, version)
}

pub fn check(obs_config_dir: &Path) -> LogCheck {
    let log_file = latest_log(obs_config_dir);
    let (loaded, obs_version) = log_file.as_ref().and_then(|p| std::fs::read(p).ok()).map(|b| check_log_text(&String::from_utf8_lossy(&b), "obs-multi-rtmp")).unwrap_or((None, None));
    LogCheck { log_file, loaded, obs_version }
}

/// Guide pas-à-pas (sans clé) pour reporter les cibles dans le dock du plugin.
pub fn guide(cfg: &Config) -> String {
    let mut s = String::from("# obs-multi-rtmp — cibles à ajouter dans le dock « Multiple output »\n\nUn snapshot LiveSetup sauvegarde la configuration du plugin avant toute injection.\n\n");
    for (i, t) in cfg.enabled().enumerate() {
        let src = if t.feed == Feed::Vertical { " — **9:16 : nécessite un encodeur/canevas vertical**" } else { "" };
        s += &format!("{}. **{}** ({}) — serveur `{}` — clé : bouton « Copier la clé » de LiveSetup{src}\n", i + 1, t.name, t.platform.label(), t.ingest);
    }
    s += "\nChoisis « Partager l'encodeur principal » quand le plugin le propose : un seul encodage, mais l'upload reste multiplié par le nombre de cibles.\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "10:00:00.000: OBS 33.0.3 (64-bit, windows)\n10:00:01.000: ---------------------------------\n10:00:01.000: Loaded Modules:\n10:00:01.000:   obs-multi-rtmp.dll\n10:00:01.000:   obs-browser.dll\n10:00:01.000: ==== Startup complete ===============================================\n";

    #[test]
    fn reads_loaded_and_failed_modules() {
        assert_eq!(check_log_text(LOG, "obs-multi-rtmp"), (Some(true), Some("33.0.3".into())));
        let failed = "10:00:00.000: OBS 33.0.3 (64-bit, windows)\n10:00:00.500: Failed to load module file 'C:/ProgramData/obs-studio/plugins/obs-multi-rtmp/bin/64bit/obs-multi-rtmp.dll': 126\n";
        assert_eq!(check_log_text(failed, "obs-multi-rtmp").0, Some(false));
        assert_eq!(check_log_text("10:00: OBS 33.0.3 (64-bit)\n", "obs-multi-rtmp").0, None);
    }

    #[test]
    fn latest_log_and_guide() {
        let d = std::env::temp_dir().join(format!("ls-mr-{}", livesetup_core::util::short_id()));
        std::fs::create_dir_all(d.join("logs")).unwrap();
        std::fs::write(d.join("logs/2026-12-21 10-00-00.txt"), LOG).unwrap();
        let c = check(&d);
        assert_eq!(c.loaded, Some(true));
        std::fs::remove_dir_all(d).unwrap();
        let g = guide(&Config::default());
        assert!(g.contains("Multiple output") && !g.contains("live_"));
    }
}
