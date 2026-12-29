//! Parcours « Débutant Zéro-Stress » (Twitch seul / TikTok seul / Twitch + TikTok).
//!
//! - État et pastille de faisabilité : [`livesetup_core::destination`] (machine d'états pure) ;
//! - clés de stream : chiffrées DPAPI (`secrets`), **jamais** renvoyées à la page, jamais dans un
//!   preset ni dans config.toml ; poussées dans OBS par obs-websocket (`SetStreamServiceSettings`),
//!   OBS les enregistre lui-même dans le `service.json` du profil LiveSetup (couvert par le
//!   snapshot : le retour arrière les retire) ;
//! - module vertical (Aitum Vertical) : installation guidée, binaire officiel épinglé (taille +
//!   SHA-256), installeur lancé par Windows (UAC validé par l'utilisateur) ;
//! - retour arrière en 1 clic : snapshot pris juste avant le dernier « Préparer mon OBS ».

use crate::{blocking, e, find_preset, R};
use livesetup_core::backup::SnapshotStore;
use livesetup_core::config::UserConfig;
use livesetup_core::destination::{self, Destination, Facts, Resolution};
use livesetup_core::detect::{self, gpu, Detection};
use livesetup_core::inject::load_auto_context;
use livesetup_core::layout::{self, Format};
use livesetup_core::obs::plugins::{self, PluginKind};
use livesetup_core::obs::vertical;
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::overlay;
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::{external, process, secrets, util};
use livesetup_multistream::target::Config as MsConfig;
use livesetup_multistream::{net, relay};
use serde::Serialize;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::Emitter;

pub const TWITCH_KEY: &str = "easy-twitch-key";
pub const TIKTOK_KEY: &str = "easy-tiktok-key";
pub const TIKTOK_SERVER: &str = "easy-tiktok-server";
pub const TIKTOK_PRODUCER: &str = "https://livecenter.tiktok.com/producer";
const TWITCH_INGEST: &str = "rtmp://live.twitch.tv/app";
const LAST_LAUNCH: &str = "easy-last-launch.json";

/// Installeur officiel d'Aitum Vertical, épinglé (téléchargé et vérifié le 2026-12-21 : signature
/// Authenticode valide « Aitum Ltd »). Toute autre taille / empreinte est refusée.
pub const VERTICAL_URL: &str = "https://github.com/Aitum/obs-vertical-canvas/releases/download/1.6.9/vertical-canvas-windows-installer.exe";
pub const VERTICAL_SIZE: u64 = 3_911_808;
pub const VERTICAL_SHA256: &str = "fb0197419cdc7dd8c89985bc77bbdb7f76b2301a2cf02e53fc2fb59d3bc9764d";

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

fn ws(o: &ObsPaths) -> R<ObsClient> {
    let w = o.websocket_config().filter(|w| w.enabled).ok_or("OBS n'est pas encore pilotable : ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».")?;
    ObsClient::connect(w.port, w.password.as_deref(), Duration::from_secs(3)).map_err(|_| "OBS ne répond pas encore : attends qu'il soit ouvert, puis réessaie.".to_string())
}

/// Détection matérielle mise en cache 60 s (l'étape 1 la redemande à chaque clic).
static DET: Mutex<Option<(Instant, Detection)>> = Mutex::new(None);
pub(crate) fn detection() -> Detection {
    detection_within(Duration::from_secs(60))
}
/// Relue maintenant, sauf si une lecture vient de se terminer (démarrage de l'application).
pub(crate) fn fresh_detection() -> Detection {
    detection_within(Duration::from_secs(2))
}
fn detection_within(age: Duration) -> Detection {
    let mut g = DET.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((t, d)) = g.as_ref() {
        if t.elapsed() < age {
            return d.clone();
        }
    }
    let d = detect::run();
    *g = Some((Instant::now(), d.clone()));
    d
}

pub(crate) fn has(app: &AppPaths, name: &str) -> bool {
    secrets::dir(app).join(format!("{name}.dpapi")).exists()
}

