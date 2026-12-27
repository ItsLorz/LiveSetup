//! Scènes 9:16 écrites directement dans le canevas d'Aitum Vertical, sans action de l'utilisateur.
//!
//! Format relevé dans des collections enregistrées par OBS 33.0.3 et dans le code source du plugin
//! (Aitum/obs-vertical-canvas 1.6.9) :
//! - `canvases: [{ "info": { "name": "Aitum Vertical", "uuid", "private", "flags" } }]` : au
//!   chargement, le plugin prend le canevas de ce nom, et n'en crée un que s'il n'existe pas ;
//! - une scène du canevas est une source `scene` ordinaire avec `canvas_uuid` ; `settings.order` donne
//!   sa place dans la liste, `settings.canvas_active` la scène affichée à l'ouverture ;
//! - `settings.canvas: [{ width, height, scene }]` sur une scène 16:9 : le plugin affiche cette scène
//!   9:16 dès que la scène 16:9 passe à l'antenne (sa fonction « lier »).
//!
//! La webcam et la capture d'écran sont **la même source** dans les deux canevas : une caméra ne
//! s'ouvre qu'une fois. Les overlays 9:16 ont leur propre page (autre taille), préfixée [`PREFIX`].

use crate::error::Result;
use crate::obs::collection::MAIN_CANVAS_UUID;
use crate::paths::ObsPaths;
use crate::util;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub const CANVAS_NAME: &str = "Aitum Vertical";
/// ACTIVATE | MIX_AUDIO | SCENE_REF, la valeur écrite par OBS pour ce canevas.
const CANVAS_FLAGS: u32 = 14;
pub const PREFIX: &str = crate::dual::DOCK_PREFIX;
/// Fournisseur obs-websocket du plugin.
pub const VENDOR: &str = "aitum-vertical-canvas";
/// Repère posé sur nos scènes (`private_settings`, conservé par OBS) : elles sont refaites à chaque
/// préparation, celles de l'utilisateur ne sont jamais touchées.
const MARK: &str = "livesetup_vertical";

pub fn scene_name(main: &str) -> String {
    format!("{PREFIX}{main}")
}

pub fn is_ours(scene: &Value) -> bool {
    scene["private_settings"][MARK] == true
}

/// UUID du canevas vertical d'une collection.
pub fn canvas_uuid(collection: &Value) -> Option<&str> {
    collection["canvases"].as_array()?.iter().find(|c| c["info"]["name"] == CANVAS_NAME)?["info"]["uuid"].as_str()
}

/// Ajoute à `main` (collection 16:9) les scènes de `vertical` (collection 9:16 construite à part) dans
/// le canevas d'Aitum, et relie chaque scène 16:9 à la sienne. Renvoie le nombre de scènes ajoutées.
pub fn merge(main: &mut Value, vertical: &Value, size: (u32, u32)) -> usize {
    let list = |v: &Value, k: &str| v[k].as_array().cloned().unwrap_or_default();
    let canvas = util::uuid_v4();
    let main_by_name: BTreeMap<String, (String, String)> = list(main, "sources").iter().filter(|s| s["id"] != "scene").filter_map(|s| Some((s["name"].as_str()?.into(), (s["uuid"].as_str()?.into(), s["id"].as_str()?.into())))).collect();

    // uuid de la collection 9:16 → (uuid, nom) dans la collection finale ; absent = élément retiré.
    let mut target: BTreeMap<String, (String, String)> = BTreeMap::new();
    let (mut sources, mut scenes) = (Vec::new(), Vec::new());
    for s in list(vertical, "sources") {
        let (Some(id), Some(name)) = (s["uuid"].as_str(), s["name"].as_str()) else { continue };
        let kind = s["id"].as_str().unwrap_or_default();
        if kind == "scene" {
            scenes.push(s);
            continue;
        }
        // Son : déjà joué par la scène 16:9, mélangé dans les deux diffusions.
        if kind.starts_with("wasapi_") {
            continue;
        }
        let local_page = kind == "browser_source" && s["settings"]["is_local_file"] == true;
        match main_by_name.get(name).filter(|(_, k)| k == kind && !local_page) {
            // Webcam, écran, flux et widget en ligne : une seule source pour les deux formats.
            Some((uuid, _)) => {
                target.insert(id.into(), (uuid.clone(), name.into()));
            }
            None => {
                let mut s = s.clone();
                s["name"] = json!(scene_name(name));
                target.insert(id.into(), (id.into(), scene_name(name)));
                sources.push(s);
            }
        }
    }
    let mut groups = list(vertical, "groups");
    for g in &mut groups {
        let (id, name) = (g["uuid"].as_str().unwrap_or_default().to_string(), scene_name(g["name"].as_str().unwrap_or_default()));
        g["name"] = json!(name);
        g["canvas_uuid"] = json!(canvas);
        target.insert(id.clone(), (id, name));
    }
    let retarget = |scene: &mut Value| {
        let Some(items) = scene["settings"]["items"].as_array_mut() else { return };
        items.retain_mut(|it| match it["source_uuid"].as_str().and_then(|u| target.get(u)) {
            Some((uuid, name)) => {
                it["source_uuid"] = json!(uuid);
                it["name"] = json!(name);
                true
            }
            None => false,
        });
    };
    groups.iter_mut().for_each(retarget);
    let mut names = BTreeSet::new();
    for (i, sc) in scenes.iter_mut().enumerate() {
        let name = sc["name"].as_str().unwrap_or_default().to_string();
        retarget(sc);
        sc["name"] = json!(scene_name(&name));
        sc["canvas_uuid"] = json!(canvas);
        sc["settings"]["order"] = json!(i);
        sc["settings"]["canvas_active"] = json!(i == 0);
        sc["private_settings"] = json!({ MARK: true });
        names.insert(name);
    }
    for sc in main["sources"].as_array_mut().into_iter().flatten().filter(|s| s["id"] == "scene") {
        if let Some(n) = sc["name"].as_str().filter(|n| names.contains(*n)).map(scene_name) {
            sc["settings"]["canvas"] = json!([{ "width": size.0, "height": size.1, "scene": n }]);
        }
    }
    let n = scenes.len();
    sources.extend(scenes);
    for (key, extra) in [("sources", sources), ("groups", groups)] {
        if let Some(a) = main[key].as_array_mut() {
            a.extend(extra);
        }
    }
    main["canvases"] = json!([{ "info": { "name": CANVAS_NAME, "uuid": canvas, "private": false, "flags": CANVAS_FLAGS } }]);
    n
}

