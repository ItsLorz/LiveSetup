//! Dual-Preview 16:9 + 9:16 dans OBS.
//!
//! Deux voies, choisies automatiquement :
//! 1. **Dock vertical** (plugin Aitum Vertical détecté, voir [`crate::obs::plugins`]) : une seule
//!    instance d'OBS, deux canevas. Les scènes 9:16 d'Aitum vivent dans un canevas OBS
//!    (`obs_frontend_add_canvas("Aitum Vertical")`, OBS ≥ 31) dont la sérialisation n'est pas
//!    documentée : LiveSetup ne les écrit pas. Il crée en revanche, via obs-websocket
//!    (`CreateScene` / `CreateInput`, requêtes v5 standard), les overlays 9:16 comme sources
//!    réutilisables dans la scène « LiveSetup · Overlays 9:16 » de l'OBS principal : Aitum sait
//!    ajouter une **source existante** à ses scènes (`obs_scene_add`, code source du plugin).
//!    Ni la configuration du plugin (`config.json`, qui contient les clés du 9:16) ni la
//!    disposition des docks (`DockState`, binaire Qt) ne sont touchées.
//! 2. **Multi-instance** (aucun plugin) : une 2e instance « OBS Vertical » lancée avec
//!    `--multi --profile … --collection …` sur un profil / une collection 1080×1920 séparés,
//!    préparés sans fermer l'OBS principal ([`crate::inject::ApplyOptions::companion`]),
//!    avec garde-fou VRAM / NVENC et snapshot avant écriture.
//!
//! Synchronisation des overlays : [`crate::bus`] (les deux instances), obs-websocket (instance
//! principale), même contrat `window.LiveSetupOverlay`.

use crate::detect::gpu::{Gpu, VramUsage};
use crate::ini::IniDoc;
use crate::obs::ids::Vendor;
use crate::obs::plugins::{self, PluginInfo, PluginKind};
use crate::paths::{ActiveSelection, AppPaths, ObsPaths};
use crate::preflight::Report;
use crate::{util, Error, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DualMode {
    Dock,
    MultiInstance,
}

/// Coût estimé d'une 2e instance d'OBS (canevas 1080×1920, sources navigateur, session
/// d'encodage). ESTIMATION à confirmer en test réel (GPU-Z / Gestionnaire des tâches).
pub const VERTICAL_INSTANCE_VRAM_MB: u64 = 700;

/// Ce qui est fait par LiveSetup / ce qui reste à faire à la main : affiché tel quel par l'UI.
#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub label: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DualStatus {
    pub mode: DualMode,
    pub plugin: Option<PluginInfo>,
    /// Profil / collection 9:16 préparés par LiveSetup (nom affiché d'OBS).
    pub vertical_profile: Option<String>,
    pub vertical_ready: bool,
    pub launcher: Option<PathBuf>,
    pub vertical_running: bool,
    pub automated: Vec<Item>,
    pub manual: Vec<Item>,
    pub checks: Report,
}

/// Nom de dossier du profil 9:16 associé à un preset (même règle que l'injection :
/// `layout::adapt` suffixe l'identifiant par `-vertical`).
pub fn vertical_dir_name(preset_id: &str) -> String {
    let id = preset_id.trim_end_matches("-vertical");
    format!("LiveSetup_{id}-vertical")
}

/// Nom affiché du profil 9:16 (lu dans basic.ini, `[General] Name`), s'il a été préparé.
pub fn vertical_profile_name(obs: &ObsPaths, preset_id: &str) -> Option<String> {
    let dir = vertical_dir_name(preset_id);
    obs.list_profiles().into_iter().find(|(d, _)| *d == dir).and_then(|(_, n)| n)
}

