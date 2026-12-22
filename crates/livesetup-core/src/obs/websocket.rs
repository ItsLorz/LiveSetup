//! Activation du serveur obs-websocket (indispensable à l'Auto-Context et à la vérification
//! post-injection).
//!
//! Fichier : `<config>/plugin_config/obs-websocket/config.json` (OBS 28+, obs-websocket 5).
//! VERIFY(OBS) : clés `server_enabled`, `server_port`, `auth_required`, `server_password`,
//! `alerts_enabled`, `first_load` — observées sur obs-websocket 5.x ; le plugin lit ce fichier
//! au démarrage d'OBS, il faut donc l'écrire **OBS fermé** (fait pendant l'injection).
//!
//! Règles :
//! - on ne touche qu'à `server_enabled` (→ true) et, seulement si l'authentification est
//!   requise sans mot de passe, on génère un mot de passe aléatoire fort ;
//! - un serveur déjà activé garde son port (d'autres outils l'utilisent peut-être) ; un serveur que
//!   LiveSetup active prend le premier port libre si le sien est occupé ;
//! - un mot de passe existant et toute autre clé sont conservés tels quels ;
//! - le mot de passe n'est jamais journalisé ni copié ailleurs (le daemon le relit ici).
//! - obs-websocket écoute sur toutes les interfaces : l'authentification reste donc activée.

use crate::error::Result;
use crate::paths::ObsPaths;
use crate::util;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub enum Outcome {
    AlreadyEnabled,
    Enabled,
    Created,
}

pub fn config_path(obs: &ObsPaths) -> PathBuf {
    obs.plugin_config_dir.join("obs-websocket").join("config.json")
}

/// Active le serveur. À appeler OBS fermé.
pub fn enable(obs: &ObsPaths) -> Result<Outcome> {
    enable_with(obs, &util::port_free)
}

fn enable_with(obs: &ObsPaths, free: &dyn Fn(u16) -> bool) -> Result<Outcome> {
    let p = config_path(obs);
    let existing: Option<Value> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let (mut v, created) = match existing {
        Some(v @ Value::Object(_)) => (v, false),
        _ => (
            json!({ "alerts_enabled": false, "auth_required": true, "first_load": false, "server_port": 4455 }),
            true,
        ),
    };
    let enabled = v.get("server_enabled").and_then(Value::as_bool).unwrap_or(false);
    let auth = v.get("auth_required").and_then(Value::as_bool).unwrap_or(true);
    let has_pw = v.get("server_password").and_then(Value::as_str).map(|s| !s.is_empty()).unwrap_or(false);
    if enabled && (!auth || has_pw) {
        return Ok(Outcome::AlreadyEnabled);
    }
    v["server_enabled"] = json!(true);
    if auth && !has_pw {
        v["server_password"] = json!(util::random_password(24));
    }
    let port = v.get("server_port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(4455);
    let port = if enabled { port } else { (port..=port.saturating_add(20)).find(|p| free(*p)).unwrap_or(port) };
    v["server_port"] = json!(port);
    // `first_load = true` ferait afficher à OBS une boîte « mot de passe généré » au démarrage.
    v["first_load"] = json!(false);
    util::write_atomic(&p, serde_json::to_string_pretty(&v)?.as_bytes())?;
    Ok(if created { Outcome::Created } else { Outcome::Enabled })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn obs_at(root: &std::path::Path) -> ObsPaths {
        let cfg = root.join("obs-studio");
        fs::create_dir_all(cfg.join("basic/profiles")).unwrap();
        fs::create_dir_all(cfg.join("basic/scenes")).unwrap();
        ObsPaths::from_config_dir(cfg, false)
    }

    #[test]
    fn creates_enables_and_preserves() {
        let root = std::env::temp_dir().join(format!("ls-ws-{}", util::short_id()));
        let obs = obs_at(&root);
        assert_eq!(enable_with(&obs, &|_| true).unwrap(), Outcome::Created);
        let w = obs.websocket_config().unwrap();
        assert!(w.enabled && w.auth_required && w.port == 4455);
        let pw = w.password.clone().unwrap();
        assert_eq!(pw.len(), 24);
        assert_eq!(enable(&obs).unwrap(), Outcome::AlreadyEnabled, "idempotent");

        // Config existante désactivée, port et mot de passe personnalisés : conservés.
        fs::write(config_path(&obs), r#"{"server_enabled":false,"server_port":4460,"auth_required":true,"server_password":"monpass","alerts_enabled":true}"#).unwrap();
        assert_eq!(enable_with(&obs, &|_| true).unwrap(), Outcome::Enabled);
        let w = obs.websocket_config().unwrap();
        assert!(w.enabled);
        assert_eq!(w.port, 4460);
        assert_eq!(w.password.as_deref(), Some("monpass"));
        let raw: Value = serde_json::from_slice(&fs::read(config_path(&obs)).unwrap()).unwrap();
        assert_eq!(raw["alerts_enabled"], true);

        // Port occupé par un autre programme : le suivant, seulement si le serveur était éteint.
        fs::write(config_path(&obs), r#"{"server_enabled":false,"server_port":4455,"auth_required":true,"server_password":"p"}"#).unwrap();
        enable_with(&obs, &|p| p > 4456).unwrap();
        assert_eq!(obs.websocket_config().unwrap().port, 4457);
        fs::write(config_path(&obs), r#"{"server_enabled":true,"server_port":4455,"auth_required":true,"server_password":""}"#).unwrap();
        enable_with(&obs, &|_| false).unwrap();
        let w = obs.websocket_config().unwrap();
        assert_eq!(w.port, 4455, "serveur déjà activé : port conservé");
        assert!(w.password.is_some_and(|p| p.len() == 24), "jamais ouvert sans mot de passe");
        // Port illisible : valeur par défaut, jamais un numéro tronqué.
        fs::write(config_path(&obs), r#"{"server_enabled":true,"server_port":70000,"auth_required":false}"#).unwrap();
        assert_eq!(obs.websocket_config().unwrap().port, 4455);
        fs::remove_dir_all(root).unwrap();
    }
}