/// Débit (vidéo + audio) du preset dans un format.
fn bitrate(app: &AppPaths, preset_id: &str, fmt: Format, theme: &str, tested: Option<u32>) -> u32 {
    find_preset(app, preset_id.trim_end_matches("-vertical"))
        .map(|p| {
            let a = layout::adapt(&p, fmt, theme);
            // Débit réellement écrit dans OBS (abaissé par le test de connexion si besoin).
            livesetup_core::autobitrate::effective(a.output.video_bitrate_kbps, tested) + a.output.audio_bitrate_kbps
        })
        .unwrap_or(6160)
}

fn facts(app: &AppPaths, det: &Detection, preset_id: &str) -> Facts {
    let cfg = UserConfig::load(&app.config_file()).unwrap_or_default();
    let theme = overlay::canonical_theme(&cfg.branding.theme).unwrap_or(overlay::THEMES[0].id);
    let o = det.obs_paths.clone().or_else(|| ObsPaths::detect(det.obs.as_ref().map(|i| i.install_dir.as_path())).ok());
    let found = plugins::detect(det.obs.as_ref().map(|i| i.install_dir.as_path()), o.as_ref());
    Facts {
        hw_encoder: det.encoders.iter().any(|x| x != "x264"),
        nvenc: det.encoders.iter().any(|x| x.contains("nvenc")),
        vram_total_mb: det.gpus.iter().map(|g| g.dedicated_vram_mb).max(),
        vram_free_mb: gpu::vram_usage().map(|v| v.free_mb()),
        upload_kbps: MsConfig::load(app).ok().and_then(|c| c.upload_kbps),
        horizontal_kbps: bitrate(app, preset_id, Format::Horizontal, theme, cfg.bitrate_kbps),
        vertical_kbps: bitrate(app, preset_id, Format::Vertical, theme, cfg.bitrate_kbps),
        vertical_plugin: plugins::find(&found, PluginKind::VerticalDock).is_some(),
        obs_version: det.obs.as_ref().and_then(|i| i.version_tuple()),
        twitch_key: has(app, TWITCH_KEY),
        tiktok_key: has(app, TIKTOK_KEY) && has(app, TIKTOK_SERVER),
        tiktok_studio: cfg.tiktok_studio,
        studio_installed: cfg.tiktok_studio && livesetup_core::tiktok_studio::detect().is_some(),
    }
}

/// Twitch + TikTok en même temps, avec les réglages en place : ça passe, ou pas ?
pub(crate) fn both_light(app: &AppPaths, preset_id: &str) -> destination::Light {
    destination::feasibility(Destination::Both, &facts(app, &detection(), preset_id)).0
}

#[derive(Serialize)]
pub struct EasyState {
    resolution: Resolution,
    upload_kbps: Option<u32>,
    vertical_installed: bool,
    /// Installation 1 clic possible (OBS ≥ 31 trouvé).
    vertical_installable: bool,
    /// Le test complet de la clé Twitch (débit) est disponible.
    upload_test: bool,
    obs_running: bool,
    /// Un « Préparer mon OBS » peut être annulé en 1 clic.
    can_rollback: bool,
}

/// État complet de l'assistant pour une destination (étapes 1 et 4).
#[tauri::command]
pub async fn easy_state(destination: String, preset_id: String) -> R<EasyState> {
    blocking(move || {
        let app = app()?;
        let det = detection();
        let f = facts(&app, &det, &preset_id);
        let res = destination::resolve(Destination::parse(&destination), &f);
        Ok(EasyState {
            upload_kbps: f.upload_kbps,
            vertical_installed: f.vertical_plugin,
            vertical_installable: det.obs.is_some() && f.obs_version.is_none_or(|v| v >= destination::VERTICAL_MIN_OBS),
            upload_test: relay::find_binary(&app, "ffmpeg.exe").is_some(),
            obs_running: !process::obs_pids().is_empty(),
            can_rollback: last_launch_snapshot(&app).is_some(),
            resolution: res,
        })
    })
    .await
}

// ── Clés de stream ──────────────────────────────────────────────────────────

