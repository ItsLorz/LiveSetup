//! TikTok dans OBS : scènes 9:16 du module vertical, et passerelle vers TikTok LIVE Studio.
//!
//! - Twitch + TikTok : les scènes 9:16 sont déjà dans la collection écrite par LiveSetup
//!   ([`livesetup_core::obs::vertical`]). [`easy_vertical_check`] demande au module s'il les a chargées,
//!   puis affiche celle qui correspond à la scène en cours ;
//! - sans clé TikTok : [`studio_launch`] démarre la caméra virtuelle d'OBS sur l'image 9:16, puis ouvre
//!   TikTok LIVE Studio ([`livesetup_core::tiktok_studio`]). Le compte reste l'affaire de l'utilisateur.

use crate::{blocking, e, R};
use livesetup_core::config::UserConfig;
use livesetup_core::destination::Destination;
use livesetup_core::detect;
use livesetup_core::inject::load_auto_context;
use livesetup_core::obs::vertical;
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::{external, process, tiktok_studio};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

/// Connexion à OBS, réessayée jusqu'à `limit` : juste après son ouverture, il ne répond pas encore.
fn connect(limit: Instant) -> R<ObsClient> {
    let install = detect::obs_install::detect().map(|i| i.install_dir);
    let o = ObsPaths::detect(install.as_deref()).map_err(e)?;
    let w = o.websocket_config().filter(|w| w.enabled).ok_or("OBS n'est pas encore pilotable : ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».")?;
    let pw = if w.auth_required { w.password.as_deref() } else { None };
    loop {
        match ObsClient::connect(w.port, pw, Duration::from_secs(3)) {
            Ok(c) => return Ok(c),
            Err(WsError::Auth) => return Err("OBS a refusé la connexion : ferme-le, puis ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».".into()),
            Err(_) if Instant::now() < limit => std::thread::sleep(Duration::from_millis(1000)),
            Err(_) => return Err("OBS ne répond pas encore : attends qu'il soit complètement ouvert, puis réessaie.".into()),
        }
    }
}

fn lost(err: WsError) -> String {
    format!("OBS ne répond plus ({err}).")
}

/// Noms des scènes connues du module. `None` : module non chargé par OBS.
pub(crate) fn scenes(c: &mut ObsClient) -> Result<Option<Vec<String>>, WsError> {
    Ok(vertical::call(c, "get_scenes", json!({}))?.map(|v| v["scenes"].as_array().into_iter().flatten().filter_map(|s| s["name"].as_str().map(str::to_string)).collect()))
}

/// Scènes préparées par LiveSetup (rôle → nom) dont la version 9:16 manque dans le module. Liste vide
/// (fichier d'une ancienne version) : il en faut au moins une.
pub(crate) fn missing(expected: &BTreeMap<String, String>, loaded: &[String]) -> usize {
    if expected.is_empty() {
        return usize::from(!loaded.iter().any(|l| l.starts_with(vertical::PREFIX)));
    }
    expected.values().filter(|s| !loaded.contains(&vertical::scene_name(s))).count()
}

#[derive(Serialize)]
pub struct VerticalCheck {
    ok: bool,
    scenes: usize,
    message: String,
}

/// Le module vertical a-t-il chargé nos scènes ? Affiche ensuite la bonne, sans attendre un changement.
#[tauri::command]
pub async fn easy_vertical_check() -> R<VerticalCheck> {
    blocking(|| {
        let limit = Instant::now() + Duration::from_secs(20);
        let expected = load_auto_context(&app()?).map_err(e)?.ok_or("Prépare d'abord OBS : « Aide », puis « Préparer mon OBS ».")?.scenes;
        let mut c = connect(limit)?;
        loop {
            // Le module se charge après la collection : on lui laisse le temps.
            let loaded = scenes(&mut c).map_err(lost)?;
            let left = loaded.as_ref().map(|l| missing(&expected, l));
            if let (Some(0), Some(l)) = (left, &loaded) {
                let twin = vertical::scene_name(&c.current_program_scene().map_err(lost)?);
                if l.contains(&twin) {
                    vertical::call(&mut c, "switch_scene", json!({ "scene": twin })).map_err(lost)?;
                }
                let scenes = l.iter().filter(|s| s.starts_with(vertical::PREFIX)).count();
                return Ok(VerticalCheck { ok: true, scenes, message: String::new() });
            }
            if Instant::now() >= limit {
                let message = match left {
                    None => "OBS n'a pas chargé le module vertical : ferme puis rouvre OBS, et vérifie à nouveau.".to_string(),
                    Some(n) => format!("{n} scène(s) verticale(s) manquent dans OBS : ouvre LiveSetup, « Aide », puis « Préparer mon OBS »."),
                };
                return Ok(VerticalCheck { ok: false, scenes: 0, message });
            }
            std::thread::sleep(Duration::from_millis(1000));
        }
    })
    .await
}

