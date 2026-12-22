//! Mode Live : logique commune à l'interface (boutons) et au daemon (raccourcis F9 / F10).
//!
//! « Pause » bascule entre la scène Pause du style et la scène d'avant. La scène d'avant est
//! gardée dans `state\pause_return.txt` : un F9 (daemon) puis un clic « Reprendre » (interface)
//! reviennent au bon endroit, même s'il s'agit de deux processus.
//!
//! « Scènes automatiques en pause » (mode manuel) est l'existence du fichier `state\scenes-manuel`.
//! L'interface et le daemon le lisent et l'écrivent tous les deux : il n'y a qu'une vérité, elle
//! survit à un redémarrage, et le daemon la relit avant chaque action.

use crate::obsws::{ObsClient, WsError};
use crate::paths::AppPaths;
use std::path::PathBuf;

fn return_file(app: &AppPaths) -> PathBuf {
    app.state_dir.join("pause_return.txt")
}

fn manual_file(app: &AppPaths) -> PathBuf {
    app.state_dir.join("scenes-manuel")
}

/// Les scènes automatiques sont-elles en pause (mode manuel) ?
pub fn scenes_manual(app: &AppPaths) -> bool {
    manual_file(app).exists()
}

pub fn set_scenes_manual(app: &AppPaths, manual: bool) -> crate::Result<()> {
    let p = manual_file(app);
    if manual {
        return crate::util::write_atomic(&p, b"Scenes automatiques en pause. Supprimer ce fichier les reactive.");
    }
    match std::fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(crate::Error::Io { path: p, source: e }),
        _ => Ok(()),
    }
}

/// Scène Pause : celle du style (auto_context.json), sinon « Pause », sinon la première dont le
/// nom contient « pause ».
pub fn resolve_pause(from_style: Option<&str>, scenes: &[String]) -> Option<String> {
    if let Some(p) = from_style.filter(|p| scenes.iter().any(|s| s == p)) {
        return Some(p.to_string());
    }
    scenes
        .iter()
        .find(|s| s.as_str() == "Pause")
        .or_else(|| scenes.iter().find(|s| s.to_lowercase().contains("pause")))
        .cloned()
}

/// Où aller : (scène cible, scène à mémoriser pour le retour).
pub fn pause_toggle(current: &str, pause: &str, remembered: Option<&str>, scenes: &[String]) -> (String, Option<String>) {
    if current == pause {
        let back = remembered
            .filter(|r| *r != pause && scenes.iter().any(|s| s == r))
            .map(str::to_string)
            .or_else(|| scenes.iter().find(|s| s.as_str() != pause).cloned())
            .unwrap_or_else(|| pause.to_string());
        (back, None)
    } else {
        (pause.to_string(), Some(current.to_string()))
    }
}

/// Applique la bascule Pause dans OBS. Renvoie la scène affichée ensuite.
pub fn toggle_pause(app: &AppPaths, c: &mut ObsClient, from_style: Option<&str>) -> Result<String, WsError> {
    let scenes = c.scene_names()?;
    let Some(pause) = resolve_pause(from_style, &scenes) else {
        return Err(WsError::Request { request_type: "Pause".into(), code: 0, comment: "aucune scène « Pause » dans cette collection".into() });
    };
    let current = c.current_program_scene()?;
    let remembered = std::fs::read_to_string(return_file(app)).ok();
    let (target, keep) = pause_toggle(&current, &pause, remembered.as_deref().map(str::trim), &scenes);
    if target != current {
        c.set_program_scene(&target)?;
    }
    match keep {
        Some(prev) => {
            let _ = std::fs::create_dir_all(&app.state_dir);
            let _ = crate::util::write_atomic(&return_file(app), prev.as_bytes());
        }
        None => {
            let _ = std::fs::remove_file(return_file(app));
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn manual_mode_is_remembered() {
        let dir = std::env::temp_dir().join(format!("ls-manual-{}", crate::util::short_id()));
        let app = AppPaths::at(&dir);
        app.ensure().unwrap();
        assert!(!scenes_manual(&app), "actives par défaut");
        set_scenes_manual(&app, true).unwrap();
        assert!(scenes_manual(&app));
        set_scenes_manual(&app, false).unwrap();
        set_scenes_manual(&app, false).unwrap();
        assert!(!scenes_manual(&app));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pause_scene_is_found() {
        let sc = s(&["Starting Soon", "Jeu", "Pause", "Fin du live"]);
        assert_eq!(resolve_pause(Some("Pause"), &sc).as_deref(), Some("Pause"));
        assert_eq!(resolve_pause(Some("Supprimée"), &sc).as_deref(), Some("Pause"));
        assert_eq!(resolve_pause(None, &s(&["Jeu", "Petite pause"])).as_deref(), Some("Petite pause"));
        assert_eq!(resolve_pause(None, &s(&["Jeu"])), None);
        assert_eq!(resolve_pause(Some("Connexion perdue"), &s(&["IRL", "Connexion perdue"])).as_deref(), Some("Connexion perdue"));
    }

    #[test]
    fn toggle_goes_back_where_you_were() {
        let sc = s(&["Starting Soon", "Jeu", "Discussion", "Pause"]);
        assert_eq!(pause_toggle("Discussion", "Pause", None, &sc), ("Pause".into(), Some("Discussion".into())));
        assert_eq!(pause_toggle("Pause", "Pause", Some("Discussion"), &sc), ("Discussion".into(), None));
        assert_eq!(pause_toggle("Pause", "Pause", Some("Supprimée"), &sc), ("Starting Soon".into(), None), "scène disparue : première de la liste");
        assert_eq!(pause_toggle("Pause", "Pause", None, &s(&["Pause"])), ("Pause".into(), None));
    }
}