/// Enregistre une clé (chiffrée). `server` : URL du serveur TikTok (TikTok LIVE Producer).
#[tauri::command]
pub async fn easy_set_key(platform: String, key: String, server: Option<String>) -> R<()> {
    blocking(move || {
        let app = app()?;
        let dir = secrets::dir(&app);
        std::fs::create_dir_all(&dir).map_err(e)?;
        match platform.as_str() {
            "twitch" => {
                destination::check_twitch_key(&key)?;
                secrets::store(&dir, TWITCH_KEY, key.trim()).map_err(e)?;
                crate::twitch::key_is_manual(&app);
                Ok(())
            }
            "tiktok" => {
                let server = server.unwrap_or_default();
                destination::check_tiktok(&server, &key)?;
                secrets::store(&dir, TIKTOK_SERVER, server.trim()).map_err(e)?;
                secrets::store(&dir, TIKTOK_KEY, key.trim()).map_err(e)
            }
            _ => Err("plateforme inconnue".into()),
        }
    })
    .await
}

#[tauri::command]
pub async fn easy_forget_key(platform: String) -> R<()> {
    blocking(move || {
        let app = app()?;
        let dir = secrets::dir(&app);
        let names: &[&str] = match platform.as_str() {
            "twitch" => {
                crate::twitch::key_is_manual(&app);
                &[TWITCH_KEY]
            }
            "tiktok" => &[TIKTOK_KEY, TIKTOK_SERVER],
            _ => return Err("plateforme inconnue".into()),
        };
        names.iter().try_for_each(|n| secrets::remove(&dir, n).map_err(e))
    })
    .await
}

#[derive(Serialize)]
pub struct KeyTest {
    ok: bool,
    message: String,
    upload_kbps: Option<u32>,
}

/// « Tester » : Twitch → test de débit officiel (`?bandwidthtest=true`, rien n'est diffusé, valide
/// aussi la clé) si ffmpeg est présent, sinon joignabilité du serveur ; TikTok → joignabilité du
/// serveur donné par TikTok (la clé n'est vérifiable qu'au lancement du live).
#[tauri::command]
pub async fn easy_test_key(platform: String) -> R<KeyTest> {
    blocking(move || {
        let app = app()?;
        let dir = secrets::dir(&app);
        match platform.as_str() {
            "twitch" => {
                let key = secrets::load(&dir, TWITCH_KEY).map_err(e)?.ok_or("Colle d'abord ta clé Twitch.")?;
                let reach = net::test_ingest(TWITCH_INGEST);
                let offline = || KeyTest { ok: false, message: "Twitch ne répond pas : vérifie ta connexion Internet, ta clé n'est pas en cause.".into(), upload_kbps: None };
                if reach.latency_ms.is_none() {
                    return Ok(offline());
                }
                if relay::find_binary(&app, "ffmpeg.exe").is_some() {
                    match relay::twitch_bandwidth_test_key(&app, TWITCH_INGEST, &key, 6000, 8) {
                        // Le test plafonne à 6 Mb/s : au plafond, on ne connaît pas la vraie limite.
                        Ok(m) if m.capped => {
                            return Ok(KeyTest { ok: true, message: format!("Clé Twitch valide · ta connexion tient au moins {:.1} Mb/s", m.kbps as f64 / 1000.0), upload_kbps: None })
                        }
                        Ok(relay::Measure { kbps, .. }) => {
                            let _ = crate::live::store_upload(&app, kbps);
                            return Ok(KeyTest { ok: true, message: format!("Clé Twitch valide · ta connexion envoie {:.1} Mb/s", kbps as f64 / 1000.0), upload_kbps: Some(kbps) });
                        }
                        // Internet coupé pendant le test : la clé n'y est pour rien.
                        Err(relay::TestError::Refused(_)) if net::test_ingest(TWITCH_INGEST).latency_ms.is_none() => return Ok(offline()),
                        Err(relay::TestError::Refused(_)) => {
                            return Ok(KeyTest { ok: false, message: "Twitch a refusé cette clé : recopie-la depuis ton tableau de bord Twitch.".into(), upload_kbps: None })
                        }
                        Err(relay::TestError::Network(_)) => return Ok(offline()),
                        Err(relay::TestError::Tool(_)) => {} // ffmpeg inutilisable : test simple
                    }
                }
                Ok(KeyTest { ok: true, message: "Serveurs Twitch joignables · clé enregistrée (vérifiée au premier live)".into(), upload_kbps: None })
            }
            "tiktok" => {
                let server = secrets::load(&dir, TIKTOK_SERVER).map_err(e)?.ok_or("Colle d'abord l'URL du serveur TikTok.")?;
                let t = net::test_ingest(&server);
                Ok(if t.latency_ms.is_some() {
                    KeyTest { ok: true, message: "Serveur TikTok joignable · clé enregistrée".into(), upload_kbps: None }
                } else {
                    KeyTest { ok: false, message: "Le serveur TikTok ne répond pas : recopie l'URL depuis TikTok LIVE Producer (elle change à chaque live).".into(), upload_kbps: None }
                })
            }
            _ => Err("plateforme inconnue".into()),
        }
    })
    .await
}

