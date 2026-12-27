//! Couper / rétablir la caméra pendant le live : l'image **et** son cadre, dans toutes les scènes de
//! LiveSetup, en 16:9 comme sur le canevas 9:16 (Aitum Vertical).
//!
//! Chaque élément est masqué dans sa scène (l'œil d'OBS) : l'utilisateur voit ce qui est coupé, et
//! peut le rétablir à la main. Ce que LiveSetup a masqué est noté dans `state\camera-coupee.json` :
//! un élément que l'utilisateur avait déjà masqué lui-même ne réapparaît donc pas. Le fichier est
//! commun à l'interface et au daemon.
//!
//! La coupure est relue dans OBS après coup : LiveSetup n'annonce jamais « caméra coupée » si une
//! scène la montre encore.
//!
//! Requêtes obs-websocket v5 : GetCanvasList (5.7), GetSceneList, GetSceneItemList et
//! SetSceneItemEnabled (avec `canvasUuid`), GetInputList, GetInputSettings.

use crate::obs::vertical;
use crate::obsws::{ObsClient, WsError};
use crate::paths::AppPaths;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// Page du cadre de la webcam, commune à tous les looks.
const FRAME_PAGE: &str = "webcam_frame.html";

#[derive(Debug, Clone, PartialEq)]
struct Item {
    /// `None` : canevas principal.
    canvas: Option<String>,
    scene: String,
    source: String,
    id: i64,
    visible: bool,
    /// L'image elle-même ; sinon, son cadre.
    camera: bool,
}

/// Élément masqué par LiveSetup (scène et source : les numéros d'OBS changent d'une collection à l'autre).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Hidden {
    scene: String,
    source: String,
}

fn memory(app: &AppPaths) -> PathBuf {
    app.state_dir.join("camera-coupee.json")
}

/// Groupe « Caméra · … » : la webcam découpée à la forme du cadre (`obs/collection.rs`).
fn is_group_name(name: &str) -> bool {
    name.strip_prefix(vertical::PREFIX).unwrap_or(name).trim_start().starts_with("Caméra · ")
}

/// La source est-elle la caméra ? Dans le doute, oui : mieux vaut masquer trop qu'une caméra oubliée.
/// Une carte d'acquisition (console) est du même type qu'une webcam : son nom la distingue. Le flux du
/// téléphone est la caméra du style « Live IRL ».
fn is_camera(it: &Value) -> bool {
    let name = it["sourceName"].as_str().unwrap_or_default();
    if is_group_name(name) {
        return true;
    }
    let low = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let named = has(&["webcam", "caméra", "camera"]);
    match it["inputKind"].as_str() {
        Some("dshow_input") => named || !has(&["capture", "acquisition", "console", "switch", "xbox", "playstation", "ps4", "ps5", "elgato", "avermedia"]),
        Some("ffmpeg_source") => named || has(&["flux irl"]),
        _ => false,
    }
}

fn items_of(c: &mut ObsClient, canvas: Option<&str>, scene: &str, frames: &BTreeSet<String>) -> Result<Vec<Item>, WsError> {
    let mut q = json!({ "sceneName": scene });
    if let Some(u) = canvas {
        q["canvasUuid"] = json!(u);
    }
    let v = c.request("GetSceneItemList", q)?;
    let pick = |it: &Value| {
        let source = it["sourceName"].as_str()?.to_string();
        let camera = is_camera(it);
        (camera || frames.contains(&source)).then(|| Item {
            canvas: canvas.map(str::to_string),
            scene: scene.to_string(),
            id: it["sceneItemId"].as_i64().unwrap_or(-1),
            visible: it["sceneItemEnabled"].as_bool().unwrap_or(true),
            source,
            camera,
        })
    };
    Ok(v["sceneItems"].as_array().into_iter().flatten().filter_map(pick).collect())
}

/// Sources Navigateur qui affichent le cadre de la webcam. Seul le nom du fichier est regardé.
fn frames(c: &mut ObsClient) -> Result<BTreeSet<String>, WsError> {
    let v = c.request("GetInputList", json!({ "inputKind": "browser_source" }))?;
    let mut out = BTreeSet::new();
    for n in v["inputs"].as_array().into_iter().flatten().filter_map(|i| i["inputName"].as_str()) {
        let s = c.request("GetInputSettings", json!({ "inputName": n }))?;
        if s["inputSettings"]["local_file"].as_str().is_some_and(|f| f.replace('\\', "/").ends_with(&format!("/{FRAME_PAGE}"))) {
            out.insert(n.to_string());
        }
    }
    Ok(out)
}

