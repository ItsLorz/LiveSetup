//! Commandes du module « Multistream & Dual-Preview » et mode sans fenêtre `--obs-vertical`.
//!
//! Aucune clé ne revient vers la page : le bouton « Copier la clé » (plugin obs-multi-rtmp) demande
//! une copie native (voir `clipboard.rs`).

use crate::{blocking, e, find_preset, obs_paths, R};
use livesetup_core::config::UserConfig;
use livesetup_core::detect::gpu::{self, Gpu, VramUsage};
use livesetup_core::detect;
use livesetup_core::dual::{self, DualStatus};
use livesetup_core::inject::{self, ApplyOptions, ApplyReport, ObsGuard, PlanInput};
use livesetup_core::obs::plugins::{self, PluginInfo};
use livesetup_core::obsws::ObsClient;
use livesetup_core::paths::{self, AppPaths, ObsPaths};
use livesetup_core::preflight::Report;
use livesetup_core::{bus, process, secrets, util};
use livesetup_multistream::multirtmp::{self, LogCheck};
use livesetup_multistream::net::{self, ConnTest};
use livesetup_multistream::obs_service;
use livesetup_multistream::preflight::{self, Budget};
use livesetup_multistream::relay;
use livesetup_multistream::status::RelayStatus;
use livesetup_multistream::target::{self, Config, Feed, Mode, Platform, RelayHost, Target};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const RELAY_EXE: &str = "livesetup-relay.exe";

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

fn obs() -> R<(Option<PathBuf>, ObsPaths)> {
    let install = detect::obs_install::detect().map(|i| i.install_dir);
    let o = ObsPaths::detect(install.as_deref()).map_err(e)?;
    Ok((install, o))
}

fn ws_client(o: &ObsPaths) -> R<ObsClient> {
    let ws = o.websocket_config().filter(|w| w.enabled).ok_or("Serveur WebSocket d'OBS désactivé : active Auto-Context à la configuration.")?;
    ObsClient::connect(ws.port, ws.password.as_deref(), Duration::from_secs(2)).map_err(|err| format!("OBS injoignable : {err}"))
}

/// Preset installé (auto_context.json), sinon celui passé par la page.
fn current_preset(app: &AppPaths, fallback: &str) -> String {
    inject::load_auto_context(app).ok().flatten().map(|c| c.preset_id).filter(|p| !p.is_empty()).unwrap_or_else(|| fallback.to_string()).trim_end_matches("-vertical").to_string()
}

// ── État complet du module ───────────────────────────────────────────────────

/// Partie lente de l'état (GPU, VRAM, connexion à OBS) : relue toutes les 15 s, alors que la page
/// interroge `ms_state` toutes les 3 s.
#[derive(Clone)]
struct Slow {
    gpus: Vec<Gpu>,
    vram: Option<VramUsage>,
    dock_published: bool,
}
static SLOW: Mutex<Option<(Instant, Slow)>> = Mutex::new(None);

fn slow_state(o: &ObsPaths, vertical_dock: bool) -> Slow {
    let mut g = SLOW.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((_, s)) = g.as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(15)) {
        return s.clone();
    }
    // Mode dock : la scène réservoir existe-t-elle dans l'OBS principal ? (OBS fermé ⇒ non)
    let dock_published = vertical_dock
        && !process::obs_pids().is_empty()
        && ws_client(o).ok().and_then(|mut c| c.scene_names().ok()).is_some_and(|s| s.iter().any(|n| n == dual::DOCK_SCENE));
    let s = Slow { gpus: gpu::detect().unwrap_or_default(), vram: gpu::vram_usage(), dock_published };
    *g = Some((Instant::now(), s.clone()));
    s
}

