//! Streamdeck (scènes, micro, live, délai) et test de connexion.
//!
//! Streamdeck : l'interface interroge `live_state` chaque seconde tant que le panneau est ouvert.
//! Une seule connexion obs-websocket est gardée ouverte (pas de nouvelle authentification à chaque
//! relevé) ; elle est fermée dès qu'une requête échoue et rouverte au relevé suivant. OBS fermé :
//! aucune tentative réseau.
//!
//! Requêtes obs-websocket v5 utilisées (toutes ✅ dans le protocole publié) : GetSceneList,
//! GetCurrentProgramScene, SetCurrentProgramScene, GetSpecialInputs, GetInputMute, ToggleInputMute,
//! GetStreamStatus, GetStats, SetSceneItemEnabled (caméra : `livesetup_core::camera`), StartStream, StopStream, GetSceneCollectionList, GetProfileParameter,
//! SetProfileParameter (délai du stream : voir `livesetup_core::delay`), GetVirtualCamStatus,
//! CallVendorRequest (`status`, `start_streaming`, `stop_streaming` d'Aitum Vertical, lus dans son code
//! source : la diffusion verticale a son propre état).
//!
//! Test de connexion : envoi HTTPS de données aléatoires vers le point de mesure public de
//! Cloudflare (`speed.cloudflare.com/__up`, celui de speed.cloudflare.com), via le curl.exe de
//! Windows. Aucune donnée personnelle n'est envoyée ; rien n'est diffusé. Sonde de 1 Mo puis envoi
//! dimensionné pour ~4 s (2 à 12 Mo). 🔶 point de mesure non documenté officiellement : en cas
//! d'échec, l'interface propose la saisie manuelle (speedtest) comme avant.

use crate::{blocking, e, find_preset, R};
use livesetup_core::autobitrate::{self, Advice, Style};
use livesetup_core::config::UserConfig;
use livesetup_core::destination::{Destination, Light};
use livesetup_core::health::{self, Health};
use livesetup_core::hotkeys::{self, Action, Hotkeys};
use livesetup_core::ini::IniDoc;
use livesetup_core::inject::load_auto_context;
use livesetup_core::layout::Format;
use livesetup_core::obs::vertical;
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::preset::{Preset, Res};
use livesetup_core::{delay, detect, keywatch, process};
use livesetup_multistream::target::Config as MsConfig;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Conn {
    c: ObsClient,
    health: Health,
    last: Option<health::Report>,
    bytes: Option<(u64, Instant)>,
    kbps: Option<u32>,
}

static CONN: Mutex<Option<Conn>> = Mutex::new(None);

#[derive(Serialize, Default)]
pub struct HealthView {
    level: Option<health::Level>,
    cause: Option<health::Cause>,
    title: String,
    advice: String,
    detail: String,
}

/// Délai du stream : ce qui est réglé dans OBS et ce qui est vraiment en vigueur.
#[derive(Serialize)]
pub struct DelayView {
    steps: &'static [u32],
    /// Réglage du profil OBS actif (0 = désactivé).
    configured: u32,
    /// Délai avec lequel le live en cours a démarré (0 hors live).
    active: u32,
    /// Live en cours lancé avec un autre délai : le réglage attend le prochain lancement.
    pending: bool,
    restarting: bool,
    /// OBS ouvert mais pas pilotable : réglage affiché, non modifiable.
    locked: bool,
}

#[derive(Serialize)]
pub struct KeyRow {
    action: &'static str,
    name: &'static str,
    /// Touche affichée (« Num+ »), vide si l'action n'a pas de touche.
    key: String,
    /// Touche gênante : avertissement, jamais un refus.
    warning: Option<String>,
    /// Scène d'OBS visée, si elle est connue.
    scene: Option<String>,
}

fn key_rows(h: &Hotkeys) -> Vec<KeyRow> {
    let row = |a: Action| {
        let b = hotkeys::parse(h.get(a)).ok();
        KeyRow { action: a.key(), name: a.label(), key: b.map(|b| b.label()).unwrap_or_default(), warning: b.and_then(|b| hotkeys::warning(b, h.consume)), scene: None }
    };
    Action::ALL.into_iter().map(row).collect()
}