/// Garde-fou VRAM / NVENC avant lancement de la 2e instance.
pub fn guard(gpus: &[Gpu], vram: Option<&VramUsage>, report: &mut Report) {
    match vram {
        Some(v) => {
            let free = v.free_mb();
            let msg = format!("VRAM {} : {} Mo libres sur {} Mo (2e instance ≈ {} Mo, estimation)", v.adapter, free, v.budget_mb, VERTICAL_INSTANCE_VRAM_MB);
            if free < VERTICAL_INSTANCE_VRAM_MB + 100 {
                report.fail("dual.vram", msg, Some("Ferme le jeu ou baisse ses textures, ou utilise le dock vertical (une seule instance)."));
            } else if free < VERTICAL_INSTANCE_VRAM_MB * 2 {
                report.warn("dual.vram", msg, Some("Marge faible : surveille les images sautées (rendu) en jeu."));
            } else {
                report.ok("dual.vram", msg);
            }
        }
        None => report.warn("dual.vram", "VRAM libre non mesurable (DXGI 1.4 indisponible)", None),
    }
    if gpus.iter().any(|g| g.vendor == Vendor::Nvidia) {
        // VERIFY : limite de sessions NVENC simultanées des GeForce (relevée par NVIDIA au fil
        // des pilotes) ; 2 instances = 2 sessions (+1 par enregistrement à encodeur séparé).
        report.info("dual.nvenc", "NVENC : 2 sessions d'encodage simultanées (16:9 + 9:16), dans la limite des GeForce récentes");
    } else if gpus.iter().any(|g| matches!(g.vendor, Vendor::Amd | Vendor::Intel)) {
        report.info("dual.encoder", "2e encodage matériel (AMF / QSV) : vérifie la charge GPU en jeu");
    } else {
        report.warn("dual.encoder", "aucun encodeur matériel : la 2e instance encoderait sur le processeur (x264)", Some("Réserve le 9:16 à l'enregistrement, ou utilise un PC équipé NVENC/AMF/QSV."));
    }
}

/// Lanceur « OBS Vertical » : un .cmd qui rappelle LiveSetup en mode sans fenêtre
/// (`LiveSetup.exe --obs-vertical <preset>`), lequel vérifie, lance et surveille la 2e instance.
pub fn launcher_script(livesetup_exe: &Path, preset_id: &str) -> String {
    let exe = livesetup_exe.display().to_string().replace('"', "");
    let id: String = preset_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    format!("@echo off\r\nrem LiveSetup - lanceur OBS Vertical (9:16). Genere automatiquement, sans secret.\r\nstart \"\" \"{exe}\" --obs-vertical {id}\r\n")
}

pub fn launcher_path(app: &AppPaths) -> PathBuf {
    app.data_dir.join("OBS Vertical.cmd")
}

pub fn write_launcher(app: &AppPaths, livesetup_exe: &Path, preset_id: &str) -> Result<PathBuf> {
    let p = launcher_path(app);
    util::write_atomic(&p, launcher_script(livesetup_exe, preset_id).as_bytes())?;
    Ok(p)
}