/// Débit d'envoi saisi à la main (résultat d'un speedtest), en Mb/s.
#[tauri::command]
pub async fn easy_set_upload(mbps: f64) -> R<()> {
    blocking(move || {
        if !(0.5..=10_000.0).contains(&mbps) {
            return Err("Indique ton débit d'envoi en Mb/s (ex. 20).".into());
        }
        // Même règle que le test automatique.
        crate::live::store_upload(&app()?, (mbps * 1000.0).round() as u32).map(|_| ())
    })
    .await
}

#[derive(Serialize, Default)]
pub struct KeysOutcome {
    /// `ok` | `missing` | `manual` | `studio` (TikTok LIVE Studio, sans clé) | message d'erreur humain
    twitch: Option<String>,
    tiktok: Option<String>,
}

/// Pousse les clés dans OBS une fois relancé. Refuse d'écrire si OBS n'est pas sur le profil créé par
/// LiveSetup : `SetStreamServiceSettings` modifie le profil **actif**, donc sinon celui de
/// l'utilisateur.
/// Twitch : service natif « Twitch » d'OBS. TikTok seul : serveur personnalisé. Twitch + TikTok :
/// Twitch sur la sortie principale, TikTok sur la sortie du dock vertical (requêtes du plugin).
/// `auto` : envoi déclenché par l'enregistrement d'une clé. Il s'abstient en multistream, où OBS
/// diffuse vers le relais et non vers la plateforme.
#[tauri::command]
pub async fn easy_apply_keys(destination: String, auto: Option<bool>) -> R<KeysOutcome> {
    blocking(move || {
        let app = app()?;
        if auto == Some(true) && MsConfig::load(&app).map_err(e)?.mode != livesetup_multistream::target::Mode::Off {
            return Err("La diffusion est gérée par le Mode Avancé (multistream) : change la clé là-bas aussi.".into());
        }
        let (_, o) = obs()?;
        let dest = Destination::parse(&destination);
        let dir = secrets::dir(&app);
        let wanted = load_auto_context(&app).map_err(e)?.ok_or("Prépare d'abord OBS : « Aide », puis « Préparer mon OBS ».")?.profile;
        let mut c = ws(&o)?;
        let lost = |_: WsError| "OBS ne répond pas encore : attends qu'il soit complètement ouvert, puis réessaie.".to_string();
        let current = c.current_profile(Instant::now() + Duration::from_secs(15)).map_err(lost)?;
        if current != wanted {
            return Err(format!("OBS n'est pas sur le profil créé par LiveSetup (« {wanted} ») : ta clé n'a pas été envoyée, pour ne pas modifier tes propres réglages."));
        }
        if c.is_streaming().map_err(lost)? {
            return Err("Tu es en direct : arrête le live avant de changer de plateforme.".into());
        }
        let mut out = KeysOutcome::default();
        let twitch = secrets::load(&dir, TWITCH_KEY).map_err(e)?;
        let tk = secrets::load(&dir, TIKTOK_KEY).map_err(e)?.zip(secrets::load(&dir, TIKTOK_SERVER).map_err(e)?);
        if matches!(dest, Destination::Twitch | Destination::Both) {
            out.twitch = Some(match &twitch {
                // VERIFY(OBS) 33.0.3 : service « Twitch » de rtmp-services, serveur « auto ».
                Some(k) => match c.set_stream_service("rtmp_common", json!({ "service": "Twitch", "server": "auto", "key": k })) {
                    Ok(()) => "ok".into(),
                    Err(_) => "OBS a refusé le réglage Twitch : colle ta clé dans OBS → Paramètres → Stream.".into(),
                },
                None => "missing".into(),
            });
        }
        let studio = UserConfig::load(&app.config_file()).unwrap_or_default().tiktok_studio;
        match (dest, &tk) {
            (Destination::Tiktok | Destination::Both, _) if studio => out.tiktok = Some("studio".into()),
            (Destination::Tiktok, Some((key, server))) => {
                out.tiktok = Some(match c.set_stream_service("rtmp_custom", json!({ "server": server, "key": key, "use_auth": false })) {
                    Ok(()) => "ok".into(),
                    Err(_) => "OBS a refusé le réglage TikTok : colle l'URL et la clé dans OBS → Paramètres → Stream (Personnalisé).".into(),
                });
            }
            (Destination::Both, Some((key, server))) => {
                // Requêtes du module lues dans son code source (1.6.9), sortie 0. Sans sortie, il les
                // ignore en répondant « oui » : `obs::vertical::ensure_output` en a préparé une avant
                // l'ouverture d'OBS. Échec → étape manuelle guidée (panneau Vertical → ⚙).
                let mut call = |t: &str, data| vertical::call(&mut c, t, data).is_ok_and(|r| r.is_some());
                let a = call("update_stream_server", json!({ "stream_server": server, "index": 0 }));
                let b = call("update_stream_key", json!({ "stream_key": key, "index": 0 }));
                out.tiktok = Some(if a && b { "ok".into() } else { "manual".into() });
            }
            (Destination::Tiktok | Destination::Both, None) => out.tiktok = Some("missing".into()),
            _ => {}
        }
        Ok(out)
    })
    .await
}

