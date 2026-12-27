//! Dual-Preview 16:9 + 9:16 dans OBS.
//!
//! Deux voies, choisies automatiquement :
//! 1. **Dock vertical** (plugin Aitum Vertical détecté, voir [`crate::obs::plugins`]) : une seule
//!    instance d'OBS, deux canevas. « Twitch + TikTok » écrit les scènes 9:16 dans la même collection
//!    que les 16:9, reliées entre elles ([`crate::obs::vertical`]) : rien à placer à la main, et le
//!    panneau « Vertical » n'a même pas besoin d'être affiché.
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
pub fn guide(mode: DualMode, plugin: Option<&PluginInfo>, overlay_dir: &Path, overlays: &[String]) -> String {
    let mut s = String::from("# LiveSetup — Dual-Preview 16:9 + 9:16\n\n");
    let files: String = overlays.iter().map(|n| format!("- `{}`\n", overlay_dir.join(n).display())).collect();
    match mode {
        DualMode::Dock => {
            let name = plugin.map(|p| p.name.as_str()).unwrap_or("dock vertical");
            s += &format!(
                "Plugin détecté : **{name}**. Une seule instance d'OBS affiche les deux formats.\n\n\
                 ## Automatisé par LiveSetup\n\
                 « Twitch + TikTok » (étape 1), puis « Préparer et lancer mon OBS » :\n\n\
                 - une scène **« {DOCK_PREFIX}… »** par scène 16:9 : fond, jeu, caméra découpée, chat, alertes, déjà placés ;\n\
                 - chaque scène 9:16 suit sa scène 16:9 : tu changes l'une, l'autre change aussi ;\n\
                 - ta clé TikTok envoyée au module, et le bouton « Démarrer le live » du Streamdeck lance les deux ;\n\
                 - webcam et capture d'écran partagées : elles ne s'ouvrent qu'une fois.\n\n\
                 Tes propres scènes verticales sont gardées à chaque nouveau lancement. Si le module a déjà une \
                 sortie, LiveSetup ne modifie pas sa configuration (`plugin_config/vertical-canvas/config.json`).\n\n\
                 ## Facultatif : voir le 9:16 dans OBS\n\
                 Menu **Docks** → coche **« Vertical »**, puis glisse le panneau à droite de l'aperçu. \
                 Le live marche aussi sans lui.\n\n\
                 Fichiers des overlays :\n{files}"
            );
        }
        DualMode::MultiInstance => {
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

/// Scène réservoir des versions ≤ 1.5 (overlays 9:16 à ajouter à la main) : retirée à la première
/// préparation qui écrit les vraies scènes 9:16.
pub const DOCK_SCENE: &str = "LiveSetup · Overlays 9:16";
/// Préfixe des scènes et sources 9:16 créées par LiveSetup.
pub const DOCK_PREFIX: &str = "9:16 · ";

/// La configuration préparée pour ce style contient-elle nos scènes 9:16 ?
fn vertical_scenes_ready(obs: &ObsPaths, preset_id: &str) -> bool {
    let file = obs.scenes_dir.join(format!("LiveSetup_{}.json", preset_id.trim_end_matches("-vertical")));
    let v = std::fs::read(file).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    v.is_some_and(|v| v["sources"].as_array().into_iter().flatten().any(crate::obs::vertical::is_ours))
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

pub fn status(app: &AppPaths, obs: &ObsPaths, install_dir: Option<&Path>, preset_id: &str, gpus: &[Gpu], vram: Option<&VramUsage>, vertical_running: bool) -> DualStatus {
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
    let mut automated = vec![it("Synchronisation des overlays 16:9 ↔ 9:16 (bus local + obs-websocket)", true)];
    let manual = match mode {
        DualMode::Dock => {
            let ready = vertical_scenes_ready(obs, preset_id);
            automated.push(it("Scènes 9:16 créées dans le module : fond, jeu, caméra, chat, alertes", ready));
            automated.push(it("Chaque scène 9:16 suit sa scène 16:9", ready));
            if ready { vec![] } else { vec![it("Choisir « Twitch + TikTok » (étape 1), puis « Préparer et lancer mon OBS »", false)] }
        }
        DualMode::MultiInstance => {
            automated.push(it("Overlays 9:16 générés (fichiers locaux)", overlays_ok));
            automated.push(it("Profil + collection 1080×1920 (snapshot avant écriture)", vertical_ready));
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
    fn guide_asks_for_nothing_by_hand_once_the_module_is_there() {
        let g = guide(DualMode::Dock, None, Path::new("C:/o"), &["chat.html".into()]);
        assert!(g.contains("chat.html") && g.contains("Facultatif") && !g.contains("stream_key"));
        let g = guide(DualMode::MultiInstance, None, Path::new("C:/o"), &[]);
        assert!(g.contains("--multi") && g.contains("OBS Vertical"));
    }

    #[test]
    fn vertical_scenes_are_seen_in_the_collection_file() {
        let root = std::env::temp_dir().join(format!("ls-dual-{}", util::short_id()));
        let obs = fake_obs(&root);
        std::fs::create_dir_all(&obs.scenes_dir).unwrap();
        assert!(!vertical_scenes_ready(&obs, "x"));
        let mut v = serde_json::json!({ "sources": [{ "id": "scene", "name": "Jeu", "uuid": "a", "settings": { "items": [] } }], "groups": [] });
        let side = v.clone();
        crate::obs::vertical::merge(&mut v, &side, (1080, 1920));
        std::fs::write(obs.scenes_dir.join("LiveSetup_x.json"), v.to_string()).unwrap();
        assert!(vertical_scenes_ready(&obs, "x") && vertical_scenes_ready(&obs, "x-vertical"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