/// Guide d'ancrage (dock vertical) ou d'utilisation (multi-instance), en Markdown, sans secret.
pub fn guide(mode: DualMode, plugin: Option<&PluginInfo>, overlay_dir: &Path, overlays: &[String], dock: &[DockSource]) -> String {
    let mut s = String::from("# LiveSetup — Dual-Preview 16:9 + 9:16\n\n");
    let files: String = overlays.iter().map(|n| format!("- `{}`\n", overlay_dir.join(n).display())).collect();
    match mode {
        DualMode::Dock => {
            let name = plugin.map(|p| p.name.as_str()).unwrap_or("dock vertical");
            let table: String = dock.iter().map(|d| format!("| {} | {}×{} | {:.0} , {:.0} |\n", d.name, d.width, d.height, d.x, d.y)).collect();
            s += &format!(
                "Plugin détecté : **{name}**. Une seule instance d'OBS affiche les deux canevas.\n\n\
                 ## Automatisé par LiveSetup\n\
                 - Overlays 9:16 générés (fichiers locaux), synchronisés avec le 16:9 (obs-websocket + bus local).\n\
                 - Sources prêtes dans la scène **« {DOCK_SCENE} »** de ton OBS principal (créées via obs-websocket, \
                 sans fermer OBS) : à réutiliser dans le canevas vertical, rien à retaper.\n\
                 - La configuration du plugin (`plugin_config/vertical-canvas/config.json`, qui contient tes clés 9:16) \
                 n'est ni lue, ni copiée, ni modifiée.\n\n\
                 ## À faire une fois dans OBS\n\
                 1. Menu **Docks** → coche **« Vertical »** ; glisse le dock à **droite de l'aperçu** (OBS mémorise la disposition).\n\
                 2. Dans le dock Vertical, crée les scènes 9:16 (mêmes noms que les 16:9 : Starting Soon, Jeu, Just Chatting, Pause, Fin du live).\n\
                 3. Sélectionne la scène dans **Vertical Scènes**, puis dans **Vertical Sources** (pas « Sources ») : \
                 **+ → Navigateur web → « {DOCK_PREFIX}… »** (pas les overlays sans « 9:16 », qui sont au format 16:9), \
                 puis place-les comme ci-dessous (clic droit → Transformer → Modifier la transformation) :\n\n\
                 | Source | Taille | Position (x , y) |\n|---|---|---|\n{table}\n\
                 4. Ajoute ta capture d'écran et ta webcam (sources existantes du 16:9) sous les overlays.\n\
                 5. Option : relie chaque scène 16:9 à sa scène 9:16 (fonction « lier » du dock Vertical) : \
                 l'Auto-Context changera alors les deux canevas ensemble (🔶 à vérifier).\n\
                 6. Clé de stream du 9:16 : **dans le dock Vertical** (icône ⚙), jamais dans LiveSetup.\n\
                 7. Tu peux masquer la scène « {DOCK_SCENE} » : elle sert seulement de réservoir.\n\n\
                 Fichiers des overlays :\n{files}"
            );
        }        DualMode::MultiInstance => {
            s += &format!(
                "Aucun dock vertical détecté : LiveSetup ouvre une **2e instance d'OBS** dédiée au 9:16.\n\n\
                 ## Automatisé par LiveSetup\n\
                 - Profil + collection 1080×1920 séparés, écrits sans fermer ton OBS (snapshot avant écriture).\n\
                 - Lanceur « OBS Vertical » (garde-fou VRAM/NVENC, puis `obs64 --multi --profile … --collection …`).\n\
                 - Après fermeture de l'instance verticale, ta sélection principale (profil / collection) est rétablie si besoin.\n\
                 - Overlays synchronisés avec le 16:9 par le bus local de livesetup-daemon (port 4466).\n\n\
                 ## ⚠ Limite constatée (OBS 33.0.3)\n\
                 Ouverte **en même temps** que l'OBS principal, la 2e instance ne peut pas démarrer son moteur \
                 de sources Navigateur (journal : « CEF failed to initialize ») : les overlays 9:16 y restent noirs. \
                 Le profil, les scènes, la webcam et l'encodage fonctionnent. Pour des overlays 9:16 en direct à côté \
                 du 16:9, installe **Aitum Vertical** : LiveSetup le détecte et passe en mode dock.\n\n\
                 ## Manuel\n\
                 - Place la fenêtre « OBS Vertical » à côté de l'OBS principal (Windows + flèche gauche/droite).\n\
                 - Ferme **OBS Vertical en premier** quand tu as fini.\n\
                 - Clé de stream du 9:16 : saisie dans OBS Vertical, ou cible « 9:16 » du Multistream.\n\n\
                 Overlays 9:16 :\n{files}"
            );
        }
    }
    s
}

/// Dernier journal OBS d'une instance `--multi` : le moteur des sources Navigateur (CEF)
/// a-t-il échoué ? Constaté le 2026-12-21 sur OBS 33.0.3 / obs-browser 2.27.6 :
/// `[obs-browser]: CEF failed to initialize. Exit code: 24` dans la 2e instance (cache CEF
/// `plugin_config/obs-browser` déjà verrouillé par l'OBS principal) ⇒ overlays 9:16 noirs.
/// `None` = aucune instance `--multi` journalisée.
pub fn multi_instance_cef_failed(obs: &ObsPaths) -> Option<bool> {
    let mut logs: Vec<_> = std::fs::read_dir(obs.config_dir.join("logs")).ok()?.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "txt")).collect();
    logs.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    logs.iter().take(10).find_map(|e| {
        let text = String::from_utf8_lossy(&std::fs::read(e.path()).ok()?).into_owned();
        text.contains("--multi flag").then(|| text.contains("CEF failed to initialize"))
    })
}

/// Scène de l'OBS principal qui regroupe les overlays 9:16 (mode dock).
pub const DOCK_SCENE: &str = "LiveSetup · Overlays 9:16";
/// Préfixe des sources créées par LiveSetup pour le dock : seules celles-ci sont mises à jour.
pub const DOCK_PREFIX: &str = "9:16 · ";

