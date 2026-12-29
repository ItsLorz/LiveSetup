//! LiveSetup — application (Tauri v2 / WebView2).
//!
//! Toute la logique vit dans `livesetup-core` ; ce fichier n'expose que des commandes fines au
//! JavaScript (aucun accès disque/shell générique côté web) et :
//! - le protocole `overlay://` (servi en `http://overlay.localhost/<thème>/<fichier>`) : aperçu
//!   **réel** des overlays — mêmes fichiers que ceux écrits pour OBS, JS compris — rendus à la
//!   volée avec la marque en cours d'édition ;
//! - l'événement `inject-progress` (étapes réelles de l'injection, pour la barre de progression).
//!
//! L'UI ne reste pas résidente : le daemon (`livesetup-daemon.exe`) assure l'Auto-Context.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod easy;
mod extras;
mod golive;
mod guide;
mod live;
mod multistream;
mod space;
mod tiktok;
mod tiktok_image;
mod tips;
mod twitch;
mod update;

use livesetup_core::backup::{self, Manifest, SnapshotStore};
use livesetup_core::config::UserConfig;
use livesetup_core::detect::{self, Detection};
use livesetup_core::inject::{self, ApplyOptions, ApplyReport, ObsGuard, Plan, PlanInput, Step};
use livesetup_core::layout::Format;
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::overlay::{self, Branding, ThemeInfo};
use livesetup_core::paths::{self, AppPaths, ObsPaths};
use livesetup_core::preset::{self, Preset, PresetSummary};
use livesetup_core::{autostart, external, process, secrets, transition};
use serde::Serialize;
use serde_json::json;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::http::{Response, StatusCode};
use tauri::{Emitter, Manager};

pub(crate) type R<T> = Result<T, String>;

pub(crate) fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

/// Exécute du code bloquant (détection, disque, websocket) hors du fil de l'UI.
pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(e)?
}

fn presets_dirs(app: &AppPaths) -> Option<PathBuf> {
    // Presets perso : %APPDATA%\LiveSetup\presets (ou LIVESETUP_ASSETS\presets en développement).
    paths::assets_dir().map(|a| a.join("presets")).or_else(|| Some(app.data_dir.join("presets")).filter(|p| p.is_dir()))
}

pub(crate) fn find_preset(app: &AppPaths, id: &str) -> R<Preset> {
    preset::find(id, presets_dirs(app).as_deref()).map_err(e)
}

pub(crate) fn obs_paths(det: &Detection) -> R<ObsPaths> {
    match &det.obs_paths {
        Some(p) => Ok(p.clone()),
        None => ObsPaths::detect(det.obs.as_ref().map(|o| o.install_dir.as_path())).map_err(e),
    }
}

fn daemon_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| p.with_file_name(process::DAEMON_EXE))
}

// ── Informations / détection ──────────────────────────────────────────────

#[derive(Serialize)]
struct AppInfo {
    version: &'static str,
    author: &'static str,
    overlays_dir: PathBuf,
    daemon_available: bool,
    /// Panneau à ouvrir au démarrage (`LiveSetup.exe --open multistream`, menu du daemon).
    open: Option<String>,
    /// Réparation faite (ou à finir) au démarrage, à dire à l'utilisateur.
    notice: Option<&'static str>,
}

static NOTICE: OnceLock<&'static str> = OnceLock::new();

/// Avant l'ouverture de la fenêtre : termine une restauration interrompue (coupure de courant…) et
/// répare les fichiers de réglages abîmés. Aucun échec ici n'empêche l'application de s'ouvrir.
fn repair_at_startup() {
    let Ok(app) = AppPaths::detect() else { return };
    let _ = app.ensure();
    let store = SnapshotStore::new(&app);
    let was_pending = store.pending();
    let _ = store.recover_at_startup(&|| ObsGuard::System.check());
    let cfg = matches!(UserConfig::load_or_repair(&app.config_file()), Ok((_, Some(_))));
    let ms = matches!(livesetup_multistream::target::Config::load_or_repair(&app), Ok((_, Some(_))));
    let text = if store.pending() {
        "Une remise en état d'OBS a été interrompue : ferme OBS, puis rouvre LiveSetup pour la terminer."
    } else if was_pending {
        "Une remise en état d'OBS avait été interrompue : LiveSetup vient de la terminer."
    } else if cfg || ms {
        "Tes réglages LiveSetup étaient abîmés : ils ont été réparés. Vérifie-les avant de lancer OBS."
    } else {
        return;
    };
    let _ = NOTICE.set(text);
}