/// Collection remplacée : nos nouvelles scènes reprennent l'identifiant du canevas déjà connu d'OBS.
pub fn adopt_canvas(old: &Value, new: &mut Value) {
    let (Some(was), Some(now)) = (canvas_uuid(old).map(str::to_string), canvas_uuid(new).map(str::to_string)) else { return };
    if was == MAIN_CANVAS_UUID {
        return;
    }
    for key in ["sources", "groups"] {
        for s in new[key].as_array_mut().into_iter().flatten() {
            if s["canvas_uuid"] == now.as_str() {
                s["canvas_uuid"] = json!(was);
            }
        }
    }
    for c in new["canvases"].as_array_mut().into_iter().flatten() {
        if c["info"]["uuid"] == now.as_str() {
            c["info"]["uuid"] = json!(was);
        }
    }
}

// ── Sortie TikTok du plugin ─────────────────────────────────────────────────

/// Ce que LiveSetup a dû faire dans la configuration du plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Plugin jamais ouvert : sa configuration est créée, avec une sortie « TikTok » vide.
    Created,
    /// Plugin déjà ouvert mais sans aucune sortie : une sortie « TikTok » vide est ajoutée.
    Added,
    /// Une sortie existe déjà : rien n'est touché.
    Kept,
}

pub fn plugin_config(obs: &ObsPaths) -> PathBuf {
    obs.plugin_config_dir.join("vertical-canvas").join("config.json")
}

/// Structure du fichier, sans ses valeurs : ni adresse ni clé n'est extraite.
#[derive(Deserialize)]
struct Shape {
    #[serde(default)]
    canvas: Vec<ShapeCanvas>,
}
#[derive(Deserialize)]
struct ShapeCanvas {
    #[serde(default)]
    stream_outputs: Vec<serde::de::IgnoredAny>,
    /// Ancien format (une seule sortie) : présent et non vide = une sortie existe.
    #[serde(default)]
    stream_server: String,
    #[serde(default)]
    width: u32,
    #[serde(default)]
    height: u32,
}

/// Taille du canevas réglée dans le plugin (1080×1920 par défaut, comme lui). Autre chose que du 9:16 :
/// taille par défaut, l'utilisateur a fait du canevas un usage à lui.
pub fn canvas_size(path: &Path) -> (u32, u32) {
    let shape = std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Shape>(&b).ok());
    let size = shape.and_then(|s| s.canvas.first().map(|c| (c.width, c.height)));
    size.filter(|(w, h)| *w >= 360 && w * 16 == h * 9).unwrap_or(crate::layout::VERTICAL_CANVAS)
}