/// Canevas 9:16 : `Ok(None)` si cet OBS ne sait pas les lister.
fn vertical_canvas(c: &mut ObsClient) -> Result<Option<Vec<String>>, WsError> {
    match c.request("GetCanvasList", json!({})) {
        Ok(v) => Ok(Some(
            v["canvases"].as_array().into_iter().flatten().filter(|k| k["canvasName"] == vertical::CANVAS_NAME).filter_map(|k| k["canvasUuid"].as_str().map(str::to_string)).collect(),
        )),
        Err(WsError::Request { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Tous les éléments « caméra », scène à l'antenne d'abord, image avant cadre.
fn all_items(c: &mut ObsClient, current: &str, canvases: &[String], frames: &BTreeSet<String>) -> Result<Vec<Item>, WsError> {
    let mut out = Vec::new();
    for s in c.scene_names()? {
        out.extend(items_of(c, None, &s, frames)?);
    }
    for u in canvases {
        let v = c.request("GetSceneList", json!({ "canvasUuid": u }))?;
        // Un groupe peut être listé comme une scène : c'est son élément, dans la vraie scène, qui compte.
        let names: Vec<String> = v["scenes"].as_array().into_iter().flatten().filter_map(|s| s["sceneName"].as_str()).filter(|n| !is_group_name(n)).map(str::to_string).collect();
        for s in names {
            out.extend(items_of(c, Some(u), &s, frames)?);
        }
    }
    let live = [current.to_string(), vertical::scene_name(current)];
    out.sort_by_key(|i| (!live.contains(&i.scene), !i.camera));
    Ok(out)
}

/// La caméra est-elle affichée ? Celle de la scène à l'antenne, sinon de la première scène qui en a
/// une. `None` : aucune caméra dans cette collection.
pub fn visible(c: &mut ObsClient) -> Result<Option<bool>, WsError> {
    let current = c.current_program_scene()?;
    let rest = c.scene_names()?.into_iter().filter(|s| *s != current);
    for s in std::iter::once(current.clone()).chain(rest) {
        let cams: Vec<Item> = items_of(c, None, &s, &BTreeSet::new())?;
        if !cams.is_empty() {
            return Ok(Some(cams.iter().any(|i| i.visible)));
        }
    }
    Ok(None)
}

/// Éléments à réafficher : ceux que LiveSetup a masqués. Sans souvenir utile (coupée à la main dans
/// OBS, collection refaite…), tous.
fn to_restore(items: &[Item], hidden: &[Hidden]) -> Vec<Item> {
    let off: Vec<Item> = items.iter().filter(|i| !i.visible).cloned().collect();
    let ours: Vec<Item> = off.iter().filter(|i| hidden.iter().any(|h| h.scene == i.scene && h.source == i.source)).cloned().collect();
    // La première caméra de la liste est celle de la scène à l'antenne : elle doit revenir.
    match off.iter().find(|i| i.camera) {
        Some(first) if !ours.contains(first) => off,
        _ => ours,
    }
}

fn set(c: &mut ObsClient, items: &[Item], on: bool) -> Result<(), WsError> {
    let mut failed = None;
    for i in items {
        let mut q = json!({ "sceneName": i.scene, "sceneItemId": i.id, "sceneItemEnabled": on });
        if let Some(u) = &i.canvas {
            q["canvasUuid"] = json!(u);
        }
        match c.request("SetSceneItemEnabled", q) {
            Ok(_) => {}
            // Un refus n'arrête pas la suite : on masque tout ce qui peut l'être.
            Err(e @ WsError::Request { .. }) => failed = Some(e),
            Err(e) => return Err(e),
        }
    }
    failed.map_or(Ok(()), Err)
}

fn refuse(comment: String) -> WsError {
    WsError::Request { request_type: "Caméra".into(), code: 0, comment }
}

/// Coupe ou rétablit la caméra et son cadre partout. Renvoie `true` si elle est affichée ensuite.
pub fn toggle(app: &AppPaths, c: &mut ObsClient) -> Result<bool, WsError> {
    let Some(shown) = visible(c)? else { return Err(refuse("aucune caméra dans cette collection".into())) };
    let current = c.current_program_scene()?;
    let canvases = vertical_canvas(c)?;
    let frames = frames(c)?;
    let list = canvases.clone().unwrap_or_default();
    let items = all_items(c, &current, &list, &frames)?;
    if !shown {
        let hidden: Vec<Hidden> = std::fs::read(memory(app)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        set(c, &to_restore(&items, &hidden), true)?;
        let _ = std::fs::remove_file(memory(app));
        return Ok(true);
    }
    let on: Vec<Item> = items.into_iter().filter(|i| i.visible).collect();
    let note: Vec<Hidden> = on.iter().map(|i| Hidden { scene: i.scene.clone(), source: i.source.clone() }).collect();
    let _ = std::fs::create_dir_all(&app.state_dir);
    let _ = crate::util::write_atomic(&memory(app), serde_json::to_string(&note).unwrap_or_default().as_bytes());
    let done = set(c, &on, false);
    if let Some(i) = all_items(c, &current, &list, &frames)?.iter().find(|i| i.camera && i.visible) {
        return Err(refuse(format!("ta caméra est encore visible dans la scène « {} » : masque-la dans OBS (icône œil)", i.scene)));
    }
    done?;
    // OBS trop ancien pour atteindre le 9:16 : le dire plutôt que laisser croire que TikTok est coupé.
    if canvases.is_none() && vertical::call(c, "get_scenes", json!({}))?.is_some_and(|v| v["scenes"].as_array().is_some_and(|a| !a.is_empty())) {
        return Err(refuse("caméra coupée sur Twitch, mais pas sur TikTok : mets OBS à jour".into()));
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(scene: &str, source: &str, camera: bool, visible: bool) -> Item {
        Item { canvas: None, scene: scene.into(), source: source.into(), id: 1, visible, camera }
    }

    #[test]
    fn the_camera_is_recognized_and_a_capture_card_is_not() {
        let it = |name: &str, kind: &str| json!({ "sourceName": name, "inputKind": kind });
        assert!(is_camera(&it("Webcam", "dshow_input")));
        assert!(is_camera(&json!({ "sourceName": "Caméra · Jeu", "isGroup": true })));
        assert!(is_camera(&json!({ "sourceName": vertical::scene_name("Caméra · Jeu") })));
        assert!(is_camera(&it("Logitech C920", "dshow_input")), "webcam renommée ou ajoutée à la main");
        assert!(is_camera(&it("Flux IRL (SRT)", "ffmpeg_source")), "téléphone du style Live IRL");
        assert!(!is_camera(&it("Console", "dshow_input")), "carte d'acquisition");
        assert!(!is_camera(&it("Vidéo d'intro", "ffmpeg_source")));
        assert!(!is_camera(&it("Cadre Webcam", "browser_source")), "le cadre est reconnu par sa page");
        assert!(!is_camera(&it("Capture Écran", "monitor_capture")));
    }

    #[test]
    fn only_what_livesetup_hid_comes_back() {
        let items = [item("Jeu", "Caméra · Jeu", true, false), item("Jeu", "Cadre Webcam", false, false), item("Pause", "Webcam", true, false)];
        let hid = |v: &[(&str, &str)]| v.iter().map(|(s, n)| Hidden { scene: s.to_string(), source: n.to_string() }).collect::<Vec<_>>();
        let back = to_restore(&items, &hid(&[("Jeu", "Caméra · Jeu"), ("Jeu", "Cadre Webcam")]));
        assert_eq!(back, items[..2], "masquée par l'utilisateur dans « Pause » : elle le reste");
        assert_eq!(to_restore(&items, &[]).len(), 3, "coupée à la main : tout revient");
        assert_eq!(to_restore(&items, &hid(&[("Ancienne", "Webcam")])).len(), 3, "souvenir d'une autre collection");
        assert_eq!(to_restore(&items, &hid(&[("Pause", "Webcam")])).len(), 3, "la scène à l'antenne retrouve toujours sa caméra");
    }
}