// ── Diffusion 9:16 du module ────────────────────────────────────────────────

/// Lance ou arrête la diffusion TikTok du module, puis attend qu'il le confirme : il répond « oui » même
/// quand rien ne part. `Ok(false)` : pas confirmé.
pub(crate) fn stream(run: impl Fn(&str) -> R<Option<Value>>, start: bool) -> R<bool> {
    if run(if start { "start_streaming" } else { "stop_streaming" })?.is_none() {
        return Ok(false);
    }
    for _ in 0..12 {
        std::thread::sleep(Duration::from_millis(500));
        if run("status")?.is_some_and(|v| v["streaming"].as_bool() == Some(start)) {
            return Ok(true);
        }
    }
    Ok(false)
}

// ── TikTok LIVE Studio ──────────────────────────────────────────────────────

/// Caméra virtuelle qui porte l'image 9:16 : celle du module (Twitch + TikTok) ou celle d'OBS (TikTok
/// seul, OBS est déjà en 9:16).
pub(crate) fn camera_on(c: &mut ObsClient, dest: Destination) -> Result<bool, WsError> {
    match dest {
        Destination::Both => Ok(vertical::call(c, "status", json!({}))?.is_some_and(|v| v["virtual_camera"] == true)),
        _ => Ok(c.request("GetVirtualCamStatus", json!({}))?["outputActive"] == true),
    }
}