#[derive(Serialize, Default)]
pub struct LiveState {
    connected: bool,
    /// `obs_closed` | `ws_off` | `auth` | `unreachable`
    reason: Option<String>,
    /// La collection active est celle créée par LiveSetup.
    managed: bool,
    scenes: Vec<String>,
    current: String,
    /// Caméra affichée ? Absent s'il n'y en a pas dans les scènes de LiveSetup.
    webcam: Option<bool>,
    mic: Option<String>,
    mic_muted: bool,
    streaming: bool,
    reconnecting: bool,
    duration_ms: u64,
    kbps: Option<u32>,
    health: HealthView,
    /// Toujours présent, OBS fermé compris, sauf si OBS refuse l'accès aux réglages du profil.
    delay: Option<DelayView>,
    /// Twitch + TikTok : la sortie verticale (Aitum) diffuse-t-elle ? Absent si sans objet ou inconnu.
    vertical: Option<bool>,
    /// TikTok passe par TikTok LIVE Studio ; `camera` : l'image 9:16 y est-elle envoyée ?
    studio: bool,
    camera: bool,
    hotkeys: Hotkeys,
    /// Une ligne par raccourci, prête à afficher.
    hotkeys_view: Vec<KeyRow>,
    hotkeys_default: Hotkeys,
    /// action → état écrit par le daemon (voir `livesetup_core::keywatch::Signal::Status`).
    hotkeys_status: BTreeMap<String, String>,
    daemon_running: bool,
}

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

fn obs_paths() -> Option<ObsPaths> {
    let install = detect::obs_install::detect().map(|i| i.install_dir);
    ObsPaths::detect(install.as_deref()).ok()
}

/// Ouvre la connexion si besoin. Erreur = raison courte pour l'interface.
fn ensure(slot: &mut Option<Conn>) -> Result<(), &'static str> {
    if slot.is_some() {
        return Ok(());
    }
    if process::obs_pids().is_empty() {
        return Err("obs_closed");
    }
    let w = obs_paths().and_then(|o| o.websocket_config()).filter(|w| w.enabled).ok_or("ws_off")?;
    let pw = if w.auth_required { w.password.as_deref() } else { None };
    match ObsClient::connect(w.port, pw, Duration::from_secs(2)) {
        Ok(c) => {
            *slot = Some(Conn { c, health: Health::default(), last: None, bytes: None, kbps: None });
            watch();
            Ok(())
        }
        Err(WsError::Auth) => Err("auth"),
        Err(_) => Err("unreachable"),
    }
}

/// Lâche la connexion dès qu'OBS se ferme, même si rien ne l'utilise : sinon OBS reste bloqué en arrière-plan
/// (voir `ObsClient::alive`). Un seul fil, qui s'arrête avec la connexion.
fn watch() {
    static ON: AtomicBool = AtomicBool::new(false);
    if ON.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_millis(400));
        let mut g = CONN.lock().unwrap_or_else(|p| p.into_inner());
        if !g.as_mut().is_some_and(|c| c.c.alive()) {
            *g = None;
            // Sous le verrou : une connexion rouverte juste après relance bien un fil.
            ON.store(false, Ordering::SeqCst);
            return;
        }
    });
}

/// Exécute `f` sur la connexion ; la ferme si une requête échoue (OBS fermé entre-temps…).
fn with_conn<T>(f: impl FnOnce(&mut Conn) -> Result<T, WsError>) -> R<T> {
    let mut g = CONN.lock().unwrap_or_else(|p| p.into_inner());
    ensure(&mut g).map_err(|r| match r {
        "obs_closed" => "OBS n'est pas ouvert.".to_string(),
        "ws_off" => "OBS n'est pas encore pilotable : ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».".to_string(),
        "auth" => "OBS a refusé la connexion (mot de passe du pilotage changé ?) : ouvre LiveSetup, « Aide », puis « Préparer mon OBS ».".to_string(),
        _ => "OBS ne répond pas : attends qu'il soit complètement ouvert.".to_string(),
    })?;
    let conn = g.as_mut().expect("connexion ouverte");
    match f(conn) {
        Ok(v) => Ok(v),
        Err(err) => {
            if !matches!(err, WsError::Request { .. }) {
                *g = None;
            }
            Err(match err {
                WsError::Request { code: 501, .. } | WsError::Request { code: 500, .. } => "OBS est déjà dans cet état.".to_string(),
                WsError::Request { comment, .. } if !comment.is_empty() => format!("OBS a refusé : {comment}"),
                other => format!("OBS ne répond plus ({other})."),
            })
        }
    }
}