fn forget_slow_state() {
    *SLOW.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

#[derive(Serialize)]
pub struct MsState {
    config: Config,
    keys: BTreeMap<String, bool>,
    restream_key: bool,
    relay: Option<RelayStatus>,
    ffmpeg: bool,
    mediamtx: bool,
    plugins: Vec<PluginInfo>,
    multirtmp: LogCheck,
    preflight: Report,
    budget: Budget,
    horizontal_kbps: Option<u32>,
    vertical_kbps: Option<u32>,
    dual: DualStatus,
    preset_id: String,
    service_backup: bool,
}

#[tauri::command]
pub async fn ms_state(preset_id: String) -> R<MsState> {
    blocking(move || {
        let app = app()?;
        let (install, o) = obs()?;
        let cfg = Config::load_or_repair(&app).map_err(e)?.0;
        let pid = current_preset(&app, &preset_id);
        let keys = cfg.targets.iter().map(|t| (t.id.clone(), target::has_key(&app, &t.id))).collect();
        let sdir = secrets::dir(&app);
        let relay_st = RelayStatus::load(&app).filter(|s| s.fresh());
        let ffmpeg = relay::find_binary(&app, "ffmpeg.exe").is_some();
        let mediamtx = relay::find_binary(&app, "mediamtx.exe").is_some();
        let plugins = plugins::detect(install.as_deref(), Some(&o));
        let mr = multirtmp::check(&o.config_dir);
        let h_dir = o.profiles_dir.join(format!("LiveSetup_{pid}"));
        let v_dir = o.profiles_dir.join(dual::vertical_dir_name(&pid));
        let h_kbps = preflight::profile_bitrate_kbps(&h_dir).or_else(|| o.active_selection().profile_dir.and_then(|d| preflight::profile_bitrate_kbps(&o.profiles_dir.join(d))));
        let v_kbps = preflight::profile_bitrate_kbps(&v_dir);
        let Slow { gpus, vram, dock_published } = slow_state(&o, plugins::find(&plugins, plugins::PluginKind::VerticalDock).is_some());
        // Ports : un port tenu par notre relais / daemon n'est pas un conflit.
        let ours_relay = relay_st.is_some();
        let ours_bus = !process::daemon_pids().is_empty();
        let ports = vec![
            (cfg.relay.rtmp_port, "RTMP relais", net::port_free(cfg.relay.rtmp_port), ours_relay),
            (cfg.relay.api_port, "API MediaMTX", net::port_free(cfg.relay.api_port), ours_relay),
            (bus::BUS_PORT, "bus overlays", net::port_free(bus::BUS_PORT), ours_bus),
        ];
        let inp = preflight::Input {
            horizontal_kbps: h_kbps.unwrap_or(6160),
            vertical_kbps: v_kbps,
            ports,
            vram: vram.clone(),
            ffmpeg,
            mediamtx,
            multirtmp_loaded: plugins::find(&plugins, plugins::PluginKind::MultiRtmp).map(|_| mr.loaded.unwrap_or(false)),
        };
        let (mut report, budget) = preflight::run(&cfg, &inp);
        if h_kbps.is_none() {
            report.info("ms.bitrate", "débit OBS illisible : 6 Mb/s supposés");
        }
        let vertical_running = false;
        let dual = dual::status_with(&app, &o, install.as_deref(), &pid, &gpus, vram.as_ref(), vertical_running, dock_published);
        Ok(MsState {
            config: cfg,
            keys,
            restream_key: sdir.join(format!("{}.dpapi", target::RESTREAM_KEY)).exists(),
            relay: relay_st,
            ffmpeg,
            mediamtx,
            plugins,
            multirtmp: mr,
            preflight: report,
            budget,
            horizontal_kbps: h_kbps,
            vertical_kbps: v_kbps,
            dual,
            preset_id: pid,
            service_backup: sdir.join(format!("{}.dpapi", target::SERVICE_BACKUP)).exists(),
        })
    })
    .await
}

// ── Configuration et cibles ──────────────────────────────────────────────────

#[derive(serde::Deserialize)]
pub struct Settings {
    mode: Mode,
    relay_host: RelayHost,
    vps_url: String,
    upload_mbps: Option<f64>,
    vertical_live: bool,
}

#[tauri::command]
pub async fn ms_save_settings(settings: Settings) -> R<()> {
    blocking(move || {
        let app = app()?;
        let mut c = Config::load(&app).map_err(e)?;
        c.mode = settings.mode;
        c.relay.host = settings.relay_host;
        c.relay.vps_url = settings.vps_url.trim().to_string();
        c.upload_kbps = settings.upload_mbps.filter(|m| *m > 0.0 && *m < 10_000.0).map(|m| (m * 1000.0).round() as u32);
        c.vertical_live = settings.vertical_live;
        c.save(&app).map_err(e)
    })
    .await
}

#[derive(serde::Deserialize)]
pub struct NewTarget {
    name: String,
    platform: Platform,
    ingest: String,
    feed: Feed,
    key: String,
}

/// Ajoute une cible et chiffre sa clé. Renvoie un avertissement de format éventuel.
#[tauri::command]
pub async fn ms_add_target(target: NewTarget) -> R<Option<String>> {
    blocking(move || {
        let app = app()?;
        let mut c = Config::load(&app).map_err(e)?;
        let warn = target::check_key(target.platform, &target.key).map_err(e)?;
        let ingest = if target.ingest.trim().is_empty() { target.platform.default_ingest().unwrap_or_default().to_string() } else { target.ingest.trim().to_string() };
        let id = target::new_id(&target.name, &c.targets);
        c.targets.push(Target { id: id.clone(), name: target.name.trim().to_string(), platform: target.platform, ingest, enabled: true, feed: target.feed });
        c.validate().map_err(e)?;
        target::store_key(&app, &id, &target.key).map_err(e)?;
        if let Err(err) = c.save(&app) {
            let _ = target::remove_key(&app, &id);
            return Err(e(err));
        }
        Ok(warn)
    })
    .await
}

#[tauri::command]
pub async fn ms_update_target(id: String, enabled: bool, feed: Feed, key: Option<String>) -> R<Option<String>> {
    blocking(move || {
        let app = app()?;
        let mut c = Config::load(&app).map_err(e)?;
        let t = c.targets.iter_mut().find(|t| t.id == id).ok_or("cible inconnue")?;
        t.enabled = enabled;
        t.feed = feed;
        let mut warn = None;
        if let Some(k) = key.filter(|k| !k.trim().is_empty()) {
            warn = target::check_key(t.platform, &k).map_err(e)?;
            target::store_key(&app, &id, &k).map_err(e)?;
        }
        c.save(&app).map_err(e)?;
        Ok(warn)
    })
    .await
}

#[tauri::command]
pub async fn ms_delete_target(id: String) -> R<()> {
    blocking(move || {
        let app = app()?;
        let mut c = Config::load(&app).map_err(e)?;
        c.targets.retain(|t| t.id != id);
        c.save(&app).map_err(e)?;
        target::remove_key(&app, &id).map_err(e)
    })
    .await
}

#[tauri::command]
pub async fn ms_set_restream_key(key: String) -> R<()> {
    blocking(move || {
        let app = app()?;
        target::check_key(Platform::Custom, &key).map_err(e)?;
        secrets::store(&secrets::dir(&app), target::RESTREAM_KEY, key.trim()).map_err(e)
    })
    .await
}

/// Copie demandée par l'utilisateur (obs-multi-rtmp) : la page ne reçoit pas la clé.
#[tauri::command]
pub async fn ms_copy_key(window: tauri::WebviewWindow, id: String) -> R<()> {
    let owner = crate::clipboard::owner(&window)?;
    blocking(move || {
        let key = target::load_key(&app()?, &id).map_err(e)?.ok_or("aucune clé enregistrée")?;
        crate::clipboard::copy_secret(owner, &key)
    })
    .await
}

// ── Tests de connexion ───────────────────────────────────────────────────────

#[tauri::command]
pub async fn ms_test_target(id: String) -> R<ConnTest> {
    blocking(move || {
        let c = Config::load(&app()?).map_err(e)?;
        let t = c.targets.iter().find(|t| t.id == id).ok_or("cible inconnue")?;
        Ok(net::test_ingest(&t.ingest))
    })
    .await
}

#[derive(Serialize)]
pub struct Bandwidth {
    kbps: u32,
    /// La connexion a suivi le débit demandé : elle tient « au moins » ça, rien n'est enregistré.
    capped: bool,
}

/// Test de débit Twitch (ne diffuse rien) ; enregistre le débit mesuré comme upload, sauf quand le
/// test a atteint son plafond (la vraie capacité est plus haute).
#[tauri::command]
pub async fn ms_bandwidth_test(id: String) -> R<Bandwidth> {
    blocking(move || {
        let app = app()?;
        let m = relay::twitch_bandwidth_test(&app, &id, 8000, 12).map_err(e)?;
        if !m.capped {
            let mut c = Config::load(&app).map_err(e)?;
            c.upload_kbps = Some(m.kbps);
            c.save(&app).map_err(e)?;
        }
        Ok(Bandwidth { kbps: m.kbps, capped: m.capped })
    })
    .await
}

// ── Relais ───────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn ms_relay(action: String) -> R<bool> {
    blocking(move || {
        let app = app()?;
        match action.as_str() {
            "start" => {
                let alive = |pid: u32| process::list_processes().iter().any(|p| p.pid == pid);
                if RelayStatus::load(&app).is_some_and(|s| s.fresh() && alive(s.pid)) {
                    return Ok(true);
                }
                let exe = std::env::current_exe().map_err(e)?.with_file_name(RELAY_EXE);
                if !exe.exists() {
                    return Err(format!("{RELAY_EXE} introuvable à côté de LiveSetup : dézippe à nouveau l'application, sans séparer les fichiers"));
                }
                let pid = process::spawn_detached_args(&exe, &["run"]).map_err(e)?;
                // Le superviseur publie son état en < 3 s, ou s'arrête en publiant son erreur.
                for _ in 0..16 {
                    std::thread::sleep(Duration::from_millis(500));
                    let running = alive(pid);
                    let own = RelayStatus::load(&app).filter(|s| s.pid == pid);
                    if running && own.as_ref().is_some_and(|s| s.fresh()) {
                        return Ok(true);
                    }
                    if !running {
                        return Err(own.and_then(|s| s.error).unwrap_or_else(|| "le relais s'est arrêté au démarrage : un antivirus l'a peut-être bloqué".into()));
                    }
                }
                Err("le relais ne répond pas : arrête-le, puis réessaie".into())
            }
            "stop" => {
                relay::request_stop(&app)?;
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(400));
                    if !RelayStatus::load(&app).map(|s| s.fresh() && s.running).unwrap_or(false) {
                        return Ok(false);
                    }
                }
                Ok(false)
            }
            _ => Err("action inconnue".into()),
        }
    })
    .await
}