#[tauri::command]
fn app_info() -> R<AppInfo> {
    let app = AppPaths::detect().map_err(e)?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        author: "Lorzkr",
        overlays_dir: app.overlays_dir(),
        daemon_available: daemon_exe().map(|p| p.exists()).unwrap_or(false),
        open: std::env::args().skip_while(|a| a != "--open").nth(1).filter(|p| p == "multistream" || p == "live"),
        notice: NOTICE.get().copied(),
    })
}

#[tauri::command]
async fn detect_all() -> R<Detection> {
    blocking(|| Ok(easy::fresh_detection())).await
}

#[derive(Serialize)]
struct Status {
    obs_installed: bool,
    obs_version: Option<String>,
    obs_running: bool,
    active_profile: Option<String>,
    active_collection: Option<String>,
    websocket_enabled: bool,
    daemon_running: bool,
    /// Scènes automatiques en pause (mode manuel), même si le programme de fond tourne.
    scenes_manual: bool,
    autostart: bool,
    /// Dernière configuration injectée (lue dans auto_context.json).
    installed_preset: Option<String>,
    installed_profile: Option<String>,
    /// LiveSetup mis à jour depuis : le chat et les alertes d'OBS sont encore ceux d'avant.
    overlays_outdated: bool,
}

#[tauri::command]
async fn status() -> R<Status> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let install = detect::obs_install::detect();
        let obs = ObsPaths::detect(install.as_ref().map(|o| o.install_dir.as_path())).ok();
        let sel = obs.as_ref().map(|o| o.active_selection()).unwrap_or_default();
        let ac = inject::load_auto_context(&app).ok().flatten();
        Ok(Status {
            obs_installed: install.is_some(),
            obs_version: install.as_ref().and_then(|o| o.version.clone()),
            obs_running: !process::obs_pids().is_empty(),
            active_profile: sel.profile,
            active_collection: sel.scene_collection,
            websocket_enabled: obs.as_ref().and_then(|o| o.websocket_config()).map(|w| w.enabled).unwrap_or(false),
            daemon_running: !process::daemon_pids().is_empty(),
            scenes_manual: livesetup_core::live::scenes_manual(&app),
            autostart: daemon_exe().map(|p| autostart::is_enabled_for(&p)).unwrap_or(false),
            overlays_outdated: ac.as_ref().is_some_and(|a| overlay::scripts_outdated(&app.overlays_dir().join(&a.preset_id))),
            installed_preset: ac.as_ref().map(|a| a.preset_id.clone()),
            installed_profile: ac.map(|a| a.profile),
        })
    })
    .await
}

#[tauri::command]
async fn list_presets() -> R<Vec<PresetSummary>> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let (all, _errors) = preset::load_all(presets_dirs(&app).as_deref());
        Ok(all.iter().map(Preset::summary).collect())
    })
    .await
}

#[tauri::command]
fn list_themes() -> Vec<ThemeInfo> {
    overlay::THEMES.to_vec()
}

#[tauri::command]
async fn get_config() -> R<UserConfig> {
    blocking(|| Ok(UserConfig::load_or_repair(&AppPaths::detect().map_err(e)?.config_file()).map_err(e)?.0)).await
}

#[tauri::command]
async fn save_config(cfg: UserConfig) -> R<()> {
    blocking(move || {
        let errs = cfg.branding.validate();
        if !errs.is_empty() {
            return Err(errs.join(" ; "));
        }
        let app = AppPaths::detect().map_err(e)?;
        app.ensure().map_err(e)?;
        cfg.save(&app.config_file()).map_err(e)
    })
    .await
}

// ── Plan / injection / vérification ───────────────────────────────────────