fn hotkeys_status(app: &AppPaths) -> BTreeMap<String, String> {
    std::fs::read(app.state_dir.join("hotkeys.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[tauri::command]
pub async fn live_state() -> R<LiveState> {
    blocking(|| {
        let app = app()?;
        let cfg = UserConfig::load(&app.config_file()).unwrap_or_default();
        let ac = load_auto_context(&app).ok().flatten();
        let mut st = LiveState {
            hotkeys: cfg.hotkeys.clone(),
            hotkeys_view: key_rows(&cfg.hotkeys),
            daemon_running: !process::daemon_pids().is_empty(),
            studio: cfg.tiktok_studio && cfg.destination() != Destination::Twitch,
            ..Default::default()
        };
        st.hotkeys_status = if st.daemon_running { hotkeys_status(&app) } else { BTreeMap::new() };
        let mut g = CONN.lock().unwrap_or_else(|p| p.into_inner());
        if let Err(r) = ensure(&mut g) {
            st.reason = Some(r.into());
            st.delay = Some(offline_delay(&app, &cfg, r != "obs_closed"));
            return Ok(st);
        }
        let conn = g.as_mut().expect("connexion ouverte");
        let res = (|| -> Result<(), WsError> {
            st.scenes = conn.c.scene_names()?;
            st.current = conn.c.current_program_scene()?;
            st.managed = ac.as_ref().map(|a| conn.c.current_collection().map(|c| c == a.collection)).transpose()?.unwrap_or(false);
            let pause = livesetup_core::live::resolve_pause(ac.as_ref().and_then(|a| a.pause_scene.as_deref()), &st.scenes);
            let known = ac.as_ref().map(|a| a.scenes.clone()).unwrap_or_default();
            for (row, a) in st.hotkeys_view.iter_mut().zip(Action::ALL) {
                row.scene = if a == Action::PauseScene { pause.clone() } else { livesetup_core::live::resolve_scene(a, &known, &st.scenes) };
            }
            if st.managed {
                st.webcam = livesetup_core::camera::visible(&mut conn.c)?;
            }
            st.mic = conn.c.mic_input()?;
            if let Some(m) = &st.mic {
                st.mic_muted = conn.c.input_muted(m)?;
            }
            let configured = match delay::read(&mut conn.c) {
                Ok(v) => Some(v),
                Err(WsError::Request { .. }) => None,
                Err(err) => return Err(err),
            };
            let s = conn.c.stream_status()?;
            st.streaming = s["outputActive"].as_bool().unwrap_or(false);
            st.reconnecting = s["outputReconnecting"].as_bool().unwrap_or(false);
            st.duration_ms = s["outputDuration"].as_u64().unwrap_or(0);
            let pinned = current_pin(&app, st.streaming, st.duration_ms);
            st.delay = configured.map(|configured| {
                let (active, pending) = delay::active(configured, pinned, st.streaming);
                DelayView { steps: delay::STEPS, configured, active, pending, restarting: RESTARTING.load(Ordering::Relaxed), locked: false }
            });
            if st.managed && st.studio {
                st.camera = crate::tiktok::camera_on(&mut conn.c, cfg.destination())?;
            } else if st.managed && cfg.destination() == Destination::Both {
                st.vertical = vertical::call(&mut conn.c, "status", serde_json::json!({}))?.and_then(|v| v["streaming"].as_bool());
            }
            if st.streaming {
                let now = Instant::now();
                let bytes = s["outputBytes"].as_u64().unwrap_or(0);
                if let Some((b0, t0)) = conn.bytes {
                    let dt = now.duration_since(t0).as_secs_f64();
                    if bytes >= b0 && dt >= 0.5 {
                        conn.kbps = Some(((bytes - b0) as f64 * 8.0 / 1000.0 / dt).round() as u32);
                    }
                }
                conn.bytes = Some((bytes, now));
                let stats = conn.c.stats()?;
                if let Some(r) = conn.health.update(health::Sample::from_json(&s, &stats)) {
                    conn.last = Some(r);
                }
            } else {
                conn.health.reset();
                conn.last = None;
                conn.bytes = None;
                conn.kbps = None;
            }
            st.kbps = conn.kbps;
            Ok(())
        })();
        if let Err(err) = res {
            *g = None;
            let delay = Some(offline_delay(&app, &cfg, true));
            st = LiveState { reason: Some("unreachable".into()), delay, hotkeys: st.hotkeys, hotkeys_view: st.hotkeys_view, hotkeys_status: st.hotkeys_status, daemon_running: st.daemon_running, studio: st.studio, ..Default::default() };
            let _ = err; // détail technique inutile pour un débutant : « OBS ne répond pas ».
            return Ok(st);
        }
        st.connected = true;
        st.health = match (&conn.last, st.streaming) {
            (Some(r), true) => {
                let (title, advice) = r.human();
                HealthView { level: Some(r.level), cause: Some(r.cause()), title: title.into(), advice: advice.into(), detail: r.summary() }
            }
            (None, true) => HealthView { title: "Analyse en cours…".into(), ..Default::default() },
            _ => HealthView { title: "Hors ligne".into(), advice: "La santé du stream s'affiche dès que tu es en direct.".into(), ..Default::default() },
        };
        Ok(st)
    })
    .await
}

#[tauri::command]
pub async fn live_scene(name: String) -> R<()> {
    blocking(move || with_conn(|c| c.c.set_program_scene(&name))).await
}

/// Coupe / rétablit le micro global (`mic1`). Renvoie `true` si coupé.
#[tauri::command]
pub async fn live_toggle_mute() -> R<bool> {
    blocking(|| {
        let muted = with_conn(|c| match c.c.mic_input()? {
            Some(m) => c.c.toggle_mute(&m),
            None => Err(WsError::Request { request_type: "GetSpecialInputs".into(), code: 0, comment: "aucun micro global dans OBS".into() }),
        })?;
        // Overlays (statut micro du cadre webcam Black and White) : tout de suite, sans attendre le
        // relevé du daemon (3 s). Même id sur les deux chemins → une seule prise en compte.
        if let Ok(app) = app() {
            let mut conn = CONN.lock().ok();
            let client = conn.as_mut().and_then(|g| g.as_mut()).map(|c| &mut c.c);
            let _ = livesetup_core::bus::dispatch(&app, client, "setState", serde_json::json!([{ "mic": !muted }]));
        }
        Ok(muted)
    })
    .await
}

/// Coupe / rétablit la caméra et son cadre, dans toutes les scènes, TikTok compris. Renvoie `true` si
/// elle est affichée ensuite.
#[tauri::command]
pub async fn live_camera() -> R<bool> {
    blocking(|| {
        let app = app()?;
        let ours = load_auto_context(&app).ok().flatten().map(|a| a.collection);
        with_conn(|c| {
            // Seulement les scènes de LiveSetup, comme la touche du daemon.
            if ours.is_none() || ours != Some(c.c.current_collection()?) {
                return Err(WsError::Request { request_type: "Caméra".into(), code: 0, comment: "ouvre d'abord la collection LiveSetup dans OBS".into() });
            }
            livesetup_core::camera::toggle(&app, &mut c.c)
        })
    })
    .await
}

/// Démarre (`true`) ou arrête (`false`) le live dans OBS, TikTok compris quand il passe par le module
/// vertical. La confirmation d'arrêt est demandée par l'interface avant l'appel. `Ok(false)` : Twitch a
/// suivi, pas TikTok.
#[tauri::command]
pub async fn live_stream(start: bool) -> R<bool> {
    blocking(move || {
        let cfg = UserConfig::load(&app()?.config_file()).unwrap_or_default();
        with_conn(|c| {
            if !start {
                return c.c.stop_stream();
            }
            let camera = cfg.destination() == Destination::Both && crate::tiktok::pause_camera(&mut c.c)?;
            c.c.start_stream()?;
            if camera {
                // OBS lit ses réglages dès l'appel ; ce délai laisse la sortie se créer avant la caméra.
                std::thread::sleep(Duration::from_millis(1500));
                crate::tiktok::start_vertical_camera(&mut c.c)?;
            }
            Ok(())
        })?;
        if cfg.destination() != Destination::Both || cfg.tiktok_studio {
            return Ok(true);
        }
        Ok(vertical_stream(start).unwrap_or(false))
    })
    .await
}

fn vertical_stream(start: bool) -> R<bool> {
    crate::tiktok::stream(|r| with_conn(|c| vertical::call(&mut c.c, r, serde_json::json!({}))), start)
}

/// TikTok seul (module vertical), sans toucher à Twitch : bouton « Relancer TikTok ».
#[tauri::command]
pub async fn live_vertical(start: bool) -> R<bool> {
    blocking(move || vertical_stream(start)).await
}

// ── Délai du stream (anti stream-hack) ─────────────────────────────────────────

/// Redémarrage du flux en cours (un seul à la fois).
static RESTARTING: AtomicBool = AtomicBool::new(false);

/// Souvenir du délai en vigueur, effacé dès que le live qu'il décrit est terminé.
fn current_pin(app: &AppPaths, streaming: bool, duration_ms: u64) -> Option<delay::Pinned> {
    let p = delay::load(app)?;
    if delay::still_valid(p, streaming, duration_ms, livesetup_core::util::now_unix()) {
        return Some(p);
    }
    delay::store(app, None);
    None
}

/// `basic.ini` du profil créé par LiveSetup (celui qu'OBS ouvrira), jamais celui d'un autre profil.
fn our_profile(app: &AppPaths) -> Option<PathBuf> {
    let ac = load_auto_context(app).ok().flatten()?;
    let owned = livesetup_core::inject::OwnedRegistry::load(app);
    let o = obs_paths()?;
    let (dir, _) = o.list_profiles().into_iter().find(|(dir, name)| name.as_deref() == Some(ac.profile.as_str()) && owned.profile_dirs.contains(dir))?;
    Some(o.profiles_dir.join(dir).join("basic.ini"))
}

/// Délai affiché sans connexion à OBS : celui du profil préparé, sinon celui de LiveSetup.
fn offline_delay(app: &AppPaths, cfg: &UserConfig, locked: bool) -> DelayView {
    let configured = our_profile(app).and_then(|p| delay::read_profile(&p)).unwrap_or(cfg.stream_delay_sec);
    DelayView { steps: delay::STEPS, configured, active: 0, pending: false, restarting: false, locked }
}

fn set_delay_offline(app: &AppPaths, sec: u32) -> R<()> {
    // Même verrou que « Préparer mon OBS » : jamais deux écritures à la fois.
    let _lock = livesetup_core::backup::OpLock::acquire(app).map_err(e)?;
    if !process::obs_pids().is_empty() {
        return Err("OBS vient de s'ouvrir : réessaie dans quelques secondes.".into());
    }
    match our_profile(app) {
        Some(p) => delay::write_profile(&p, sec).map_err(e),
        None => Ok(()), // OBS pas encore préparé : écrit par « Préparer mon OBS »
    }
}

/// Règle le délai (0 = désactivé) dans le profil OBS et dans la configuration de LiveSetup. OBS
/// fermé : dans le profil créé par LiveSetup. Pendant un live, OBS ne l'applique qu'au lancement
/// suivant : le délai en vigueur est retenu.
#[tauri::command]
pub async fn live_set_delay(sec: u32) -> R<u32> {
    blocking(move || {
        if !delay::STEPS.contains(&sec) {
            return Err("Délai non proposé.".into());
        }
        if RESTARTING.load(Ordering::Relaxed) {
            return Err("Le flux redémarre : change le délai juste après.".into());
        }
        let app = app()?;
        let saved = if process::obs_pids().is_empty() {
            *CONN.lock().unwrap_or_else(|p| p.into_inner()) = None;
            set_delay_offline(&app, sec).map(|_| sec)
        } else {
            with_conn(|c| {
            let s = c.c.stream_status()?;
            let streaming = s["outputActive"].as_bool().unwrap_or(false);
            let before = delay::read(&mut c.c)?;
            // Retenu avant l'écriture : si elle échoue à moitié, rien n'est annoncé à tort.
            if streaming && before != sec {
                let pin = current_pin(&app, true, s["outputDuration"].as_u64().unwrap_or(0));
                delay::store(&app, Some(delay::pin(pin, before, livesetup_core::util::now_unix())));
            }
            delay::write(&mut c.c, sec)
            })
        }?;
        if saved != sec {
            return Err(format!("OBS a gardé {saved} s : réglage non modifié."));
        }
        let path = app.config_file();
        let mut cfg = UserConfig::load(&path).map_err(e)?;
        cfg.stream_delay_sec = sec;
        cfg.save(&path).map_err(e)?;
        Ok(sec)
    })
    .await
}

/// Coupe puis relance le flux pour appliquer le délai réglé. La confirmation est demandée par
/// l'interface. OBS envoie d'abord ce qui attend dans l'ancien délai : l'arrêt peut durer autant.
#[tauri::command]
pub async fn live_restart_stream() -> R<()> {
    blocking(|| {
        if RESTARTING.swap(true, Ordering::SeqCst) {
            return Err("Le flux redémarre déjà.".into());
        }
        let res = restart_stream();
        RESTARTING.store(false, Ordering::SeqCst);
        res
    })
    .await
}

fn restart_stream() -> R<()> {
    let app = app()?;
    if !with_conn(|c| c.c.is_streaming())? {
        return Err("Aucun live en cours : le délai s'appliquera au prochain lancement.".into());
    }
    with_conn(|c| c.c.stop_stream())?;
    let limit = Instant::now() + Duration::from_secs(delay::MAX_SEC as u64 + 20);
    while with_conn(|c| c.c.is_streaming())? {
        if Instant::now() > limit {
            return Err("OBS n'a pas fini d'arrêter le flux : relance le live toi-même dès qu'il est arrêté.".into());
        }
        std::thread::sleep(Duration::from_millis(400));
    }
    delay::store(&app, None);
    std::thread::sleep(Duration::from_millis(800)); // la plateforme ferme l'ancienne session
    with_conn(|c| c.c.start_stream()).map_err(|m| format!("Le live est arrêté mais n'a pas pu repartir ({m}) : clique sur « Démarrer le live »."))
}

/// Enregistre les raccourcis et les fait prendre en compte par le daemon (redémarré s'il tourne).
#[tauri::command]
pub async fn live_set_hotkeys(hotkeys: Hotkeys) -> R<Hotkeys> {
    blocking(move || {
        let h = hotkeys.validated()?;
        let app = app()?;
        let path = app.config_file();
        let mut cfg = UserConfig::load(&path).map_err(e)?;
        cfg.hotkeys = h.clone();
        cfg.save(&path).map_err(e)?;
        restart_daemon_if_running();
        Ok(h)
    })
    .await
}

/// Touche captée pour une action.
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum KeyCapture {
    Key {
        /// Texte à enregistrer.
        text: String,
        label: String,
        /// Action qui utilise déjà cette touche : (identifiant, nom).
        conflict: Option<(&'static str, &'static str)>,
    },
    Cancelled,
    TimedOut,
}

/// Argument qui fait de LiveSetup.exe le processus de capture, sans fenêtre.
pub const CAPTURE_ARG: &str = "--capture-touche";

/// Entrée du processus de capture en cours. La fermer annule la capture.
static CAPTURE: Mutex<Option<ChildStdin>> = Mutex::new(None);

/// Capture dans un autre processus : au premier plan, celui-ci ne recevrait pas les touches ordinaires
/// (voir `livesetup_core::keywatch`).
fn capture_key() -> R<keywatch::Captured> {
    use std::os::windows::process::CommandExt;
    let mut cmd = Command::new(std::env::current_exe().map_err(e)?);
    cmd.arg(CAPTURE_ARG).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let child = {
        let mut slot = CAPTURE.lock().unwrap_or_else(|p| p.into_inner());
        let mut child = cmd.spawn().map_err(e)?;
        *slot = child.stdin.take(); // une capture précédente s'arrête
        child
    };
    let out = child.wait_with_output().map_err(e)?;
    keywatch::Captured::from_line(&String::from_utf8_lossy(&out.stdout)).ok_or_else(|| {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if why.is_empty() { "écoute du clavier interrompue : réessaie".into() } else { why }
    })
}

/// « Appuie sur une touche… » : clavier, souris et touches macro en même temps. La touche n'atteint ni
/// la page, ni le jeu, ni le daemon. Rien n'est enregistré ici : la page confirme d'abord un doublon.
#[tauri::command]
pub async fn live_capture_key(action: String) -> R<KeyCapture> {
    blocking(move || {
        let a = Action::from_key(&action).ok_or("action inconnue")?;
        Ok(match capture_key()? {
            keywatch::Captured::Key(b) => {
                let current = UserConfig::load(&app()?.config_file()).map_err(e)?.hotkeys;
                KeyCapture::Key { text: b.text(), label: b.label(), conflict: current.conflict(a, b).map(|o| (o.key(), o.label())) }
            }
            keywatch::Captured::Cancelled => KeyCapture::Cancelled,
            keywatch::Captured::TimedOut => KeyCapture::TimedOut,
        })
    })
    .await
}

/// Arrête l'attente d'une touche (fenêtre quittée, panneau fermé, clic ailleurs).
#[tauri::command]
pub fn live_capture_cancel() {
    CAPTURE.lock().unwrap_or_else(|p| p.into_inner()).take();
}

/// Clavier Corsair à touches G branché ? `None`, sinon « iCUE est-il lancé ? » : l'aide affichée si une
/// touche G ne donne rien en dépend.
#[tauri::command]
pub async fn live_key_help() -> R<Option<bool>> {
    blocking(|| Ok(keywatch::corsair_keyboard().then(|| !process::find_pids("iCUE.exe").is_empty()))).await
}

fn daemon_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().map(|p| p.with_file_name(process::DAEMON_EXE)).filter(|p| p.exists())
}

/// Le daemon lit les raccourcis à son démarrage : on le relance (son état est écrit
/// atomiquement, l'arrêt est sans risque ; c'est déjà ce que fait le bouton « Scènes auto »).
fn restart_daemon_if_running() {
    if process::daemon_pids().is_empty() {
        return;
    }
    process::stop_daemon();
    for _ in 0..20 {
        if process::daemon_pids().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Some(exe) = daemon_exe() {
        let _ = process::spawn_detached(&exe);
    }
    std::thread::sleep(Duration::from_millis(400));
}

// ── Test de connexion (Auto-Bitrate) ───────────────────────────────────────────

const UPLOAD_URL: &str = "https://speed.cloudflare.com/__up";

/// Un envoi : (débit en kb/s, interrompu par le délai maximum ?).
fn upload_once(file: &std::path::Path, max_s: u32) -> R<(u32, bool)> {
    let mut cmd = std::process::Command::new(livesetup_core::external::system32("curl.exe"));
    cmd.args(["-s", "-o", "NUL", "--proto", "=https", "--max-time", &max_s.to_string(), "-H", "Content-Type: application/octet-stream", "--data-binary"])
        .arg(format!("@{}", file.display()))
        .args(["-w", "%{size_upload} %{time_pretransfer} %{time_total} %{http_code}", UPLOAD_URL]);
    crate::easy::hide_window(&mut cmd);
    let out = cmd.output().map_err(|_| "Test impossible sur ce PC (curl absent).".to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let measured = autobitrate::parse_curl(&text).and_then(|(bytes, secs, code)| Some((autobitrate::kbps(bytes, secs), autobitrate::usable(bytes, secs, code)?)));
    match measured {
        Some(m) => Ok(m),
        None => Err("Le serveur de mesure ne répond pas : vérifie ta connexion, ou indique ton débit à la main (speedtest).".into()),
    }
}

/// Verdict « Twitch + TikTok en même temps », pour une carte graphique et une connexion connues.
#[derive(Serialize)]
pub struct BothVerdict {
    light: Light,
    text: &'static str,
}

#[derive(Serialize)]
pub struct Connection {
    #[serde(flatten)]
    advice: Advice,
    both: BothVerdict,
}

#[derive(Serialize)]
pub struct UploadTest {
    #[serde(flatten)]
    conn: Connection,
    /// Déjà écrit dans le profil OBS de LiveSetup (sinon : au prochain « Préparer mon OBS »).
    applied: bool,
    seconds: f64,
}

/// Le style choisi, tel que l'injection le verra sur ce PC.
fn style(app: &AppPaths, cfg: &UserConfig, preset_id: &str) -> R<Style> {
    let preset = find_preset(app, preset_id.trim_end_matches("-vertical"))?;
    let det = crate::easy::detection();
    let p = adapted(&preset, cfg, Format::parse(&cfg.format));
    let output = output_of(&p, det.primary_display().map(|d| (d.width, d.height)));
    let hw = p.output.encoders.iter().find(|x| det.encoders.contains(x)).is_some_and(|x| x != "x264");
    Ok(autobitrate::style_of(&p, output, hw))
}

fn adapted(preset: &Preset, cfg: &UserConfig, fmt: Format) -> Preset {
    let theme = livesetup_core::overlay::canonical_theme(&cfg.branding.theme).unwrap_or(livesetup_core::overlay::THEMES[0].id);
    livesetup_core::layout::adapt(preset, fmt, theme)
}

fn output_of(p: &Preset, screen: Option<(u32, u32)>) -> (u32, u32) {
    match p.video.output {
        Res::Size([w, h]) => (w, h),
        _ => screen.unwrap_or((1920, 1080)),
    }
}

fn connection(app: &AppPaths, cfg: &UserConfig, preset_id: &str, upload: u32) -> R<Connection> {
    let light = crate::easy::both_light(app, preset_id);
    let text = match light {
        Light::Green => "Twitch + TikTok ensemble : ça passe.",
        Light::Orange => "Twitch + TikTok ensemble : possible, avec peu de marge.",
        Light::Red => "Twitch + TikTok ensemble : trop juste, garde une seule plateforme.",
    };
    Ok(Connection { advice: autobitrate::recommend(upload, &style(app, cfg, preset_id)?), both: BothVerdict { light, text } })
}

/// Enregistre un débit d'envoi (mesuré ou saisi) et la qualité qui va avec. Renvoie `true` si le
/// profil OBS de LiveSetup a pu être réglé tout de suite.
pub(crate) fn store_upload(app: &AppPaths, upload: u32) -> R<bool> {
    let path = app.config_file();
    let mut cfg = UserConfig::load(&path).map_err(e)?;
    cfg.bitrate_kbps = autobitrate::supported(upload, 160);
    cfg.auto_quality = true;
    cfg.save(&path).map_err(e)?;
    if let Ok(mut c) = MsConfig::load(app) {
        c.upload_kbps = Some(upload);
        let _ = c.save(app);
    }
    Ok(tune_profile(app, &cfg).unwrap_or(false))
}

/// OBS fermé : règle le profil déjà créé par LiveSetup. OBS ouvert (il réécrit son profil en se
/// fermant), pas encore de profil ou opération en cours : rien n'est touché, « Préparer mon OBS »
/// l'écrira.
fn tune_profile(app: &AppPaths, cfg: &UserConfig) -> R<bool> {
    let _lock = livesetup_core::backup::OpLock::acquire(app).map_err(e)?;
    if !process::obs_pids().is_empty() {
        return Ok(false);
    }
    let Some(ini) = our_profile(app) else { return Ok(false) };
    let marker: serde_json::Value = serde_json::from_slice(&std::fs::read(ini.with_file_name(livesetup_core::inject::MARKER_FILE)).map_err(e)?).map_err(e)?;
    let id = marker["preset_id"].as_str().unwrap_or_default();
    let doc = IniDoc::parse(&livesetup_core::util::read_text_lossy(&ini).map_err(e)?);
    let num = |k: &str| doc.get("Video", k).and_then(|v| v.parse::<u32>().ok());
    let canvas = num("BaseCX").zip(num("BaseCY"));
    let base = id.trim_end_matches("-vertical");
    let fmt = if base == id { Format::Horizontal } else { Format::Vertical };
    let p = adapted(&find_preset(app, base)?, cfg, fmt);
    let output = output_of(&p, canvas);
    let hw = doc.get("SimpleOutput", "StreamEncoder").is_some_and(|x| x != "x264");
    autobitrate::write_profile(&ini, &autobitrate::video(&autobitrate::style_of(&p, output, hw), output, cfg)).map_err(e)?;
    Ok(true)
}

/// Mesure l'envoi (~3-5 s, hors de l'interface), conseille une qualité, l'enregistre et la règle dans
/// le profil OBS. Refusé en plein live : l'envoi de mesure prendrait la place du stream.
#[tauri::command]
pub async fn easy_upload_test(preset_id: String) -> R<UploadTest> {
    blocking(move || {
        let app = app()?;
        if !process::obs_pids().is_empty() && with_conn(|c| Ok(c.c.stream_status()?["outputActive"] == true)).unwrap_or(false) {
            return Err("Tu es en direct : le test ralentirait ton live. Refais-le une fois le live terminé.".into());
        }
        let started = Instant::now();
        let dir = std::env::temp_dir().join(format!("livesetup-up-{}", livesetup_core::util::short_id()));
        std::fs::create_dir_all(&dir).map_err(e)?;
        let file = dir.join("noise.bin");
        let result = (|| -> R<u32> {
            std::fs::write(&file, autobitrate::noise(autobitrate::PROBE_BYTES as usize, livesetup_core::util::now_unix())).map_err(e)?;
            let (probe, slow) = upload_once(&file, 4)?;
            if slow {
                return Ok(probe); // 1 Mo n'est pas passé en 4 s : la mesure est déjà faite
            }
            let size = autobitrate::main_size(probe);
            std::fs::write(&file, autobitrate::noise(size as usize, livesetup_core::util::now_unix() ^ 0x5eed)).map_err(e)?;
            // Envoi principal refusé (limite du serveur de mesure) : la sonde suffit.
            Ok(upload_once(&file, 6).map(|m| m.0).unwrap_or(probe))
        })();
        let _ = std::fs::remove_dir_all(&dir);
        let upload = result?;

        let applied = store_upload(&app, upload)?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        Ok(UploadTest { conn: connection(&app, &cfg, &preset_id, upload)?, applied, seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0 })
    })
    .await
}

/// Dernier résultat connu (sans nouvelle mesure) pour l'affichage à l'étape « Vérification ».
#[tauri::command]
pub async fn easy_upload_known(preset_id: String) -> R<Option<Connection>> {
    blocking(move || {
        let app = app()?;
        let Some(upload) = MsConfig::load(&app).ok().and_then(|c| c.upload_kbps) else { return Ok(None) };
        let cfg = UserConfig::load(&app.config_file()).unwrap_or_default();
        Ok(connection(&app, &cfg, &preset_id, upload).ok())
    })
    .await
}