/// Overlay 9:16 à publier comme source réutilisable.
#[derive(Debug, Clone, Serialize)]
pub struct DockSource {
    /// Nom OBS (`9:16 · Alertes`).
    pub name: String,
    /// Réglages `browser_source` repris tels quels de la collection 9:16 générée par LiveSetup.
    #[serde(skip)]
    pub settings: serde_json::Value,
    pub width: u64,
    pub height: u64,
    /// Position dans le canevas 1080×1920 (première scène où l'overlay apparaît).
    pub x: f64,
    pub y: f64,
}

/// Lit les sources Navigateur de la collection 9:16 préparée (fichier écrit par LiveSetup).
pub fn dock_sources(obs: &ObsPaths, preset_id: &str) -> Result<Vec<DockSource>> {
    let p = obs.scenes_dir.join(format!("{}.json", vertical_dir_name(preset_id)));
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).map_err(|e| Error::Other(format!("collection 9:16 absente ({}) : prépare d'abord le 9:16 — {e}", p.display())))?)?;
    Ok(dock_sources_from(&v))
}

pub fn dock_sources_from(collection: &serde_json::Value) -> Vec<DockSource> {
    let sources = collection["sources"].as_array().cloned().unwrap_or_default();
    let pos_of = |name: &str| -> (f64, f64) {
        sources.iter().filter(|s| s["id"] == "scene").flat_map(|s| s["settings"]["items"].as_array().cloned().unwrap_or_default()).find(|i| i["name"] == name).map(|i| (i["pos"]["x"].as_f64().unwrap_or(0.0), i["pos"]["y"].as_f64().unwrap_or(0.0))).unwrap_or((0.0, 0.0))
    };
    sources
        .iter()
        .filter(|s| s["id"] == "browser_source" && s["settings"]["is_local_file"] == true)
        .filter_map(|s| {
            let n = s["name"].as_str()?;
            let (x, y) = pos_of(n);
            Some(DockSource { name: format!("{DOCK_PREFIX}{n}"), settings: s["settings"].clone(), width: s["settings"]["width"].as_u64().unwrap_or(0), height: s["settings"]["height"].as_u64().unwrap_or(0), x, y })
        })
        .collect()
}

/// Crée (ou met à jour) les overlays 9:16 dans la scène [`DOCK_SCENE`] de l'OBS principal.
/// Requêtes obs-websocket v5 : GetSceneList, CreateScene, GetInputList, CreateInput,
/// SetSceneItemTransform, SetInputSettings. Seules les sources préfixées [`DOCK_PREFIX`] sont
/// modifiées ; rien n'est supprimé. Retourne (créées, mises à jour).
pub fn publish_dock_sources(c: &mut crate::obsws::ObsClient, items: &[DockSource]) -> Result<(usize, usize)> {
    use serde_json::json;
    let w = |e: crate::obsws::WsError| Error::Other(format!("obs-websocket : {e}"));
    let scenes = c.request("GetSceneList", json!({})).map_err(w)?;
    if !scenes["scenes"].as_array().is_some_and(|a| a.iter().any(|s| s["sceneName"] == DOCK_SCENE)) {
        c.request("CreateScene", json!({ "sceneName": DOCK_SCENE })).map_err(w)?;
    }
    let inputs = c.request("GetInputList", json!({})).map_err(w)?;
    let existing: Vec<String> = inputs["inputs"].as_array().map(|a| a.iter().filter_map(|i| i["inputName"].as_str().map(String::from)).collect()).unwrap_or_default();
    let (mut created, mut updated) = (0, 0);
    for s in items {
        if existing.contains(&s.name) {
            c.request("SetInputSettings", json!({ "inputName": s.name, "inputSettings": s.settings, "overlay": true })).map_err(w)?;
            updated += 1;
        } else {
            let r = c.request("CreateInput", json!({ "sceneName": DOCK_SCENE, "inputName": s.name, "inputKind": "browser_source", "inputSettings": s.settings, "sceneItemEnabled": true })).map_err(w)?;
            if let Some(id) = r["sceneItemId"].as_i64() {
                c.request("SetSceneItemTransform", json!({ "sceneName": DOCK_SCENE, "sceneItemId": id, "sceneItemTransform": { "positionX": s.x, "positionY": s.y } })).map_err(w)?;
            }
            created += 1;
        }
    }
    Ok((created, updated))
}