#[derive(Serialize)]
struct PlanView {
    #[serde(flatten)]
    plan: Plan,
    /// Pré-vol traduit pour le parcours débutant (phrase courte + action, détail technique à part).
    humans: Vec<livesetup_core::destination::Human>,
}

/// Dry-run : plan complet + rapport de pré-vol. N'écrit rien.
#[tauri::command]
async fn plan(preset_id: String) -> R<PlanView> {
    blocking(move || {
        let det = detect::run();
        let (obs, app) = (obs_paths(&det)?, AppPaths::detect().map_err(e)?);
        let p = find_preset(&app, &preset_id)?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        let a = paths::assets_dir();
        let plan = inject::build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: a.as_deref() }).map_err(e)?;
        let humans = plan.preflight.checks.iter().map(livesetup_core::destination::humanize).collect();
        Ok(PlanView { plan, humans })
    })
    .await
}

#[tauri::command]
async fn inject_preset(app_handle: tauri::AppHandle, preset_id: String, close_obs: bool, auto_context: bool) -> R<ApplyReport> {
    blocking(move || {
        let det = detect::run();
        let (obs, app) = (obs_paths(&det)?, AppPaths::detect().map_err(e)?);
        let p = find_preset(&app, &preset_id)?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        let a = paths::assets_dir();
        let plan = inject::build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: a.as_deref() })
            .map_err(e)?;
        let opts = ApplyOptions {
            close_obs,
            close_timeout: Duration::from_secs(25),
            relaunch: true,
            guard: ObsGuard::System,
            enable_websocket: auto_context,
            ..Default::default()
        };
        // Le daemon relit auto_context.json au démarrage : on le relance après l'écriture.
        let daemon_was_running = !process::daemon_pids().is_empty();
        let progress = |s: Step| {
            let _ = app_handle.emit("inject-progress", s);
        };
        let report = inject::apply_with_progress(&plan, &obs, &app, det.obs.as_ref().map(|o| o.install_dir.as_path()), &opts, &progress)
            .map_err(e)?;
        easy::remember_launch(&app, &report.snapshot_id);
        if auto_context || daemon_was_running {
            process::stop_daemon();
            if let Some(exe) = daemon_exe().filter(|p| p.exists()) {
                std::thread::sleep(Duration::from_millis(300));
                let _ = process::spawn_detached(&exe);
            }
        }
        Ok(report)
    })
    .await
}

#[derive(Serialize, Default)]
struct Verify {
    connected: bool,
    profile: Option<String>,
    collection: Option<String>,
    scenes: Vec<String>,
    /// LiveSetup a dû corriger la sélection via obs-websocket.
    fixed: bool,
    ok: bool,
    message: String,
}

/// Après relance : se connecte à obs-websocket et vérifie qu'OBS a bien chargé le profil et la
/// collection injectés — les sélectionne sinon. Attend jusqu'à `timeout_s` le démarrage d'OBS.
#[tauri::command]
async fn verify_obs(profile: String, collection: String, timeout_s: u64) -> R<Verify> {
    blocking(move || {
        let install = detect::obs_install::detect();
        let obs = ObsPaths::detect(install.as_ref().map(|o| o.install_dir.as_path())).map_err(e)?;
        let Some(ws) = obs.websocket_config().filter(|w| w.enabled) else {
            return Ok(Verify { message: "Le pilotage d'OBS est désactivé : LiveSetup ne peut pas vérifier tout seul.".into(), ..Default::default() });
        };
        let deadline = Instant::now() + Duration::from_secs(timeout_s.clamp(5, 120));
        // Connexion acceptée puis coupée, OBS encore en chargement : on recommence jusqu'au délai.
        let attempt = || -> Result<Verify, WsError> {
            let mut c = ObsClient::connect(ws.port, ws.password.as_deref(), Duration::from_secs(4))?;
            let (p, p_fixed) = c.select_profile(&profile, deadline)?;
            let (col, c_fixed) = c.select_collection(&collection, deadline)?;
            let list = c.request_ready("GetSceneList", json!({}), deadline)?;
            let mut scenes: Vec<String> = list["scenes"].as_array().into_iter().flatten().filter_map(|s| s["sceneName"].as_str().map(str::to_string)).collect();
            scenes.reverse(); // OBS renvoie la liste du bas vers le haut
            let ok = p == profile && col == collection;
            let message = if ok {
                format!("OBS a chargé « {collection} » ({} scènes).", scenes.len())
            } else if col != collection {
                format!("OBS affiche « {col} » : choisis « {collection} » dans son menu « Collection de scènes ».")
            } else {
                format!("OBS utilise le profil « {p} » : choisis « {profile} » dans son menu « Profil ».")
            };
            Ok(Verify { connected: true, profile: Some(p), collection: Some(col), scenes, fixed: p_fixed || c_fixed, ok, message })
        };
        loop {
            match attempt() {
                Ok(v) => return Ok(v),
                Err(WsError::Auth) => {
                    return Ok(Verify { message: "OBS a refusé la connexion de LiveSetup : ferme OBS, puis ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».".into(), ..Default::default() })
                }
                Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(1500)),
                Err(_) => {
                    return Ok(Verify { message: "OBS ne répond pas encore. S'il affiche une fenêtre (mise à jour, mode sans échec), ferme-la, puis réessaie.".into(), ..Default::default() })
                }
            }
        }
    })
    .await
}

