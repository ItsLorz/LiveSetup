//! Service de diffusion d'OBS pour chaque mode, appliqué par obs-websocket v5
//! (`SetStreamServiceSettings`, ✅ requête documentée ; OBS l'enregistre lui-même dans le
//! `service.json` du profil courant — LiveSetup n'écrit jamais ce fichier).
//!
//! Avant tout remplacement, le service courant est lu (`GetStreamServiceSettings`) et
//! sauvegardé **chiffré** (DPAPI, secret `ms-obs-service-backup`) : il contient la clé de stream
//! de l'utilisateur. [`restore_payload`] le rend tel quel.
//!
//! Champs (format des services d'OBS, VERIFY(OBS) 33.0.3 en test réel) :
//! - `rtmp_custom` : `{ server, key, use_auth: false }` ;
//! - `rtmp_common` : `{ service: "Restream.io", server, key }` — le nom doit correspondre à
//!   l'entrée de `rtmp-services/services.json` livrée avec OBS.

use crate::mediamtx;
use crate::target::{Config, Feed};
use serde_json::{json, Value};

/// Serveur d'ingestion Restream (✅ « Autodetect » de leur documentation OBS).
pub const RESTREAM_SERVER: &str = "rtmp://live.restream.io/live";
pub const RESTREAM_SERVICE_NAME: &str = "Restream.io";

/// (type, réglages) pour publier vers le relais LiveSetup.
pub fn relay_service(cfg: &Config, feed: Feed, vps_pass: Option<&str>) -> (&'static str, Value) {
    let (server, key) = mediamtx::obs_publish_target(cfg, feed, vps_pass);
    ("rtmp_custom", json!({ "server": server, "key": key, "use_auth": false }))
}

/// (type, réglages) pour le service natif Restream d'OBS.
pub fn restream_service(key: &str) -> (&'static str, Value) {
    ("rtmp_common", json!({ "service": RESTREAM_SERVICE_NAME, "server": RESTREAM_SERVER, "key": key }))
}

/// Réponse de `GetStreamServiceSettings` → contenu à chiffrer pour la sauvegarde.
pub fn backup_payload(get_response: &Value) -> Option<String> {
    let t = get_response.get("streamServiceType")?.as_str()?;
    let s = get_response.get("streamServiceSettings")?;
    Some(json!({ "type": t, "settings": s }).to_string())
}

/// Sauvegarde déchiffrée → (type, réglages) à repasser à `SetStreamServiceSettings`.
pub fn restore_payload(backup: &str) -> Option<(String, Value)> {
    let v: Value = serde_json::from_str(backup).ok()?;
    Some((v.get("type")?.as_str()?.to_string(), v.get("settings")?.clone()))
}

/// La sauvegarde ne doit pas être écrasée par un service posé par LiveSetup lui-même
/// (sinon, un 2e « Appliquer » ferait perdre le service d'origine).
pub fn is_livesetup_service(get_response: &Value) -> bool {
    let s = &get_response["streamServiceSettings"];
    let server = s["server"].as_str().unwrap_or_default();
    server.ends_with("/livesetup") || (s["service"].as_str() == Some(RESTREAM_SERVICE_NAME) && server == RESTREAM_SERVER)
}

/// Résumé affichable (sans clé).
pub fn describe(get_response: &Value) -> String {
    let t = get_response["streamServiceType"].as_str().unwrap_or("?");
    let s = &get_response["streamServiceSettings"];
    match (s["service"].as_str(), s["server"].as_str()) {
        (Some(svc), _) => format!("{svc} ({t})"),
        (None, Some(srv)) => format!("{srv} ({t})"),
        _ => t.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::RelaySettings;

    #[test]
    fn services_and_backup_roundtrip() {
        let (t, s) = relay_service(&Config::default(), Feed::Horizontal, None);
        assert_eq!(t, "rtmp_custom");
        assert_eq!(s["server"], "rtmp://127.0.0.1:1935/livesetup");
        assert_eq!(s["key"], "main");
        let (t, s) = restream_service("re_123");
        assert_eq!((t, s["service"].as_str()), ("rtmp_common", Some("Restream.io")));

        let current = json!({ "streamServiceType": "rtmp_common", "streamServiceSettings": { "service": "Twitch", "server": "auto", "key": "live_x" } });
        assert!(!is_livesetup_service(&current));
        assert_eq!(describe(&current), "Twitch (rtmp_common)");
        let b = backup_payload(&current).unwrap();
        let (rt, rs) = restore_payload(&b).unwrap();
        assert_eq!((rt.as_str(), rs["key"].as_str()), ("rtmp_common", Some("live_x")));

        let ours = json!({ "streamServiceType": "rtmp_custom", "streamServiceSettings": s_relay() });
        assert!(is_livesetup_service(&ours));
        assert!(is_livesetup_service(&json!({ "streamServiceType": "rtmp_common", "streamServiceSettings": restream_service("k").1 })));
    }

    fn s_relay() -> Value {
        let c = Config { relay: RelaySettings { host: crate::target::RelayHost::Vps, vps_url: "rtmp://v:1935".into(), ..Default::default() }, ..Default::default() };
        relay_service(&c, Feed::Horizontal, Some("p")).1
    }
}