/// Mémorise la sélection de l'OBS principal avant de lancer l'instance verticale.
pub fn snapshot_selection(obs: &ObsPaths) -> ActiveSelection {
    obs.active_selection()
}

/// Après fermeture de l'instance verticale : si elle a enregistré **sa** sélection comme
/// « dernière utilisée » (VERIFY(OBS) : comportement de `--multi` à la fermeture), rétablit
/// celle de l'OBS principal. Uniquement dans `user.ini` (OBS ≥ 32) et uniquement si aucun OBS
/// ne tourne ; jamais dans global.ini. Les 4 clés `[Basic]` sont les seules lignes modifiées
/// (contrôlé avant écriture) ; une copie `user.ini.livesetup-bak` est gardée.
pub fn restore_selection(obs: &ObsPaths, before: &ActiveSelection, vertical_dir: &str, obs_running: bool) -> Result<bool> {
    let now = obs.active_selection();
    if now.profile_dir.as_deref() != Some(vertical_dir) || before.profile_dir.as_deref() == Some(vertical_dir) {
        return Ok(false);
    }
    if obs_running {
        return Ok(false); // l'OBS encore ouvert réécrira sa propre sélection en fermant
    }
    if now.source_file.as_deref() != Some(obs.user_ini.as_path()) {
        return Err(Error::Other("sélection OBS dans global.ini (OBS < 32) : non modifiée par LiveSetup, rouvre ton profil principal dans OBS".into()));
    }
    write_selection(obs, before)?;
    Ok(true)
}

/// Écrit la sélection (profil, collection) dans `user.ini`, OBS fermé : les 4 clés `[Basic]` sont les
/// seules lignes modifiées (contrôlé avant écriture), une copie `user.ini.livesetup-bak` est gardée.
pub(crate) fn write_selection(obs: &ObsPaths, sel: &ActiveSelection) -> Result<()> {
    let text = std::fs::read_to_string(&obs.user_ini).map_err(|e| Error::Other(format!("user.ini : {e}")))?;
    let mut doc = IniDoc::parse(&text);
    for (k, v) in [("Profile", &sel.profile), ("ProfileDir", &sel.profile_dir), ("SceneCollection", &sel.scene_collection), ("SceneCollectionFile", &sel.scene_collection_file)] {
        if let Some(v) = v {
            doc.set("Basic", k, v);
        }
    }
    let new = doc.to_string();
    // Contrôle : mêmes lignes hors des 4 clés.
    let keep = |s: &str| -> Vec<String> {
        s.lines().map(str::trim_end).filter(|l| !["Profile=", "ProfileDir=", "SceneCollection=", "SceneCollectionFile="].iter().any(|k| l.starts_with(k))).map(String::from).collect()
    };
    if keep(&text) != keep(&new) {
        return Err(Error::Integrity("user.ini : réécriture non conforme, rien n'a été écrit".into()));
    }
    util::write_atomic(&obs.user_ini.with_extension("ini.livesetup-bak"), text.as_bytes())?;
    util::write_atomic(&obs.user_ini, new.as_bytes())
}

/// `dock_published` : la scène [`DOCK_SCENE`] existe dans l'OBS principal (lu par l'appelant
/// via obs-websocket ; `false` si OBS est fermé).
pub fn status(app: &AppPaths, obs: &ObsPaths, install_dir: Option<&Path>, preset_id: &str, gpus: &[Gpu], vram: Option<&VramUsage>, vertical_running: bool) -> DualStatus {
    status_with(app, obs, install_dir, preset_id, gpus, vram, vertical_running, false)
}