/// Appelle le contrat des overlays dans OBS (alerte de test, compte à rebours) : bus local du
/// daemon (toutes les instances, dont « OBS Vertical ») + obs-websocket, même id d'appel.
/// Méthodes limitées à [`livesetup_core::obsws::OVERLAY_METHODS`].
#[tauri::command]
async fn obs_overlay(method: String, args: serde_json::Value) -> R<()> {
    blocking(move || {
        let app = AppPaths::detect().map_err(e)?;
        let install = detect::obs_install::detect();
        let obs = ObsPaths::detect(install.as_ref().map(|o| o.install_dir.as_path())).map_err(e)?;
        let mut client = obs.websocket_config().filter(|w| w.enabled).and_then(|ws| ObsClient::connect(ws.port, ws.password.as_deref(), Duration::from_secs(2)).ok());
        livesetup_core::bus::dispatch(&app, client.as_mut(), &method, args)
            .map(|_| ())
            .map_err(|_| "OBS n'a pas reçu l'alerte : ouvre OBS sur la configuration LiveSetup, puis réessaie.".to_string())
    })
    .await
}

// ── Historique ────────────────────────────────────────────────────────────

#[tauri::command]
async fn list_snapshots() -> R<Vec<Manifest>> {
    blocking(|| Ok(SnapshotStore::new(&AppPaths::detect().map_err(e)?).list())).await
}

/// Restaure un snapshot. `close_obs` : ferme OBS d'abord, jamais pendant un live ou un
/// enregistrement. En cas d'échec sans rien d'inachevé, OBS est rouvert comme il était.
pub(crate) fn restore_snapshot(app: &AppPaths, id: &str, close_obs: bool) -> R<String> {
    let install = detect::obs_install::detect().map(|i| i.install_dir);
    let obs = ObsPaths::detect(install.as_deref()).map_err(e)?;
    let mut closed = false;
    if close_obs && !process::obs_pids().is_empty() {
        if !process::close_obs(&obs, Duration::from_secs(25)).map_err(e)? {
            return Err("OBS ne s'est pas fermé : restauration annulée, rien n'a été modifié".into());
        }
        closed = true;
    }
    let store = SnapshotStore::new(app).with_targets(backup::obs_targets(&obs, app));
    store.restore(id, &|| ObsGuard::System.check()).map_err(|err| {
        let reopened = closed && !store.pending() && process::obs_pids().is_empty() && install.as_deref().is_some_and(|d| process::reopen_obs(d).is_ok());
        if reopened { format!("{err}. OBS a été rouvert.") } else { e(err) }
    })
}

#[tauri::command]
async fn rollback(id: String, close_obs: bool) -> R<String> {
    blocking(move || restore_snapshot(&AppPaths::detect().map_err(e)?, &id, close_obs)).await
}

// ── Auto-Context (daemon) ─────────────────────────────────────────────────