/// Le plugin ignore **en silence** une clé envoyée tant qu'il n'a aucune sortie. OBS fermé, on lui en
/// donne une, vide : adresse et clé partent ensuite par obs-websocket, jamais par ce fichier. Dès
/// qu'une sortie existe (donc peut-être une clé), le fichier n'est pas modifié.
///
/// `virtual_cam_warned` : au premier allumage de sa caméra, le plugin ouvre dans OBS un message en anglais
/// (« redémarre OBS pour modifier certains réglages ») et n'allume rien avant la réponse. Marqué comme lu.
pub fn ensure_output(path: &Path, video_kbps: u32) -> Result<Output> {
    let output = json!({ "name": "TikTok", "stream_server": "", "stream_key": "", "enabled": true });
    let fresh = json!({
        "width": 1080, "height": 1920, "backtrack": false, "virtual_camera_mode": 0, "virtual_cam_warned": true,
        "streaming_video_bitrate": video_kbps, "streaming_match_main": false, "stream_outputs": [output]
    });
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            util::write_atomic(path, serde_json::to_string_pretty(&json!({ "canvas": [fresh] }))?.as_bytes())?;
            return Ok(Output::Created);
        }
        Err(e) => return Err(crate::Error::Io { path: path.to_path_buf(), source: e }),
    };
    // Erreur sans détail : celui de serde peut citer une valeur du fichier.
    let unreadable = |_| crate::Error::Other("réglages d'Aitum Vertical illisibles : laissés tels quels".into());
    let shape: Shape = serde_json::from_slice(&raw).map_err(unreadable)?;
    if shape.canvas.first().is_some_and(|c| !c.stream_outputs.is_empty() || !c.stream_server.is_empty()) {
        return Ok(Output::Kept);
    }
    let mut v: Value = serde_json::from_slice(&raw).map_err(unreadable)?;
    match shape.canvas.first() {
        Some(_) => {
            v["canvas"][0]["stream_outputs"] = json!([output]);
            v["canvas"][0]["virtual_cam_warned"] = json!(true);
        }
        None => v["canvas"] = json!([fresh]),
    }
    util::write_atomic(&path.with_extension("json.livesetup-bak"), &raw)?;
    util::write_atomic(path, serde_json::to_string_pretty(&v)?.as_bytes())?;
    Ok(Output::Added)
}

// ── Pilotage par obs-websocket ──────────────────────────────────────────────

