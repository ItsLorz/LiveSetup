//! État du relais, publié par `livesetup-relay` (fichier JSON atomique, toutes les 2 s) et lu
//! par l'UI et par le daemon (infobulle de la zone de notification). Aucun secret.

use livesetup_core::paths::AppPaths;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TargetState {
    /// Relais lancé, flux d'OBS pas encore reçu.
    #[default]
    Waiting,
    Connecting,
    Live,
    /// Coupure : nouvelle tentative programmée (backoff).
    Retrying,
    /// Pas de clé enregistrée, ou clé refusée à répétition.
    Failed,
    Disabled,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TargetStatus {
    pub id: String,
    pub name: String,
    pub state: TargetState,
    pub bitrate_kbps: Option<u32>,
    /// Vitesse ffmpeg (1.0 = temps réel ; < 0,95 durablement = upload saturé).
    pub speed: Option<f32>,
    pub uptime_s: u64,
    pub restarts: u32,
    pub retry_in_s: Option<u64>,
    /// Dernière erreur, clés masquées.
    pub last_error: Option<String>,
    /// Heuristique : connexion refusée juste après l'ouverture, 3 fois de suite.
    pub suspect_key: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct RelayStatus {
    pub pid: u32,
    pub running: bool,
    pub updated_unix: u64,
    pub source_ready: bool,
    pub vertical_ready: bool,
    pub error: Option<String>,
    pub targets: Vec<TargetStatus>,
}

impl RelayStatus {
    pub fn path(app: &AppPaths) -> PathBuf {
        app.state_dir.join("relay-status.json")
    }
    pub fn stop_flag(app: &AppPaths) -> PathBuf {
        app.state_dir.join("relay.stop")
    }
    pub fn load(app: &AppPaths) -> Option<RelayStatus> {
        serde_json::from_slice(&std::fs::read(Self::path(app)).ok()?).ok()
    }
    /// Un état plus vieux que 10 s = relais arrêté (planté ou tué).
    pub fn fresh(&self) -> bool {
        self.running && livesetup_core::util::now_unix().saturating_sub(self.updated_unix) <= 10
    }
    pub fn save(&self, app: &AppPaths) {
        if let Ok(b) = serde_json::to_vec_pretty(self) {
            let _ = livesetup_core::util::write_atomic(&Self::path(app), &b);
        }
    }
    /// « Multistream 2/3 » pour l'infobulle.
    pub fn summary(&self) -> String {
        let active: Vec<_> = self.targets.iter().filter(|t| t.state != TargetState::Disabled).collect();
        let live = active.iter().filter(|t| t.state == TargetState::Live).count();
        if !self.source_ready {
            return "Multistream : en attente d'OBS".into();
        }
        let bad: Vec<&str> = active.iter().filter(|t| matches!(t.state, TargetState::Retrying | TargetState::Failed)).map(|t| t.name.as_str()).collect();
        if bad.is_empty() {
            format!("Multistream {live}/{}", active.len())
        } else {
            format!("Multistream {live}/{} · ⚠ {}", active.len(), bad.join(", "))
        }
    }
    /// Niveau global : 0 ok, 1 avertissement, 2 critique.
    pub fn level(&self) -> u8 {
        let active: Vec<_> = self.targets.iter().filter(|t| t.state != TargetState::Disabled).collect();
        if active.iter().all(|t| t.state == TargetState::Live) {
            0
        } else if active.iter().any(|t| t.state == TargetState::Live) {
            1
        } else {
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_and_level() {
        let t = |n: &str, s| TargetStatus { id: n.into(), name: n.into(), state: s, ..Default::default() };
        let mut st = RelayStatus { running: true, source_ready: true, targets: vec![t("Twitch", TargetState::Live), t("Kick", TargetState::Retrying), t("X", TargetState::Disabled)], ..Default::default() };
        assert_eq!(st.summary(), "Multistream 1/2 · ⚠ Kick");
        assert_eq!(st.level(), 1);
        st.targets[1].state = TargetState::Live;
        assert_eq!((st.summary().as_str(), st.level()), ("Multistream 2/2", 0));
        st.updated_unix = livesetup_core::util::now_unix();
        assert!(st.fresh());
        st.updated_unix -= 60;
        assert!(!st.fresh());
    }
}