/// Copie de la clé TikTok pour l'étape manuelle du dock (action explicite de l'utilisateur). La page
/// ne la reçoit pas : voir `clipboard.rs`.
#[tauri::command]
pub async fn easy_copy_tiktok(window: tauri::WebviewWindow, part: String) -> R<()> {
    let owner = crate::clipboard::owner(&window)?;
    blocking(move || {
        let dir = secrets::dir(&app()?);
        let name = if part == "server" { TIKTOK_SERVER } else { TIKTOK_KEY };
        let value = secrets::load(&dir, name).map_err(e)?.ok_or("Aucune clé TikTok enregistrée.")?;
        crate::clipboard::copy_secret(owner, &value)
    })
    .await
}

// ── Retour arrière en 1 clic ────────────────────────────────────────────────

pub fn remember_launch(app: &AppPaths, snapshot_id: &str) {
    let _ = util::write_atomic(&app.state_dir.join(LAST_LAUNCH), json!({ "snapshot_id": snapshot_id, "utc": util::utc_iso(util::now_unix()) }).to_string().as_bytes());
}

fn last_launch_snapshot(app: &AppPaths) -> Option<String> {
    let store = SnapshotStore::new(app);
    let list = store.list();
    let remembered = std::fs::read(app.state_dir.join(LAST_LAUNCH)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()).and_then(|v| v["snapshot_id"].as_str().map(str::to_string));
    remembered
        .filter(|id| list.iter().any(|m| &m.id == id))
        .or_else(|| list.iter().find(|m| m.label.starts_with("avant injection") && !m.label.contains("-vertical")).map(|m| m.id.clone()))
}

/// Restaure OBS tel qu'il était avant le dernier « Préparer mon OBS » (fermeture propre d'abord).
/// L'état actuel est lui-même sauvegardé : l'opération est réversible depuis l'historique.
#[tauri::command]
pub async fn easy_rollback() -> R<String> {
    blocking(|| {
        let app = app()?;
        let id = last_launch_snapshot(&app).ok_or("Aucune configuration précédente à restaurer.")?;
        let pre = crate::restore_snapshot(&app, &id, true)?;
        let _ = std::fs::remove_file(app.state_dir.join(LAST_LAUNCH));
        Ok(pre)
    })
    .await
}

// ── Module vertical : installation guidée ───────────────────────────────────