/// Requête du plugin. `None` : module absent, requête inconnue ou refusée.
pub fn call(c: &mut crate::obsws::ObsClient, request: &str, data: Value) -> std::result::Result<Option<Value>, crate::obsws::WsError> {
    match c.request("CallVendorRequest", json!({ "vendorName": VENDOR, "requestType": request, "requestData": data })) {
        Ok(v) if v["responseData"]["success"].as_bool() != Some(false) => Ok(Some(v["responseData"].clone())),
        Ok(_) | Err(crate::obsws::WsError::Request { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main_and_vertical() -> (Value, Value) {
        let src = |n: &str, u: &str, k: &str, set: Value| json!({ "name": n, "uuid": u, "id": k, "settings": set, "private_settings": {} });
        let page = json!({ "is_local_file": true });
        let scene = |n: &str, u: &str, items: Value| src(n, u, "scene", json!({ "items": items }));
        let main = json!({
            "sources": [
                src("Webcam", "m-cam", "dshow_input", json!({})), src("Alertes", "m-al", "browser_source", page.clone()),
                src("Chat", "m-chat", "browser_source", json!({ "is_local_file": false, "url": "https://a.b/" })), src("Musique", "m-mus", "wasapi_process_output_capture", json!({})),
                scene("Jeu", "m-jeu", json!([])), scene("Seule", "m-seule", json!([]))
            ], "groups": []
        });
        let vertical = json!({
            "sources": [
                src("Webcam", "v-cam", "dshow_input", json!({})), src("Alertes", "v-al", "browser_source", page.clone()), src("Fond vertical", "v-fond", "browser_source", page),
                src("Chat", "v-chat", "browser_source", json!({ "is_local_file": false, "url": "https://a.b/" })), src("Musique", "v-mus", "wasapi_process_output_capture", json!({})),
                scene("Jeu", "v-jeu", json!([
                    { "name": "Fond vertical", "source_uuid": "v-fond" }, { "name": "Caméra · Jeu", "source_uuid": "v-grp" },
                    { "name": "Alertes", "source_uuid": "v-al" }, { "name": "Chat", "source_uuid": "v-chat" }, { "name": "Musique", "source_uuid": "v-mus" }
                ]))
            ],
            "groups": [src("Caméra · Jeu", "v-grp", "group", json!({ "items": [{ "name": "Webcam", "source_uuid": "v-cam" }] }))]
        });
        (main, vertical)
    }

    #[test]
    fn scenes_land_in_the_canvas_linked_and_without_duplicate_camera() {
        let (mut m, v) = main_and_vertical();
        assert_eq!(merge(&mut m, &v, (1080, 1920)), 1);
        let canvas = canvas_uuid(&m).unwrap().to_string();
        let src = m["sources"].as_array().unwrap();
        let by = |n: &str| src.iter().filter(|s| s["name"] == n).collect::<Vec<_>>();
        assert_eq!((by("Webcam").len(), by("9:16 · Webcam").len()), (1, 0), "une seule caméra ouverte");
        assert_eq!((by("Alertes").len(), by("9:16 · Alertes").len()), (1, 1), "une page d'alertes par format");
        assert!(by("9:16 · Musique").is_empty() && by("9:16 · Chat").is_empty());
        let sc = by("9:16 · Jeu")[0];
        assert!(is_ours(sc) && sc["canvas_uuid"] == canvas.as_str() && sc["settings"]["canvas_active"] == true);
        let items: Vec<(&str, &str)> = sc["settings"]["items"].as_array().unwrap().iter().map(|i| (i["name"].as_str().unwrap(), i["source_uuid"].as_str().unwrap())).collect();
        assert_eq!(items, [("9:16 · Fond vertical", "v-fond"), ("9:16 · Caméra · Jeu", "v-grp"), ("9:16 · Alertes", "v-al"), ("Chat", "m-chat")]);
        let g = &m["groups"][0];
        assert!(g["canvas_uuid"] == canvas.as_str() && g["settings"]["items"][0]["source_uuid"] == "m-cam");
        // Scène 16:9 reliée à la sienne ; une scène sans équivalent reste telle quelle.
        assert_eq!(by("Jeu")[0]["settings"]["canvas"], json!([{ "width": 1080, "height": 1920, "scene": "9:16 · Jeu" }]));
        assert!(by("Seule")[0]["settings"]["canvas"].is_null() && by("Jeu")[0]["canvas_uuid"].is_null());
        // Le canevas déjà connu d'OBS est repris.
        adopt_canvas(&json!({ "canvases": [{ "info": { "name": CANVAS_NAME, "uuid": "98b4" } }] }), &mut m);
        assert_eq!(canvas_uuid(&m), Some("98b4"));
        assert!(!m.to_string().contains(&canvas));
    }

    #[test]
    fn plugin_output_is_added_only_when_there_is_none() {
        let dir = std::env::temp_dir().join(format!("ls-vert-{}", util::short_id()));
        let p = dir.join("vertical-canvas/config.json");
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(ensure_output(&p, 6000).unwrap(), Output::Created);
        assert_eq!((read()["canvas"][0]["stream_outputs"][0]["name"].as_str(), read()["canvas"][0]["streaming_video_bitrate"].as_u64()), (Some("TikTok"), Some(6000)));
        assert_eq!(ensure_output(&p, 6000).unwrap(), Output::Kept);
        // Sortie de l'utilisateur, ancien format compris : fichier identique au bit près.
        for mine in [r#"{"canvas":[{"stream_outputs":[{"stream_key":"factice"}]}]}"#, r#"{"canvas":[{"stream_server":"rtmp://x","stream_key":"factice"}]}"#] {
            std::fs::write(&p, mine).unwrap();
            assert_eq!(ensure_output(&p, 6000).unwrap(), Output::Kept);
            assert_eq!(std::fs::read_to_string(&p).unwrap(), mine);
        }
        // Plugin ouvert une fois, aucune sortie : le reste de ses réglages est gardé.
        std::fs::write(&p, r#"{"canvas":[{"width":720,"grid_mode":true,"stream_outputs":[]}],"autre":1}"#).unwrap();
        assert_eq!(ensure_output(&p, 6000).unwrap(), Output::Added);
        assert!(read()["canvas"][0]["grid_mode"] == true && read()["canvas"][0]["width"] == 720 && read()["autre"] == 1 && read()["canvas"][0]["stream_outputs"][0]["enabled"] == true);
        assert_eq!(read()["canvas"][0]["virtual_cam_warned"], true, "aucun message en anglais à fermer dans OBS");
        assert_eq!(canvas_size(&p), (1080, 1920), "720 sans hauteur : défaut");
        std::fs::write(&p, r#"{"canvas":[{"width":720,"height":1280}]}"#).unwrap();
        assert_eq!(canvas_size(&p), (720, 1280));
        // Fichier illisible : erreur, jamais écrasé.
        std::fs::write(&p, "{").unwrap();
        assert!(ensure_output(&p, 6000).is_err() && std::fs::read(&p).unwrap() == b"{");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