#[tauri::command]
pub async fn ms_vps_bundle() -> R<PathBuf> {
    blocking(|| {
        let app = app()?;
        let c = Config::load(&app).map_err(e)?;
        let sdir = secrets::dir(&app);
        let pass = match secrets::load(&sdir, target::VPS_PUBLISH_PASS).map_err(e)? {
            Some(p) => p,
            None => {
                let p = util::random_password(24);
                secrets::store(&sdir, target::VPS_PUBLISH_PASS, &p).map_err(e)?;
                p
            }
        };
        let dir = app.data_dir.join("vps-relay");
        for (name, content) in livesetup_multistream::mediamtx::vps_bundle(&c, &pass) {
            util::write_atomic(&dir.join(name), content.as_bytes()).map_err(e)?;
        }
        Ok(dir)
    })
    .await
}

#[tauri::command]
pub async fn ms_multirtmp_guide() -> R<String> {
    blocking(|| Ok(multirtmp::guide(&Config::load(&app()?).map_err(e)?))).await
}

// ── Service de diffusion d'OBS ───────────────────────────────────────────────

/// Branche OBS sur le mode choisi (relais / Restream), après sauvegarde chiffrée du service
/// courant. Refusé pendant un live. Renvoie la description du service appliqué (sans clé).
#[tauri::command]
pub async fn ms_apply_obs() -> R<String> {
    blocking(|| {
        let app = app()?;
        let (_, o) = obs()?;
        let cfg = Config::load(&app).map_err(e)?;
        let mut c = ws_client(&o)?;
        if c.is_streaming().map_err(e)? {
            return Err("OBS est en direct : arrête le stream avant de changer de service.".into());
        }
        if cfg.mode == Mode::Relay && cfg.relay.host == RelayHost::Vps && cfg.relay.vps_url.trim().is_empty() {
            return Err("saisis d'abord l'adresse de ton VPS (par exemple rtmp://mon-vps.fr:1935)".into());
        }
        let sdir = secrets::dir(&app);
        let (kind, settings) = match cfg.mode {
            Mode::Relay => {
                let pass = if cfg.relay.host == RelayHost::Vps { secrets::load(&sdir, target::VPS_PUBLISH_PASS).map_err(e)?.ok_or("génère d'abord les fichiers du VPS (mot de passe de publication)")?.into() } else { None::<String> };
                obs_service::relay_service(&cfg, Feed::Horizontal, pass.as_deref())
            }
            Mode::Restream => obs_service::restream_service(&secrets::load(&sdir, target::RESTREAM_KEY).map_err(e)?.ok_or("enregistre d'abord ta clé Restream")?),
            Mode::MultiRtmp => return Err("obs-multi-rtmp : le service principal d'OBS reste le tien ; ajoute les cibles dans le dock du plugin.".into()),
            Mode::Off => return Err("choisis d'abord un mode".into()),
        };
        let current = c.stream_service().map_err(e)?;
        if !obs_service::is_livesetup_service(&current) {
            let b = obs_service::backup_payload(&current).ok_or("service OBS illisible")?;
            secrets::store(&sdir, target::SERVICE_BACKUP, &b).map_err(e)?;
        }
        c.set_stream_service(kind, settings.clone()).map_err(e)?;
        Ok(obs_service::describe(&json!({ "streamServiceType": kind, "streamServiceSettings": settings })))
    })
    .await
}