#[derive(Serialize, Clone)]
struct Progress {
    phase: &'static str,
    pct: u8,
}

/// Installeur vérifié et **verrouillé** : tant que la poignée est ouverte, Windows refuse à tout autre
/// programme de le modifier, le remplacer ou le renommer. Le fichier exécuté en administrateur est donc
/// exactement celui dont l'empreinte vient d'être contrôlée.
fn open_verified(p: &std::path::Path, size: u64, sha256: &str) -> Option<std::fs::File> {
    use sha2::{Digest, Sha256};
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(1); // FILE_SHARE_READ
    }
    let mut f = o.open(p).ok()?;
    if f.metadata().ok()?.len() != size {
        return None;
    }
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).ok()?;
    (util::hex(&h.finalize()) == sha256).then_some(f)
}

/// Télécharge l'installeur officiel (curl.exe de Windows), vérifie taille + SHA-256, ferme OBS
/// proprement, lance l'installeur (Windows demande l'autorisation administrateur) et attend sa fin.
/// Renvoie `true` si le plugin est détecté ensuite.
#[tauri::command]
pub async fn easy_install_vertical(app_handle: tauri::AppHandle) -> R<bool> {
    blocking(move || {
        let app = app()?;
        let emit = |phase: &'static str, pct: u8| {
            let _ = app_handle.emit("easy-progress", Progress { phase, pct });
        };
        let dir = app.data_dir.join("downloads");
        std::fs::create_dir_all(&dir).map_err(e)?;
        let file = dir.join("vertical-canvas-windows-installer-1.6.9.exe");
        let valid = |p: &std::path::Path| open_verified(p, VERTICAL_SIZE, VERTICAL_SHA256);
        if valid(&file).is_none() {
            emit("download", 0);
            let part = dir.join("vertical-canvas.part");
            let _ = std::fs::remove_file(&part);
            let mut cmd = std::process::Command::new(external::system32("curl.exe"));
            cmd.args(["-L", "--fail", "--silent", "--proto", "=https", "--max-time", "300", "-o"]).arg(&part).arg(VERTICAL_URL);
            hide_window(&mut cmd);
            let mut child = cmd.spawn().map_err(|_| "Téléchargement impossible sur ce PC (curl absent).".to_string())?;
            loop {
                if let Some(st) = child.try_wait().map_err(e)? {
                    if !st.success() {
                        let _ = std::fs::remove_file(&part);
                        return Err("Téléchargement interrompu : vérifie ta connexion puis réessaie.".into());
                    }
                    break;
                }
                let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
                emit("download", ((got * 100 / VERTICAL_SIZE).min(99)) as u8);
                std::thread::sleep(Duration::from_millis(250));
            }
            if valid(&part).is_none() {
                let _ = std::fs::remove_file(&part);
                return Err("Le fichier téléchargé n'est pas l'installeur officiel attendu : installation annulée par sécurité.".into());
            }
            std::fs::rename(&part, &file).map_err(e)?;
        }
        emit("verified", 100);
        if !process::obs_pids().is_empty() {
            emit("closing", 100);
            if !process::close_obs(&obs()?.1, Duration::from_secs(25)).map_err(e)? {
                return Err("OBS n'a pas pu se fermer (live ou enregistrement en cours ?). Ferme-le puis réessaie.".into());
            }
        }
        emit("installer", 100);
        // Dossier neuf, à lui seul : un installeur charge d'abord les DLL posées à côté de lui.
        for d in std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|d| d.file_name().to_string_lossy().starts_with("installation-")) {
            let _ = std::fs::remove_dir_all(d.path()); // reste d'une installation interrompue
        }
        let run_dir = dir.join(format!("installation-{}", util::short_id()));
        std::fs::create_dir(&run_dir).map_err(e)?;
        let exe = run_dir.join(file.file_name().unwrap_or_default());
        std::fs::rename(&file, &exe).map_err(e)?;
        let done = match valid(&exe) {
            Some(_locked) => run_elevated_and_wait(&exe, Duration::from_secs(900)),
            None => Err("L'installeur a été modifié après son téléchargement : installation annulée par sécurité. Réessaie.".into()),
        };
        // Gardé pour un nouvel essai ; toujours revérifié avant usage.
        let _ = std::fs::rename(&exe, &file);
        let _ = std::fs::remove_dir(&run_dir);
        done?;
        DET.lock().map(|mut g| *g = None).ok();
        let (install, o) = obs()?;
        let found = plugins::detect(install.as_deref(), Some(&o));
        emit("done", 100);
        Ok(plugins::find(&found, PluginKind::VerticalDock).is_some())
    })
    .await
}

