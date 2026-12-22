//! Délai du stream (anti stream-hack) : délai natif d'OBS, section `[Output]` du profil
//! (`DelayEnable`, `DelaySec`, `DelayPreserve`).
//!
//! OBS lit ces réglages **au démarrage du stream** : un changement en plein live ne s'applique qu'au
//! lancement suivant. L'interface doit donc distinguer le délai *réglé* du délai *en vigueur*. OBS ne
//! publie pas le délai en vigueur ; LiveSetup le retient quand il change le réglage pendant un live
//! (`state\stream_delay.json`), et l'oublie dès que ce live est terminé.
//!
//! OBS fermé, le réglage est écrit directement dans le `basic.ini` du profil créé par LiveSetup
//! (jamais dans un profil personnel) : [`write_profile`].
//!
//! Portée : la sortie « Stream » d'OBS. Le canevas vertical d'Aitum a ses propres sorties et son
//! propre réglage de délai, que LiveSetup ne modifie pas.

use crate::ini::IniDoc;
use crate::obsws::{ObsClient, WsError};
use crate::paths::AppPaths;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};

/// Délais proposés (secondes) ; 0 = désactivé.
pub const STEPS: &[u32] = &[0, 5, 15, 30, 45, 60];
pub const MAX_SEC: u32 = 60;

/// Paramètres de profil correspondant à un délai. `DelaySec` garde une valeur valide même désactivé.
pub fn profile_params(sec: u32) -> [(&'static str, String); 3] {
    let sec = sec.min(MAX_SEC);
    [
        ("DelayEnable", (sec > 0).to_string()),
        ("DelaySec", if sec > 0 { sec } else { 20 }.to_string()),
        ("DelayPreserve", "true".to_string()),
    ]
}

/// Délai en vigueur pendant le live en cours, gardé quand le réglage change en direct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pinned {
    /// Délai avec lequel le live en cours a démarré.
    pub active_sec: u32,
    /// Heure (Unix) du premier changement fait pendant ce live.
    pub changed_at: u64,
}

fn file(app: &AppPaths) -> PathBuf {
    app.state_dir.join("stream_delay.json")
}

pub fn load(app: &AppPaths) -> Option<Pinned> {
    serde_json::from_slice(&std::fs::read(file(app)).ok()?).ok()
}

pub fn store(app: &AppPaths, p: Option<Pinned>) {
    match p {
        Some(p) => {
            let _ = std::fs::create_dir_all(&app.state_dir);
            let _ = crate::util::write_atomic(&file(app), &serde_json::to_vec(&p).unwrap_or_default());
        }
        None => {
            let _ = std::fs::remove_file(file(app));
        }
    }
}

/// Le souvenir vaut-il encore ? Oui tant que le live qui tournait lors du changement continue.
/// La durée publiée par OBS peut ignorer le délai lui-même : marge de `MAX_SEC` + 10 s. Dans le
/// doute on garde le souvenir (« pas encore appliqué ») plutôt que d'annoncer un délai absent.
pub fn still_valid(p: Pinned, streaming: bool, duration_ms: u64, now: u64) -> bool {
    let started = now.saturating_sub(duration_ms / 1000);
    streaming && started < p.changed_at + MAX_SEC as u64 + 10
}

/// Délai en vigueur : (secondes, réglage différent en attente du prochain lancement).
pub fn active(configured: u32, pinned: Option<Pinned>, streaming: bool) -> (u32, bool) {
    match pinned {
        _ if !streaming => (0, false),
        Some(p) => (p.active_sec, p.active_sec != configured),
        None => (configured, false),
    }
}

/// Souvenir à garder après un changement de réglage pendant un live : le premier l'emporte.
pub fn pin(previous: Option<Pinned>, configured_before: u32, now: u64) -> Pinned {
    previous.unwrap_or(Pinned { active_sec: configured_before, changed_at: now })
}

/// Délai réglé dans un `basic.ini` (`None` : fichier illisible).
pub fn read_profile(basic_ini: &Path) -> Option<u32> {
    let doc = IniDoc::parse(&crate::util::read_text_lossy(basic_ini).ok()?);
    if !matches!(doc.get("Output", "DelayEnable").as_deref(), Some("true" | "1")) {
        return Some(0);
    }
    Some(doc.get("Output", "DelaySec").and_then(|v| v.parse().ok()).unwrap_or(0))
}

