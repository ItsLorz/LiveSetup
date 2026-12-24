//! Streamdeck : logique commune à l'interface (boutons) et au daemon (raccourcis).
//!
//! « Pause » bascule entre la scène Pause du style et la scène d'avant. La scène d'avant est
//! gardée dans `state\pause_return.txt` : un F9 (daemon) puis un clic « Reprendre » (interface)
//! reviennent au bon endroit, même s'il s'agit de deux processus.
//!
//! « Scènes automatiques en pause » (mode manuel) est l'existence du fichier `state\scenes-manuel`.
//! L'interface et le daemon le lisent et l'écrivent tous les deux : il n'y a qu'une vérité, elle
//! survit à un redémarrage, et le daemon la relit avant chaque action.

use crate::hotkeys::Action;
use crate::obsws::{ObsClient, WsError};
use crate::paths::AppPaths;
use crate::preset::SceneSpec;
use std::collections::BTreeMap;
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

/// Rôles d'un style qui conviennent à une action, par préférence. « Scène Jeu » est la scène
/// principale : le jeu, sinon le flux IRL, sinon la discussion.
fn roles(a: Action) -> &'static [&'static str] {
    match a {
        Action::Starting => &["starting"],
        Action::Game => &["game", "irl", "chatting"],
        Action::JustChatting => &["just_chatting"],
        Action::PauseScene => &["brb"],
        Action::Ending => &["ending"],
        Action::Pause | Action::Mute => &[],
    }
}

/// Scène de chaque raccourci pour un style (écrit dans `auto_context.json` à la préparation).
pub fn scene_keys(scenes: &[SceneSpec]) -> BTreeMap<String, String> {
    let find = |a: Action| roles(a).iter().find_map(|r| scenes.iter().find(|s| s.role.as_deref() == Some(*r)));
    Action::ALL.into_iter().filter_map(|a| find(a).map(|s| (a.key().to_string(), s.name.clone()))).collect()
}

/// Scène d'un raccourci dans la collection ouverte : celle du style, sinon une scène au nom évident.
pub fn resolve_scene(a: Action, known: &BTreeMap<String, String>, scenes: &[String]) -> Option<String> {
    let from_style = known.get(a.key()).map(String::as_str);
    if a == Action::PauseScene {
        return resolve_pause(from_style, scenes);
    }
    if let Some(s) = from_style.filter(|n| scenes.iter().any(|s| s == n)) {
        return Some(s.to_string());
    }
    let (exact, start): (&[&str], &[&str]) = match a {
        Action::Starting => (&["starting soon"], &["starting", "démarrage", "le live commence"]),
        Action::Game => (&["jeu", "irl", "discussion", "game"], &["jeu ", "game", "gameplay"]),
        Action::JustChatting => (&["just chatting"], &["just chat", "discussion"]),
        Action::Ending => (&["fin du live"], &["fin ", "ending"]),
        _ => return None,
    };
    let low: Vec<String> = scenes.iter().map(|s| s.to_lowercase()).collect();
    let pos = exact.iter().find_map(|e| low.iter().position(|s| s == e)).or_else(|| start.iter().find_map(|p| low.iter().position(|s| s.starts_with(p))));
    pos.map(|i| scenes[i].clone())
}

/// Passe sur la scène d'un raccourci, avec la transition active d'OBS (celle du look). Renvoie son nom.
///
/// Aller sur la scène Pause mémorise la scène quittée, comme la touche Pause / Reprendre : celle-ci
/// ramène donc toujours au bon endroit.
pub fn go_to(app: &AppPaths, c: &mut ObsClient, a: Action, known: &BTreeMap<String, String>) -> Result<String, WsError> {
    let scenes = c.scene_names()?;
    let Some(target) = resolve_scene(a, known, &scenes) else {
        return Err(WsError::Request { request_type: a.label().into(), code: 0, comment: format!("aucune scène « {} » dans cette collection", a.label()) });
    };
    let current = c.current_program_scene()?;
    if current == target {
        return Ok(target);
    }
    c.set_program_scene(&target)?;
    if a == Action::PauseScene {
        let _ = std::fs::create_dir_all(&app.state_dir);
        let _ = crate::util::write_atomic(&return_file(app), current.as_bytes());
    } else {
        let _ = std::fs::remove_file(return_file(app));
    }
    Ok(target)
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
    fn every_style_gives_a_scene_to_each_key() {
        for p in crate::preset::load_all(None).0 {
            let known = scene_keys(&p.scenes);
            let scenes: Vec<String> = p.scenes.iter().map(|s| s.name.clone()).collect();
            for a in Action::ALL.into_iter().filter(|a| a.is_scene()) {
                let got = resolve_scene(a, &known, &scenes).unwrap_or_else(|| panic!("{} : {a:?}", p.meta.id));
                // Collection préparée par une version plus ancienne : même résultat par le nom.
                assert_eq!(resolve_scene(a, &BTreeMap::new(), &scenes), if got == "Connexion perdue" { None } else { Some(got) }, "{} : {a:?}", p.meta.id);
            }
        }
    }

    #[test]
    fn renamed_or_missing_scenes() {
        let known = BTreeMap::from([("game".to_string(), "Mon jeu".to_string())]);
        assert_eq!(resolve_scene(Action::Game, &known, &s(&["Jeu", "Mon jeu"])).as_deref(), Some("Mon jeu"));
        assert_eq!(resolve_scene(Action::Game, &known, &s(&["Pause", "JEU"])).as_deref(), Some("JEU"), "scène du style supprimée");
        assert_eq!(resolve_scene(Action::Ending, &known, &s(&["Finale", "Fin de soirée"])).as_deref(), Some("Fin de soirée"));
        assert_eq!(resolve_scene(Action::Starting, &known, &s(&["Jeu"])), None);
        assert_eq!(resolve_scene(Action::Mute, &known, &s(&["Jeu"])), None);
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