/// Rétablit le service d'OBS sauvegardé avant le premier « Appliquer ».
#[tauri::command]
pub async fn ms_restore_obs() -> R<String> {
    blocking(|| {
        let app = app()?;
        let (_, o) = obs()?;
        let sdir = secrets::dir(&app);
        let b = secrets::load(&sdir, target::SERVICE_BACKUP).map_err(e)?.ok_or("aucune sauvegarde du service OBS")?;
        let (kind, settings) = obs_service::restore_payload(&b).ok_or("sauvegarde illisible")?;
        let mut c = ws_client(&o)?;
        if c.is_streaming().map_err(e)? {
            return Err("OBS est en direct : arrête le stream d'abord.".into());
        }
        c.set_stream_service(&kind, settings.clone()).map_err(e)?;
        secrets::remove(&sdir, target::SERVICE_BACKUP).map_err(e)?;
        Ok(obs_service::describe(&json!({ "streamServiceType": kind, "streamServiceSettings": settings })))
    })
    .await
}

// ── Dual-Preview ─────────────────────────────────────────────────────────────

/// Prépare profil + collection + overlays 9:16 **sans fermer OBS** (snapshot avant écriture),
/// puis écrit le lanceur « OBS Vertical ».
#[tauri::command]
pub async fn dual_prepare(preset_id: String) -> R<ApplyReport> {
    blocking(move || {
        let det = detect::run();
        let (o, app) = (obs_paths(&det)?, app()?);
        let pid = current_preset(&app, &preset_id);
        let p = find_preset(&app, &pid)?;
        let mut cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        cfg.format = "vertical".into();
        let a = paths::assets_dir();
        let plan = inject::build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &o, app: &app, assets: a.as_deref() }).map_err(e)?;
        let opts = ApplyOptions { companion: true, relaunch: false, guard: ObsGuard::System, ..Default::default() };
        let mut report = inject::apply(&plan, &o, &app, None, &opts).map_err(e)?;
        let install = det.obs.as_ref().map(|x| x.install_dir.clone());
        let found = plugins::detect(install.as_deref(), Some(&o));
        if plugins::find(&found, plugins::PluginKind::VerticalDock).is_some() {
            // Mode dock : overlays 9:16 publiés comme sources réutilisables dans l'OBS principal.
            // Jamais dans une collection de l'utilisateur : seulement dans celle créée par LiveSetup.
            let items = dual::dock_sources(&o, &pid).map_err(e)?;
            let ours = inject::load_auto_context(&app).ok().flatten().map(|c| c.collection);
            let ready = ws_client(&o).and_then(|mut c| {
                let v = c.request_ready("GetSceneCollectionList", json!({}), Instant::now() + Duration::from_secs(10)).map_err(e)?;
                let current = v["currentSceneCollectionName"].as_str().unwrap_or_default().to_string();
                match &ours {
                    Some(o) if *o != current => Err(format!("OBS affiche « {current} » au lieu de « {o} »")),
                    _ => Ok(c),
                }
            });
            forget_slow_state();
            match ready {
                Ok(mut c) => {
                    let (n, m) = dual::publish_dock_sources(&mut c, &items).map_err(e)?;
                    report.notes.push(format!("{n} source(s) 9:16 créée(s), {m} mise(s) à jour dans « {} » : ajoute-les au dock Vertical (source existante).", dual::DOCK_SCENE));
                }
                Err(err) => report.notes.push(format!("Ouvre OBS puis relance « Préparer le 9:16 » pour publier les overlays dans le dock Vertical ({err}).")),
            }
        } else {
            let exe = std::env::current_exe().map_err(e)?;
            dual::write_launcher(&app, &exe, &pid).map_err(e)?;
        }
        Ok(report)
    })
    .await
}