/// Écrit le délai dans un `basic.ini`, **OBS fermé** (il réécrit ce fichier en se fermant). Seules les
/// trois clés du délai changent, en une écriture atomique.
pub fn write_profile(basic_ini: &Path, sec: u32) -> crate::Result<()> {
    use crate::error::IoCtx;
    let mut doc = IniDoc::parse(&crate::util::read_text_lossy(basic_ini).ctx(basic_ini)?);
    for (k, v) in profile_params(sec) {
        doc.set("Output", k, &v);
    }
    crate::util::write_atomic(basic_ini, doc.to_string().as_bytes())
}

/// Lit le délai réglé dans le profil OBS actif (`GetProfileParameter`, obs-websocket v5).
pub fn read(c: &mut ObsClient) -> Result<u32, WsError> {
    let mut get = |name: &str| -> Result<String, WsError> {
        let v = c.request("GetProfileParameter", json!({ "parameterCategory": "Output", "parameterName": name }))?;
        // Valeur absente du profil : OBS renvoie `null` et donne sa valeur par défaut à part.
        let val = if v["parameterValue"].is_null() { &v["defaultParameterValue"] } else { &v["parameterValue"] };
        Ok(val.as_str().unwrap_or_default().to_string())
    };
    if !matches!(get("DelayEnable")?.as_str(), "true" | "1") {
        return Ok(0);
    }
    Ok(get("DelaySec")?.parse().unwrap_or(0))
}

/// Écrit le délai dans le profil OBS actif (`SetProfileParameter`), puis le relit : renvoie la
/// valeur réellement enregistrée par OBS.
pub fn write(c: &mut ObsClient, sec: u32) -> Result<u32, WsError> {
    for (name, value) in profile_params(sec) {
        c.request("SetProfileParameter", json!({ "parameterCategory": "Output", "parameterName": name, "parameterValue": value }))?;
    }
    read(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_obs_profile_keeps_every_other_setting() {
        let p = std::env::temp_dir().join(format!("ls-delay-{}.ini", crate::util::short_id()));
        std::fs::write(&p, "[General]\r\nName=LiveSetup\r\n\r\n[Output]\r\nMode=Advanced\r\nDelayEnable=false\r\n\r\n[Video]\r\nBaseCX=1920\r\n").unwrap();
        assert_eq!(read_profile(&p), Some(0));
        write_profile(&p, 30).unwrap();
        assert_eq!(read_profile(&p), Some(30));
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(t.contains("[General]\r\nName=LiveSetup\r\n") && t.contains("Mode=Advanced\r\nDelayEnable=true\r\n") && t.contains("[Video]\r\nBaseCX=1920\r\n"));
        write_profile(&p, 0).unwrap();
        assert_eq!(read_profile(&p), Some(0));
        std::fs::remove_file(&p).unwrap();
        assert!(read_profile(&p).is_none() && write_profile(&p, 5).is_err(), "jamais de profil créé");
    }

    #[test]
    fn active_delay_is_never_claimed_before_restart() {
        // Live lancé sans délai, réglage passé à 15 s puis 30 s en direct : 0 s en vigueur.
        let p = pin(None, 0, 1_000);
        let p = pin(Some(p), 15, 1_050);
        assert_eq!(p, Pinned { active_sec: 0, changed_at: 1_000 });
        assert_eq!(active(30, Some(p), true), (0, true));
        // Retour au réglage d'origine : plus rien en attente.
        assert_eq!(active(0, Some(p), true), (0, false));
        // Live lancé avec 15 s, inchangé.
        assert_eq!(active(15, None, true), (15, false));
        // Hors live : rien n'est en vigueur, le réglage servira au prochain lancement.
        assert_eq!(active(15, None, false), (0, false));
    }

    #[test]
    fn memory_ends_with_the_stream_it_describes() {
        let p = Pinned { active_sec: 0, changed_at: 1_000 };
        assert!(still_valid(p, true, 600_000, 1_100), "live commencé avant le changement");
        assert!(!still_valid(p, false, 0, 1_100), "live arrêté");
        assert!(!still_valid(p, true, 60_000, 1_300), "nouveau live lancé bien après");
        assert!(still_valid(p, true, 5_000, 1_040), "doute : on ne prétend pas que c'est appliqué");
    }

    #[test]
    fn params_match_the_profile_keys() {
        assert_eq!(profile_params(0)[0].1, "false");
        assert_eq!(profile_params(45), [("DelayEnable", "true".into()), ("DelaySec", "45".into()), ("DelayPreserve", "true".into())]);
        assert_eq!(profile_params(600)[1].1, "60", "borné");
        assert!(STEPS.iter().all(|s| *s <= MAX_SEC));
    }
}