#[tauri::command]
async fn daemon(action: String) -> R<bool> {
    blocking(move || {
        let exe = daemon_exe().filter(|p| p.exists()).ok_or("livesetup-daemon.exe introuvable à côté de LiveSetup.exe")?;
        match action.as_str() {
            "start" => {
                if process::daemon_pids().is_empty() {
                    process::spawn_detached(&exe).map_err(e)?;
                }
            }
            "stop" => {
                process::stop_daemon();
            }
            _ => return Err(format!("action inconnue : {action}")),
        }
        std::thread::sleep(Duration::from_millis(400));
        Ok(!process::daemon_pids().is_empty())
    })
    .await
}

/// Active ou met en pause les scènes automatiques, sans arrêter le programme de fond (raccourcis,
/// santé du live et overlays continuent). Activer le démarre s'il est arrêté.
#[tauri::command]
async fn set_auto_scenes(enabled: bool) -> R<()> {
    blocking(move || {
        let app = AppPaths::detect().map_err(e)?;
        app.ensure().map_err(e)?;
        livesetup_core::live::set_scenes_manual(&app, !enabled).map_err(e)?;
        // OBS jamais préparé : rien à piloter, le programme de fond démarrera avec « Préparer mon OBS ».
        let installed = inject::load_auto_context(&app).ok().flatten().is_some();
        if enabled && installed && process::daemon_pids().is_empty() {
            let exe = daemon_exe().filter(|p| p.exists()).ok_or("livesetup-daemon.exe introuvable à côté de LiveSetup.exe")?;
            process::spawn_detached(&exe).map_err(e)?;
            std::thread::sleep(Duration::from_millis(400));
        }
        Ok(())
    })
    .await
}

#[tauri::command]
fn set_autostart(enabled: bool) -> R<bool> {
    let exe = daemon_exe().filter(|p| p.exists()).ok_or("livesetup-daemon.exe introuvable")?;
    autostart::set(enabled.then_some(exe.as_path())).map_err(e)?;
    Ok(autostart::is_enabled_for(&exe))
}

/// Ouvre un dossier connu dans l'Explorateur (liste fermée : aucun chemin venant du web).
#[tauri::command]
fn open_folder(which: String) -> R<()> {
    let app = AppPaths::detect().map_err(e)?;
    let dir = match which.as_str() {
        "overlays" => app.overlays_dir(),
        "obs" => ObsPaths::detect(None).map_err(e)?.config_dir,
        "data" => app.data_dir.clone(),
        "vps" => app.data_dir.join("vps-relay"),
        "bin" => app.data_dir.join("bin"),
        _ => return Err("dossier inconnu".into()),
    };
    std::fs::create_dir_all(&dir).map_err(e)?;
    external::open_folder(&dir).map_err(e)
}

// ── Widgets externes (chat / alertes) ─────────────────────────────────────

/// Quels widgets externes sont enregistrés. Les URL (qui contiennent un jeton) ne sont jamais
/// renvoyées à l'interface : seulement « enregistré / absent ».
#[tauri::command]
async fn widget_status() -> R<BTreeMap<String, bool>> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let set = secrets::widget_urls(&app);
        Ok(["chat", "alerts"].into_iter().map(|k| (k.to_string(), set.contains_key(k))).collect())
    })
    .await
}

/// Enregistre (chiffré DPAPI) ou efface (`url` vide) l'URL d'un widget tiers.
#[tauri::command]
async fn set_widget_url(element: String, url: String) -> R<()> {
    blocking(move || {
        let app = AppPaths::detect().map_err(e)?;
        let name = secrets::widget_name(&element).ok_or("widget inconnu")?;
        let dir = secrets::dir(&app);
        if url.trim().is_empty() {
            return secrets::remove(&dir, name).map_err(e);
        }
        secrets::validate_widget_url(&url).map_err(e)?;
        std::fs::create_dir_all(&dir).map_err(e)?;
        secrets::store(&dir, name, url.trim()).map_err(e)
    })
    .await
}

// ── Aperçu des overlays ───────────────────────────────────────────────────