/// Avant un live, éteint la caméra 9:16. OBS ne relie sa vidéo à l'encodeur du live qu'au démarrage de sa
/// **première** sortie ; cette caméra compte comme une sortie mais ne fait pas la liaison, et condamnerait
/// le live (« encoder has no media set », ✅ reproduit sur OBS 33.0.3 + module 1.6.9). Renvoie `true` s'il
/// faut la rallumer ensuite, sans se presser : ✅ constaté, OBS peut se figer si une caméra virtuelle
/// s'allume dans les 200 ms qui suivent l'arrêt d'une autre.
pub(crate) fn pause_camera(c: &mut ObsClient) -> Result<bool, WsError> {
    if c.is_streaming()? || !camera_on(c, Destination::Both)? {
        return Ok(false);
    }
    vertical::call(c, "stop_virtual_camera", json!({}))?;
    for _ in 0..20 {
        if !camera_on(c, Destination::Both)? {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Ok(true)
}

/// Allume la caméra 9:16 et attend qu'elle le soit : le module répond « oui » même quand il attend une
/// réponse à son message dans OBS (✅ constaté). Une seule demande : chacune rouvrirait ce message.
pub(crate) fn start_vertical_camera(c: &mut ObsClient) -> Result<bool, WsError> {
    if vertical::call(c, "start_virtual_camera", json!({}))?.is_none() {
        return Ok(false);
    }
    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(200));
        if camera_on(c, Destination::Both)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn start_camera(c: &mut ObsClient, dest: Destination) -> R<()> {
    if camera_on(c, dest).map_err(lost)? {
        return Ok(());
    }
    if dest == Destination::Both {
        if c.request("GetVirtualCamStatus", json!({})).map_err(lost)?["outputActive"] == true {
            return Err("La caméra virtuelle d'OBS envoie déjà l'image 16:9 : clique sur « Arrêter la caméra virtuelle » dans OBS, puis réessaie.".into());
        }
        if !start_vertical_camera(c).map_err(lost)? {
            return Err("Regarde dans OBS : si un message en anglais s'affiche, réponds « Oui », puis réessaie ici. Sinon, ferme puis rouvre OBS.".into());
        }
        return Ok(());
    } else {
        match c.request("StartVirtualCam", json!({})) {
            Ok(_) | Err(WsError::Request { .. }) => {} // refus : l'état relu ci-dessous tranche
            Err(err) => return Err(lost(err)),
        }
    }
    for _ in 0..10 {
        if camera_on(c, dest).map_err(lost)? {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("La caméra virtuelle d'OBS n'a pas démarré : ferme les applications qui l'utilisent, puis réessaie.".into())
}

#[derive(Serialize)]
pub struct StudioState {
    installed: bool,
    version: Option<String>,
    running: bool,
    /// Caméra virtuelle d'OBS enregistrée dans Windows.
    camera_installed: bool,
}

#[tauri::command]
pub async fn studio_state() -> R<StudioState> {
    blocking(|| {
        let s = tiktok_studio::detect();
        Ok(StudioState { installed: s.is_some(), version: s.and_then(|s| s.version), running: tiktok_studio::running(), camera_installed: tiktok_studio::virtual_camera_installed() })
    })
    .await
}

/// OBS ouvert sur notre configuration, prêt à répondre.
pub(crate) fn obs_ready(app: &AppPaths) -> R<ObsClient> {
    let ac = load_auto_context(app).map_err(e)?.ok_or("Prépare d'abord OBS : « Aide », puis « Préparer mon OBS ».")?;
    let closed = process::obs_pids().is_empty();
    if closed {
        crate::guide::open_obs(app)?;
    }
    let limit = Instant::now() + Duration::from_secs(if closed { 45 } else { 5 });
    let mut c = connect(limit)?;
    // Pendant son chargement, OBS accepte la connexion mais refuse les requêtes.
    let v = c.request_ready("GetSceneCollectionList", json!({}), Instant::now() + Duration::from_secs(20)).map_err(lost)?;
    if v["currentSceneCollectionName"] != ac.collection.as_str() {
        return Err(format!("OBS affiche une autre collection : choisis « {} » dans son menu « Collection de scènes », puis réessaie.", ac.collection));
    }
    Ok(c)
}

/// Caméra virtuelle d'abord, TikTok LIVE Studio ensuite : il ne propose que les caméras déjà actives.
/// `window` : TikTok bloque encore cette caméra pour le compte, l'image passe par une fenêtre
/// ([`crate::tiktok_image`]).
#[tauri::command]
pub async fn studio_launch(window: bool) -> R<()> {
    blocking(move || {
        let app = app()?;
        let dest = UserConfig::load(&app.config_file()).map_err(e)?.destination();
        let studio = tiktok_studio::detect().ok_or("TikTok LIVE Studio n'est pas installé sur ce PC.")?;
        if !tiktok_studio::virtual_camera_installed() {
            return Err("La caméra virtuelle d'OBS n'est pas installée : réinstalle OBS (obsproject.com) en laissant toutes les cases cochées.".into());
        }
        start_camera(&mut obs_ready(&app)?, dest)?;
        if window {
            crate::tiktok_image::open()?;
        }
        if !tiktok_studio::running() {
            external::open_app(&studio.launcher).map_err(|_| "TikTok LIVE Studio ne s'est pas ouvert : lance-le depuis le menu Démarrer, la caméra est prête.".to_string())?;
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn a_missing_scene_is_counted_by_its_vertical_name() {
        let expected = BTreeMap::from([("game".to_string(), "Jeu".to_string()), ("pause".into(), "Pause".into())]);
        assert_eq!(missing(&expected, &["9:16 · Jeu".into(), "9:16 · Pause".into(), "Ma scène".into()]), 0);
        assert_eq!(missing(&expected, &["Jeu".into(), "9:16 · Pause".into()]), 1);
        assert_eq!((missing(&BTreeMap::new(), &["9:16 · Jeu".into()]), missing(&BTreeMap::new(), &["Jeu".into()])), (0, 1));
    }

    /// Le module répond « oui » même sans diffuser : seul son état compte.
    #[test]
    fn a_vertical_stream_counts_only_once_confirmed() {
        let asked = RefCell::new(vec![]);
        let run = |live: bool| {
            let asked = &asked;
            move |r: &str| {
                asked.borrow_mut().push(r.to_string());
                Ok(Some(json!({ "success": true, "streaming": live })))
            }
        };
        assert_eq!(stream(run(true), true), Ok(true));
        assert_eq!(*asked.borrow(), ["start_streaming", "status"]);
        assert_eq!(stream(run(true), false), Ok(false));
        assert_eq!(stream(|_| Ok(None), true), Ok(false));
    }
}