/// Lance « OBS Vertical » (processus LiveSetup sans fenêtre qui surveille l'instance).
#[tauri::command]
pub async fn dual_launch(preset_id: String) -> R<()> {
    blocking(move || {
        let app = app()?;
        let pid = current_preset(&app, &preset_id);
        let exe = std::env::current_exe().map_err(e)?;
        process::spawn_detached_args(&exe, &["--obs-vertical", &pid]).map_err(e)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn dual_guide(preset_id: String) -> R<PathBuf> {
    blocking(move || {
        let app = app()?;
        let (install, o) = obs()?;
        let pid = current_preset(&app, &preset_id);
        let found = plugins::detect(install.as_deref(), Some(&o));
        let plugin = plugins::find(&found, plugins::PluginKind::VerticalDock);
        let mode = if plugin.is_some() { dual::DualMode::Dock } else { dual::DualMode::MultiInstance };
        let odir = app.overlays_dir().join(format!("{pid}-vertical"));
        let mut names: Vec<String> = std::fs::read_dir(&odir).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".html")).collect()).unwrap_or_default();
        names.sort();
        let path = app.data_dir.join("Dual-Preview.md");
        let dock = if mode == dual::DualMode::Dock { dual::dock_sources(&o, &pid).unwrap_or_default() } else { vec![] };
        util::write_atomic(&path, dual::guide(mode, plugin, &odir, &names, &dock).as_bytes()).map_err(e)?;
        Ok(path)
    })
    .await
}