/// Marque en cours d'édition (non enregistrée), utilisée par le protocole `overlay://`.
struct PreviewBranding(Mutex<Branding>);

#[tauri::command]
fn set_preview_branding(state: tauri::State<PreviewBranding>, branding: Branding) -> R<()> {
    let errs = branding.validate();
    *state.0.lock().map_err(e)? = branding;
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join(" ; "))
    }
}

/// Positions des éléments dans la scène principale puis dans Just Chatting : l'aperçu montre exactement ce qui sera écrit
/// dans OBS (même calcul, `layout::adapt`).
#[tauri::command]
async fn preview_layout(preset_id: String, format: String, theme: String, goal: bool) -> R<Vec<livesetup_core::layout::PreviewLayout>> {
    blocking(move || {
        let p = find_preset(&AppPaths::detect().map_err(e)?, &preset_id)?;
        let theme = overlay::canonical_theme(&theme).unwrap_or(overlay::THEMES[0].id);
        let format = Format::parse(&format);
        let mut p = livesetup_core::layout::adapt(&p, format, theme);
        if goal {
            livesetup_core::layout::add_goal(&mut p, format, theme);
        }
        Ok(livesetup_core::layout::preview(&p))
    })
    .await
}

/// Transition à fabriquer avant l'injection (couleurs et format enregistrés), `None` si elle est déjà
/// prête, désactivée, ou absente du look.
#[tauri::command]
async fn transition_wanted(preset_id: String, vertical: bool) -> R<Option<transition::Wanted>> {
    blocking(move || {
        let app = AppPaths::detect().map_err(e)?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        let fallback = find_preset(&app, &preset_id).ok().and_then(|p| p.overlay).map(|o| o.theme).unwrap_or_default();
        let theme = overlay::pick_theme(&cfg.branding.theme, &fallback);
        let format = if vertical { Format::Vertical } else { Format::Horizontal };
        Ok(transition::wanted(&cfg.branding, theme, format).filter(|w| transition::cached(&app, w).is_none()))
    })
    .await
}

/// Reçoit le WebM fabriqué par l'interface (octets bruts ; clé dans l'en-tête `x-key`).
#[tauri::command]
fn transition_store(request: tauri::ipc::Request<'_>) -> R<()> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("transition : contenu inattendu".into()) };
    let key = request.headers().get("x-key").and_then(|k| k.to_str().ok()).unwrap_or_default();
    if key.len() != 20 || !key.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("transition : clé invalide".into());
    }
    transition::store(&AppPaths::detect().map_err(e)?, key, bytes).map_err(e)
}

fn overlay_response(app: &tauri::AppHandle, path: &str, vertical: bool) -> Response<Cow<'static, [u8]>> {
    let reply = |status: StatusCode, ctype: &str, body: Vec<u8>| {
        Response::builder()
            .status(status)
            .header("Content-Type", ctype)
            .header("Cache-Control", "no-store")
            // Les iframes d'aperçu sont isolées (sandbox, origine opaque) : les modules ES sont
            // chargés en mode CORS et exigent cet en-tête.
            .header("Access-Control-Allow-Origin", "*")
            .body(Cow::Owned(body))
            .unwrap()
    };
    // /<thème>/<fichier> ou /<thème>/palette/<fichier> (vignettes de la galerie, rendues avec la
    // palette propre au thème). La variante est dans le chemin, pas dans la requête : les CSS/JS
    // liés en relatif par la page héritent ainsi du même rendu.
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let (theme, palette, file) = match segs.as_slice() {
        [t, f] => (*t, false, *f),
        [t, "palette", f] => (*t, true, *f),
        _ => ("", false, ""),
    };
    if !overlay::is_theme(theme) || file.is_empty() || file.contains("..") {
        return reply(StatusCode::NOT_FOUND, "text/plain", b"introuvable".to_vec());
    }
    let mut b = app.state::<PreviewBranding>().0.lock().map(|g| g.clone()).unwrap_or_default();
    b.theme = theme.to_string();
    if palette {
        if let Some(t) = overlay::THEMES.iter().find(|t| t.id == theme) {
            [b.accent, b.accent2, b.background] = t.palettes[0].colors.map(String::from);
            [b.starting_title, b.starting_subtitle, b.brb_title, b.brb_subtitle, b.ending_title, b.ending_subtitle] = t.texts.map(String::from);
        }
    }
    if !b.validate().is_empty() {
        b = Branding { theme: theme.to_string(), ..Default::default() };
    }
    match overlay::render_set(theme, &overlay::all_elements(), &b.for_format(if vertical { Format::Vertical } else { Format::Horizontal }), paths::assets_dir().as_deref()) {
        Ok(files) => match files.into_iter().find(|(n, _)| n == file) {
            Some((n, content)) => {
                let ctype = if n.ends_with(".css") {
                    "text/css; charset=utf-8"
                } else if n.ends_with(".js") {
                    "text/javascript; charset=utf-8"
                } else {
                    "text/html; charset=utf-8"
                };
                reply(StatusCode::OK, ctype, content.into_bytes())
            }
            None => reply(StatusCode::NOT_FOUND, "text/plain", b"introuvable".to_vec()),
        },
        Err(err) => reply(StatusCode::INTERNAL_SERVER_ERROR, "text/plain; charset=utf-8", err.to_string().into_bytes()),
    }
}