#[allow(clippy::too_many_arguments)]
pub fn status_with(app: &AppPaths, obs: &ObsPaths, install_dir: Option<&Path>, preset_id: &str, gpus: &[Gpu], vram: Option<&VramUsage>, vertical_running: bool, dock_published: bool) -> DualStatus {
    let found = plugins::detect(install_dir, Some(obs));
    let plugin = plugins::find(&found, PluginKind::VerticalDock).cloned();
    let mode = if plugin.is_some() { DualMode::Dock } else { DualMode::MultiInstance };
    let vertical_profile = vertical_profile_name(obs, preset_id);
    let vertical_ready = vertical_profile.is_some();
    let launcher = Some(launcher_path(app)).filter(|p| p.exists());
    let overlays_ok = app.overlays_dir().join(format!("{}-vertical", preset_id.trim_end_matches("-vertical"))).is_dir();
    let mut checks = Report::default();
    if mode == DualMode::MultiInstance {
        guard(gpus, vram, &mut checks);
        if install_dir.is_none() {
            checks.fail("dual.obs", "OBS introuvable : impossible de lancer la 2e instance", None);
        }
        let hint = Some("Recommandé : installer le plugin Aitum Vertical (un seul OBS, overlays 9:16 actifs). Sinon, ouvrir OBS Vertical seul (OBS principal fermé).");
        match multi_instance_cef_failed(obs) {
            Some(true) => checks.warn("dual.cef", "Constaté dans le journal d'OBS : les sources Navigateur ne démarrent pas dans la 2e instance (CEF déjà utilisé par l'OBS principal) : overlays 9:16 noirs", hint),
            _ => checks.warn("dual.cef", "OBS 33 : dans une 2e instance ouverte en même temps que l'OBS principal, les sources Navigateur (overlays) restent noires", hint),
        }
    }
    let it = |label: &str, done: bool| Item { label: label.into(), done };
    let mut automated = vec![it("Overlays 9:16 générés (fichiers locaux)", overlays_ok), it("Profil + collection 1080×1920 (snapshot avant écriture)", vertical_ready), it("Synchronisation des overlays 16:9 ↔ 9:16 (bus local + obs-websocket)", true)];
    let manual = match mode {
        DualMode::Dock => {
            automated.push(it("Plugin Aitum Vertical détecté (sa configuration n'est jamais touchée)", true));
            automated.push(it(&format!("Overlays 9:16 publiés dans « {DOCK_SCENE} » (OBS principal)"), dock_published));
            vec![it("Afficher le dock « Vertical » (menu Docks) et l'ancrer à droite de l'aperçu", false), it("Créer les scènes 9:16 dans le dock et y ajouter les sources existantes « 9:16 · … » (positions dans le guide)", false), it("Saisir la clé de stream 9:16 dans le dock Vertical", false)]
        }
        DualMode::MultiInstance => {
            automated.push(it("Lanceur « OBS Vertical » (garde-fou VRAM/NVENC)", launcher.is_some()));
            automated.push(it("Rétablissement de ta sélection principale après fermeture", true));
            automated.push(it("Overlays 9:16 visibles dans la 2e instance (limite d'OBS : voir l'alerte)", false));
            vec![it("Placer la fenêtre OBS Vertical à côté de l'OBS principal", false), it("Saisir la clé de stream 9:16 dans OBS Vertical (ou cible 9:16 du Multistream)", false)]
        }
    };
    DualStatus { mode, plugin, vertical_profile, vertical_ready, launcher, vertical_running, automated, manual, checks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::gpu::Gpu;

    fn fake_obs(root: &Path) -> ObsPaths {
        let cfg = root.join("obs-studio");
        std::fs::create_dir_all(cfg.join("basic/profiles")).unwrap();
        std::fs::create_dir_all(cfg.join("basic/scenes")).unwrap();
        ObsPaths::from_config_dir(cfg, false)
    }

    #[test]
    fn vram_guard_levels() {
        let nv = vec![Gpu { name: "RTX".into(), vendor: Vendor::Nvidia, vendor_id: 0x10DE, dedicated_vram_mb: 8192 }];
        let mut r = Report::default();
        guard(&nv, Some(&VramUsage { adapter: "RTX".into(), budget_mb: 8192, usage_mb: 7700 }), &mut r);
        assert!(!r.passed(), "VRAM saturée → refus");
        let mut r = Report::default();
        guard(&nv, Some(&VramUsage { adapter: "RTX".into(), budget_mb: 8192, usage_mb: 2000 }), &mut r);
        assert!(r.passed());
        let mut r = Report::default();
        guard(&[], None, &mut r);
        assert!(r.checks.iter().any(|c| c.id == "dual.encoder"));
    }

    #[test]
    fn launcher_has_no_secret_and_sanitizes_id() {
        let s = launcher_script(Path::new(r"C:\Apps\LiveSetup.exe"), "fps-competitif & del *");
        assert!(s.contains("--obs-vertical fps-competitifdel"));
        assert!(!s.contains('&'));
    }

    #[test]
    fn restore_selection_only_touches_four_keys_in_user_ini() {
        let root = std::env::temp_dir().join(format!("ls-dual-{}", util::short_id()));
        let obs = fake_obs(&root);
        let original = "[General]\nPre31Migrated=true\n\n[Basic]\nProfile=Main\nProfileDir=Main\nSceneCollection=Main\nSceneCollectionFile=Main\nConfigOnNewProfile=true\n";
        let before = {
            std::fs::write(&obs.user_ini, original).unwrap();
            obs.active_selection()
        };
        // L'instance verticale ferme en dernier et enregistre sa sélection.
        let hijacked = original.replace("Profile=Main\nProfileDir=Main\nSceneCollection=Main\nSceneCollectionFile=Main", "Profile=V\nProfileDir=LiveSetup_x-vertical\nSceneCollection=V\nSceneCollectionFile=LiveSetup_x-vertical");
        std::fs::write(&obs.user_ini, &hijacked).unwrap();
        let global_before = b"[General]\nFirstRun=true\n".to_vec();
        std::fs::write(&obs.global_ini, &global_before).unwrap();

        // OBS encore ouvert : rien.
        assert!(!restore_selection(&obs, &before, "LiveSetup_x-vertical", true).unwrap());
        assert_eq!(std::fs::read_to_string(&obs.user_ini).unwrap(), hijacked);
        // OBS fermé : rétabli, et seules les 4 clés changent.
        assert!(restore_selection(&obs, &before, "LiveSetup_x-vertical", false).unwrap());
        let after = std::fs::read_to_string(&obs.user_ini).unwrap();
        assert!(after.contains("ProfileDir=Main") && after.contains("ConfigOnNewProfile=true") && after.contains("Pre31Migrated=true"));
        assert_eq!(std::fs::read(&obs.global_ini).unwrap(), global_before, "global.ini jamais touché");
        // Déjà rétabli : rien.
        assert!(!restore_selection(&obs, &before, "LiveSetup_x-vertical", false).unwrap());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn guide_lists_manual_steps_and_overlay_paths() {
        let d = DockSource { name: "9:16 · Chat".into(), settings: serde_json::json!({}), width: 670, height: 317, x: 32.0, y: 1469.0 };
        let g = guide(DualMode::Dock, None, Path::new("C:/o"), &["chat.html".into()], &[d]);
        assert!(g.contains("Docks") && g.contains("chat.html") && g.contains("| 9:16 · Chat | 670×317 | 32 , 1469 |") && g.contains("Navigateur web → « 9:16 · …"));
        assert!(!g.contains("stream_key") && g.contains("config.json"));
        let g = guide(DualMode::MultiInstance, None, Path::new("C:/o"), &[], &[]);
        assert!(g.contains("--multi") && g.contains("OBS Vertical"));
    }

    /// Faux OBS (obs-websocket v5, sans auth) : scène réservoir créée une fois, sources créées
    /// puis mises à jour au 2e passage, source de l'utilisateur jamais modifiée.
    #[test]
    fn publish_dock_sources_is_idempotent_against_fake_obs() {
        use serde_json::{json, Value};
        use std::sync::{Arc, Mutex};
        use tungstenite::Message;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let log: Arc<Mutex<Vec<Value>>> = Arc::default();
        let log2 = log.clone();
        let server = std::thread::spawn(move || {
            let (mut scenes, mut inputs) = (vec!["Jeu".to_string()], vec!["Alertes".to_string()]);
            for _ in 0..2 {
                let (stream, _) = listener.accept().unwrap();
                let mut ws = tungstenite::accept_hdr(stream, |_: &tungstenite::handshake::server::Request, mut resp: tungstenite::handshake::server::Response| {
                    resp.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
                    Ok(resp)
                })
                .unwrap();
                ws.send(Message::Text(json!({"op":0,"d":{"obsWebSocketVersion":"5.7.6","rpcVersion":1}}).to_string())).unwrap();
                let _ = ws.read().unwrap();
                ws.send(Message::Text(json!({"op":2,"d":{"negotiatedRpcVersion":1}}).to_string())).unwrap();
                loop {
                    let Ok(msg) = ws.read() else { break };
                    let Ok(txt) = msg.into_text() else { break };
                    let Ok(r) = serde_json::from_str::<Value>(&txt) else { break };
                    let (ty, id, q) = (r["d"]["requestType"].as_str().unwrap().to_string(), r["d"]["requestId"].clone(), r["d"]["requestData"].clone());
                    log2.lock().unwrap().push(json!({ "type": ty, "data": q }));
                    let data = match ty.as_str() {
                        "GetVersion" => json!({"obsVersion":"33.0.3"}),
                        "GetSceneList" => json!({"scenes": scenes.iter().map(|s| json!({"sceneName": s})).collect::<Vec<_>>()}),
                        "CreateScene" => { scenes.push(q["sceneName"].as_str().unwrap().into()); json!({}) }
                        "GetInputList" => json!({"inputs": inputs.iter().map(|s| json!({"inputName": s})).collect::<Vec<_>>()}),
                        "CreateInput" => { inputs.push(q["inputName"].as_str().unwrap().into()); json!({"sceneItemId": inputs.len()}) }
                        _ => json!({}),
                    };
                    ws.send(Message::Text(json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":true,"code":100},"responseData":data}}).to_string())).unwrap();
                }
            }
        });
        let items = vec![
            DockSource { name: "9:16 · Alertes".into(), settings: json!({"local_file":"C:/o/alerts.html"}), width: 950, height: 288, x: 65.0, y: 211.0 },
            DockSource { name: "9:16 · Chat".into(), settings: json!({"local_file":"C:/o/chat.html"}), width: 670, height: 317, x: 32.0, y: 1469.0 },
        ];
        for expected in [(2, 0), (0, 2)] {
            let mut c = crate::obsws::ObsClient::connect(port, None, std::time::Duration::from_secs(2)).unwrap();
            assert_eq!(publish_dock_sources(&mut c, &items).unwrap(), expected);
        }
        server.join().unwrap();
        let log = log.lock().unwrap();
        let count = |ty: &str| log.iter().filter(|e| e["type"] == ty).count();
        assert_eq!(count("CreateScene"), 1, "scène réservoir créée une seule fois");
        assert_eq!(count("CreateInput"), 2);
        assert_eq!(count("SetInputSettings"), 2);
        let ci = log.iter().find(|e| e["type"] == "CreateInput").unwrap();
        assert_eq!((ci["data"]["sceneName"].as_str(), ci["data"]["inputKind"].as_str()), (Some(DOCK_SCENE), Some("browser_source")));
        let tr = log.iter().find(|e| e["type"] == "SetSceneItemTransform").unwrap();
        assert_eq!(tr["data"]["sceneItemTransform"]["positionY"], 211.0);
        assert!(log.iter().all(|e| e["data"]["inputName"] != "Alertes"), "la source « Alertes » de l'utilisateur n'est jamais touchée");
        assert!(log.iter().all(|e| !e["type"].as_str().unwrap().starts_with("Remove")), "rien n'est supprimé");
    }

    #[test]
    fn dock_sources_copy_settings_and_positions_from_vertical_collection() {
        let col = serde_json::json!({ "sources": [
            { "id": "browser_source", "name": "Alertes", "settings": { "is_local_file": true, "local_file": "C:/o/alerts.html", "width": 950, "height": 288, "shutdown": false } },
            { "id": "browser_source", "name": "Web", "settings": { "is_local_file": false, "url": "https://x" } },
            { "id": "dshow_input", "name": "Webcam", "settings": {} },
            { "id": "scene", "name": "Jeu", "settings": { "items": [ { "name": "Webcam", "pos": { "x": 1, "y": 2 } }, { "name": "Alertes", "pos": { "x": 65.0, "y": 211.0 } } ] } }
        ]});
        let v = dock_sources_from(&col);
        assert_eq!(v.len(), 1, "seules les sources Navigateur locales de LiveSetup");
        assert_eq!(v[0].name, "9:16 · Alertes");
        assert_eq!((v[0].width, v[0].height, v[0].x, v[0].y), (950, 288, 65.0, 211.0));
        assert_eq!(v[0].settings["local_file"], "C:/o/alerts.html");
    }
}