/// Appel d'overlay vers toutes les instances (bus du daemon + obs-websocket, même id).
#[tauri::command]
pub async fn overlay_dispatch(method: String, args: Value) -> R<Vec<&'static str>> {
    blocking(move || {
        let app = app()?;
        let mut client = obs().ok().and_then(|(_, o)| ws_client(&o).ok());
        bus::dispatch(&app, client.as_mut(), &method, args)
    })
    .await
}

// ── Mode sans fenêtre : LiveSetup.exe --obs-vertical <preset> ─────────────────

#[cfg(windows)]
pub(crate) fn message(title: &str, text: &str, error: bool) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_ICONINFORMATION, MB_OK};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION });
    }
}
#[cfg(not(windows))]
pub(crate) fn message(title: &str, text: &str, _: bool) {
    eprintln!("{title} : {text}");
}

/// Garde-fous → `obs64 --multi` sur le profil 9:16 → attente → rétablissement de la sélection
/// de l'OBS principal si l'instance verticale l'a remplacée. Code de sortie 0 = succès.
pub fn obs_vertical(preset: &str) -> i32 {
    let run = || -> Result<Option<String>, String> {
        let app = app()?;
        let (install, o) = obs()?;
        let install = install.ok_or("OBS introuvable")?;
        let pid = preset.trim_end_matches("-vertical");
        let dir = dual::vertical_dir_name(pid);
        let name = dual::vertical_profile_name(&o, pid).ok_or("profil 9:16 absent : ouvre LiveSetup → Multistream & Dual-Preview → « Préparer le 9:16 »")?;
        let mut checks = Report::default();
        dual::guard(&gpu::detect().unwrap_or_default(), gpu::vram_usage().as_ref(), &mut checks);
        if let Some(f) = checks.failures().first() {
            return Err(format!("{}\n{}", f.message, f.hint.clone().unwrap_or_default()));
        }
        let before = dual::snapshot_selection(&o);
        let child = process::launch_obs_multi(&install, &name, &name).map_err(e)?;
        // Attente passive (2 s) de la fin de l'instance verticale.
        while process::list_processes().iter().any(|p| p.pid == child) {
            std::thread::sleep(Duration::from_secs(2));
        }
        std::thread::sleep(Duration::from_millis(500));
        let restored = dual::restore_selection(&o, &before, &dir, !process::obs_pids().is_empty()).map_err(e)?;
        let _ = std::fs::write(app.state_dir.join("obs-vertical.log"), format!("{} : instance verticale fermée, sélection rétablie : {restored}\n", util::utc_iso(util::now_unix())));
        Ok(None)
    };
    match run() {
        Ok(_) => 0,
        Err(err) => {
            message("LiveSetup — OBS Vertical", &err, true);
            1
        }
    }
}