/// Une seule fois dans le programme : chaque appel de la macro embarque toute l'interface.
fn context() -> tauri::Context {
    tauri::generate_context!()
}

fn main() {
    // Lanceur « OBS Vertical » : aucun WebView, quelques Mo pendant la session.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--obs-vertical") {
        std::process::exit(multistream::obs_vertical(args.get(i + 1).map(String::as_str).unwrap_or_default()));
    }
    // « Appuie sur une touche… » : voir `live::capture_key`.
    if args.get(1).is_some_and(|a| a == live::CAPTURE_ARG) {
        std::process::exit(livesetup_core::keywatch::capture_process());
    }
    // Image d'OBS dans une fenêtre, pour TikTok LIVE Studio.
    if args.get(1).is_some_and(|a| a == tiktok_image::ARG) {
        std::process::exit(tiktok_image::run(context()));
    }
    // Appels de l'installateur Windows : aucune fenêtre, un code de sortie.
    if let Some(code) = space::installer_call(&args[1..]) {
        std::process::exit(code);
    }
    space::purge_at_startup();
    repair_at_startup();
    // Pendant que la fenêtre s'ouvre : lecture du matériel, et premier relevé de la mémoire de la carte
    // graphique (≈ 300 ms la première fois, instantané ensuite). Les écrans n'ont plus à les attendre.
    std::thread::spawn(detect::gpu::vram_usage);
    std::thread::spawn(easy::fresh_detection);
    if let Ok(app) = AppPaths::detect() {
        livesetup_core::update::clean(&app);
    }
    let run = tauri::Builder::default()
        .setup(|app| Ok(space::open_window(app)?))
        .manage(PreviewBranding(Mutex::new(Branding::default())))
        .register_uri_scheme_protocol("overlay", |ctx, req| {
            // « fmt=v » : aperçu 9:16, donc les followers TikTok dans la barre d'objectif.
            let vertical = req.uri().query().is_some_and(|q| q.split('&').any(|kv| kv == "fmt=v"));
            overlay_response(ctx.app_handle(), req.uri().path(), vertical)
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            detect_all,
            status,
            list_presets,
            list_themes,
            get_config,
            save_config,
            plan,
            inject_preset,
            verify_obs,
            obs_overlay,
            list_snapshots,
            rollback,
            daemon,
            set_auto_scenes,
            set_autostart,
            guide::guide_check,
            guide::guide_open_obs,
            open_folder,
            set_preview_branding,
            preview_layout,
            transition_wanted,
            transition_store,
            widget_status,
            set_widget_url,
            easy::easy_state,
            easy::easy_set_key,
            easy::easy_forget_key,
            easy::easy_test_key,
            easy::easy_set_upload,
            easy::easy_apply_keys,
            easy::easy_copy_tiktok,
            easy::easy_rollback,
            easy::easy_install_vertical,
            tiktok::easy_vertical_check,
            tiktok::studio_state,
            tiktok::studio_launch,
            golive::golive_prepare,
            golive::tiktok_key_wait,
            golive::tiktok_key_cancel,
            tips::tips_state,
            tips::tips_connect,
            tips::tips_cancel,
            tips::tips_set_token,
            tips::tips_forget,
            tips::tips_open_page,
            easy::easy_open_help,
            easy::easy_explain,
            update::update_check,
            update::update_install,
            twitch::twitch_state,
            twitch::twitch_sync,
            twitch::twitch_identity,
            twitch::twitch_start,
            twitch::twitch_poll,
            twitch::twitch_reopen,
            twitch::twitch_cancel,
            twitch::twitch_disconnect,
            twitch::twitch_key,
            twitch::twitch_channel,
            twitch::twitch_set_channel,
            twitch::twitch_categories,
            extras::easy_alerts_state,
            extras::easy_overlay_link,
            extras::easy_export_config,
            extras::easy_import_config,
            live::live_state,
            live::live_scene,
            live::live_toggle_mute,
            live::live_camera,
            live::live_stream,
            live::live_vertical,
            live::live_set_hotkeys,
            live::live_capture_key,
            live::live_capture_cancel,
            live::live_key_help,
            live::live_set_delay,
            live::live_restart_stream,
            live::easy_upload_test,
            live::easy_upload_known,
            multistream::ms_state,
            multistream::ms_save_settings,
            multistream::ms_add_target,
            multistream::ms_update_target,
            multistream::ms_delete_target,
            multistream::ms_set_restream_key,
            multistream::ms_copy_key,
            multistream::ms_test_target,
            multistream::ms_bandwidth_test,
            multistream::ms_relay,
            multistream::ms_vps_bundle,
            multistream::ms_multirtmp_guide,
            multistream::ms_apply_obs,
            multistream::ms_restore_obs,
            multistream::dual_prepare,
            multistream::dual_launch,
            multistream::dual_guide,
            multistream::overlay_dispatch,
            space::profile_get,
            space::profile_set_name,
            space::profile_set_avatar,
            space::profile_remove_avatar,
            space::theme_set,
            space::page_ready,
            space::reset_preview,
            space::reset_run,
            space::reset_restart
        ])
        .run(context());
    if let Err(err) = run {
        // Sans console, un `panic` serait invisible : l'utilisateur verrait seulement « rien ».
        multistream::message(
            "LiveSetup",
            &format!("LiveSetup n'a pas pu s'ouvrir. Il a besoin de « Microsoft Edge WebView2 » (gratuit, déjà présent sur Windows 11) : installe-le depuis le site de Microsoft, puis relance LiveSetup.\n\nDétail : {err}"),
            true,
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    fn scripts() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui");
        let list: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|f| f.path())
            .filter(|p| p.extension().is_some_and(|x| x == "js"))
            .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
            .collect();
        assert!(list.iter().any(|(n, _)| n == "home.js"));
        list
    }

    /// Un bouton qui appelle une commande inconnue de Tauri est un bouton mort.
    #[test]
    fn every_command_called_by_the_page_exists() {
        let main = include_str!("main.rs");
        let start = main.find("generate_handler!").unwrap();
        let known: BTreeSet<&str> = main[start..start + main[start..].find("])").unwrap()].split([',', '[', '\n']).filter_map(|x| x.trim().rsplit("::").next()).collect();
        for (name, js) in scripts() {
            for part in js.split("invoke('").skip(1) {
                let cmd = part.split('\'').next().unwrap();
                assert!(known.contains(cmd), "{name} : commande « {cmd} » absente");
            }
        }
    }

    /// Une clé n'est jamais rendue à la page : ni lue pour être copiée, ni demandée au presse-papiers.
    #[test]
    fn page_never_reads_a_key() {
        for (name, js) in scripts() {
            assert!(!js.contains("reveal"), "{name}");
            for line in js.lines().filter(|l| l.contains("clipboard")) {
                assert!(!line.contains("readText") && !line.contains("easy_copy") && !line.contains("ms_copy_key"), "{name} : {line}");
            }
        }
    }
}