#[cfg(windows)]
pub(crate) fn hide_window(cmd: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}
#[cfg(not(windows))]
pub(crate) fn hide_window(_: &mut std::process::Command) {}

/// `ShellExecuteEx` (verbe « open ») : Windows affiche l'invite d'élévation déclarée par
/// l'installeur ; on attend la fin du processus.
#[cfg(windows)]
fn run_elevated_and_wait(exe: &std::path::Path, timeout: Duration) -> R<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::WaitForSingleObject;
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(exe.as_os_str());
    let verb = HSTRING::from("open");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|_| "Installation annulée (autorisation Windows refusée ?).".to_string())?;
    if info.hProcess.is_invalid() {
        return Ok(());
    }
    let r = unsafe { WaitForSingleObject(info.hProcess, timeout.as_millis() as u32) };
    unsafe {
        let _ = CloseHandle(info.hProcess);
    }
    if r != WAIT_OBJECT_0 {
        return Err("L'installeur est toujours ouvert : termine-le, puis clique sur « Vérifier ».".into());
    }
    Ok(())
}
#[cfg(not(windows))]
fn run_elevated_and_wait(_: &std::path::Path, _: Duration) -> R<()> {
    Err("installation disponible sous Windows uniquement".into())
}

/// Erreur technique d'une commande → (phrase courte, action de réparation).
#[tauri::command]
pub fn easy_explain(error: String) -> (String, Option<destination::Action>) {
    destination::humanize_error(&error)
}

/// Liens que la page peut ouvrir : elle donne un nom, jamais une adresse.
fn help_url(which: &str) -> Option<&'static str> {
    Some(match which {
        "twitch-key" => "https://dashboard.twitch.tv/settings/stream",
        "speedtest" => "https://www.speedtest.net/",
        "ffmpeg" => "https://ffmpeg.org/download.html",
        "obs" => "https://obsproject.com/download",
        // URL du serveur et clé de stream TikTok, renouvelées à chaque live.
        "tiktok-key" => TIKTOK_PRODUCER,
        "tiktok-studio" => livesetup_core::tiktok_studio::DOWNLOAD_URL,
        // Où trouver mon lien d'alertes / de chat (carte « Tes Alertes & Chatbox »).
        "se-overlays" => "https://streamelements.com/dashboard/overlays",
        "sl-alertbox" => "https://streamlabs.com/dashboard#/alertbox",
        "sl-chatbox" => "https://streamlabs.com/dashboard#/chatbox",
        // Mélangeur de volume de Windows 11 (sortie audio par application).
        "volume-mixer" => "ms-settings:apps-volume",
        // Bouton « Discord » du pied de page.
        "discord" => "https://discord.gg/p2cSqDW8uQ",
        // Description du look Girly.
        "agnesss28" => "https://www.twitch.tv/agnesss28",
        _ => return None,
    })
}

/// Ouvre un lien de la liste fermée dans le navigateur par défaut (jamais dans la fenêtre de l'app).
#[tauri::command]
pub fn easy_open_help(which: String) -> R<()> {
    external::open_url(help_url(&which).ok_or("lien inconnu")?).map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_links_are_a_closed_list() {
        assert_eq!(help_url("discord"), Some("https://discord.gg/p2cSqDW8uQ"));
        assert_eq!(help_url("tiktok-key"), Some("https://livecenter.tiktok.com/producer"));
        assert_eq!(help_url("agnesss28"), Some("https://www.twitch.tv/agnesss28"));
        for bad in ["", "https://pirate.example", "file:///C:/Windows/System32/calc.exe", "Discord"] {
            assert!(help_url(bad).is_none(), "{bad}");
        }
    }
}
