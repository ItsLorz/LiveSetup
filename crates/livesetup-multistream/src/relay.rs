//! Superviseur du relais local (`livesetup-relay run`) : cycle de vie de MediaMTX et d'un
//! ffmpeg `-c copy` par cible, reconnexion automatique, métriques par cible.
//!
//! Cycle :
//! 1. `mediamtx.yml` régénéré (sans clé, mot de passe d'API neuf) dans `state/relay/`, MediaMTX lancé ;
//! 2. toutes les 2 s : `GET /v3/paths/list` → le flux `livesetup/main` (ou `vertical`) est-il prêt ?
//!    (VERIFY(MediaMTX) : champ `ready` des éléments de `items`) ;
//! 3. flux prêt → un ffmpeg par cible active ; flux perdu → ffmpeg arrêtés ;
//! 4. ffmpeg terminé → nouvelle tentative avec backoff 2 → 60 s, remis à zéro après 60 s en
//!    direct ; 3 échecs « rapides » consécutifs (< 8 s) → `suspect_key`, 6 → `Failed` (on
//!    cesse de marteler la plateforme). Une panne réseau ([`is_network_error`]) ne compte jamais
//!    comme un refus de clé. Plus aucune donnée envoyée pendant 20 s → ffmpeg est relancé. Le flux
//!    d'OBS s'arrête → compteurs remis à zéro pour le live suivant ;
//! 5. `state/relay.stop` présent → arrêt propre. Tous les processus enfants sont dans un Job
//!    Windows « kill on close » : ils meurent avec le superviseur, même s'il plante.
//!
//! Coût : le superviseur dort entre deux tours (1 s) ; ffmpeg `-c copy` ne décode rien.
//!
//! Limite connue : ffmpeg reçoit l'adresse de publication, clé comprise, en argument. Un programme de
//! la **même session Windows** (ou un administrateur) peut donc la lire pendant le live, comme il
//! peut déjà déchiffrer le coffre DPAPI. Elle n'est jamais journalisée.

use crate::net;
use crate::status::{RelayStatus, TargetState, TargetStatus};
use crate::target::{self, Config, Feed, Mode, RelayHost, Target};
use livesetup_core::paths::AppPaths;
use livesetup_core::util;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const BACKOFF_S: [u64; 6] = [2, 4, 8, 15, 30, 60];
pub const QUICK_FAIL: Duration = Duration::from_secs(8);
pub const STABLE: Duration = Duration::from_secs(60);
/// Sans octet envoyé pendant ce temps, la connexion est considérée comme morte (coupure réseau que
/// TCP n'a pas encore signalée).
pub const STALL: Duration = Duration::from_secs(20);
/// Relevés de l'API MediaMTX manqués (2 s chacun) avant de croire le flux d'OBS perdu.
const API_MISSES: u32 = 3;

/// `mediamtx.exe` / `ffmpeg.exe` : `%APPDATA%\LiveSetup\bin`, à côté de l'exécutable, puis PATH.
pub fn find_binary(app: &AppPaths, exe: &str) -> Option<PathBuf> {
    let mut dirs = vec![app.data_dir.join("bin")];
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(d);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    first_binary(dirs, exe)
}

/// Entrées relatives ou vides du PATH ignorées : elles désignent le dossier courant, où un programme
/// déposé par un tiers pourrait porter le nom de l'outil.
fn first_binary(dirs: Vec<PathBuf>, exe: &str) -> Option<PathBuf> {
    dirs.into_iter().filter(|d| d.is_absolute()).map(|d| d.join(exe)).find(|p| p.is_file())
}

// ── Backoff / état d'une cible (logique pure, testée) ───────────────────────────

#[derive(Debug, Clone, Default)]
pub struct Backoff {
    pub attempt: usize,
    pub quick_fails: u32,
}

impl Backoff {
    /// Appelé quand ffmpeg s'arrête après `ran` de fonctionnement. `network` : panne réseau connue,
    /// qui ne dit rien de la clé. Renvoie le délai avant la prochaine tentative, ou `None` s'il faut
    /// abandonner (clé très probablement refusée).
    pub fn on_exit(&mut self, ran: Duration, network: bool) -> Option<Duration> {
        if ran >= STABLE {
            self.attempt = 0;
            self.quick_fails = 0;
        } else if network {
            // ni refus, ni réussite : le compteur ne bouge pas
        } else if ran < QUICK_FAIL {
            self.quick_fails += 1;
        } else {
            self.quick_fails = 0;
        }
        if self.quick_fails >= 6 {
            return None;
        }
        let d = BACKOFF_S[self.attempt.min(BACKOFF_S.len() - 1)];
        self.attempt += 1;
        Some(Duration::from_secs(d))
    }
    pub fn suspect_key(&self) -> bool {
        self.quick_fails >= 3
    }
}

/// Lignes `clé=valeur` de `-progress pipe:1` (✅ format documenté de ffmpeg).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub bitrate_kbps: Option<u32>,
    pub speed: Option<f32>,
    pub total_size: Option<u64>,
}

pub fn parse_progress_line(p: &mut Progress, line: &str) {
    let Some((k, v)) = line.split_once('=') else { return };
    let v = v.trim();
    match k.trim() {
        "bitrate" => p.bitrate_kbps = v.trim_end_matches("kbits/s").trim().parse::<f64>().ok().map(|b| b.round() as u32),
        "speed" => p.speed = v.trim_end_matches('x').trim().parse().ok(),
        "total_size" => p.total_size = v.parse().ok(),
        _ => {}
    }
}

/// Message d'ffmpeg qui décrit une panne réseau (DNS, délai, hôte injoignable) et non un refus de la
/// plateforme. Codes : errno de Windows tels qu'ffmpeg les affiche (`Error number -138`) et Winsock.
pub fn is_network_error(msg: &str) -> bool {
    let m = msg.to_ascii_lowercase();
    [
        "resolve hostname", "timed out", "timeout", "unreachable", "connection refused", "no route", "network is down",
        "number -138", "number -118", "number -110", "number -107", "-10050", "-10051", "-10060", "-10061", "-10065", "-11001",
    ]
    .iter()
    .any(|n| m.contains(n))
}

/// ffmpeg : relaie sans réencoder la source locale vers `url`. SRT transporte du MPEG-TS, RTMP du FLV.
pub fn ffmpeg_args(source: &str, url: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-loglevel", "error", "-stats_period", "2", "-progress", "pipe:1", "-rw_timeout", "10000000", "-i"].iter().map(|s| s.to_string()).collect();
    a.push(source.into());
    a.extend(["-map", "0", "-c", "copy"].iter().map(|s| s.to_string()));
    let format: &[&str] = if url.starts_with("srt://") { &["-f", "mpegts"] } else { &["-f", "flv", "-flvflags", "no_duration_filesize"] };
    a.extend(format.iter().map(|s| s.to_string()));
    // Délai d'écriture en sortie ; la surveillance [`STALL`] prend le relais si le protocole l'ignore.
    a.extend(["-rw_timeout".to_string(), "10000000".to_string()]);
    a.push(url.into());
    a
}

/// Éléments prêts de `GET /v3/paths/list`.
pub fn ready_paths(body: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    v["items"].as_array().map(|a| a.iter().filter(|i| i["ready"].as_bool() == Some(true)).filter_map(|i| i["name"].as_str().map(String::from)).collect()).unwrap_or_default()
}

// ── Job Windows « kill on close » ───────────────────────────────────────────────

#[cfg(windows)]
pub struct Job(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Job {
    pub fn new() -> Option<Job> {
        use windows::Win32::System::JobObjects::*;
        unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as *const _, std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32).ok()?;
            Some(Job(h))
        }
    }
    pub fn add(&self, child: &Child) {
        use std::os::windows::io::AsRawHandle;
        unsafe {
            let _ = windows::Win32::System::JobObjects::AssignProcessToJobObject(self.0, windows::Win32::Foundation::HANDLE(child.as_raw_handle()));
        }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(not(windows))]
pub struct Job;
#[cfg(not(windows))]
impl Job {
    pub fn new() -> Option<Job> {
        Some(Job)
    }
    pub fn add(&self, _: &Child) {}
}

fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

// ── Worker ffmpeg par cible ─────────────────────────────────────────────────────

struct Worker {
    target: Target,
    key: Option<String>,
    child: Option<Child>,
    started: Option<Instant>,
    live_since: Option<Instant>,
    retry_at: Option<Instant>,
    backoff: Backoff,
    restarts: u32,
    failed: bool,
    progress: Arc<Mutex<Progress>>,
    last_error: Arc<Mutex<Option<String>>>,
    /// Lecteur de la sortie d'erreur : attendu à la fin d'ffmpeg, pour connaître la vraie raison.
    stderr: Option<std::thread::JoinHandle<()>>,
    sent: u64,
    sent_at: Option<Instant>,
}

impl Worker {
    fn new(target: Target, key: Option<String>) -> Worker {
        Worker { target, key, child: None, started: None, live_since: None, retry_at: None, backoff: Backoff::default(), restarts: 0, failed: false, progress: Default::default(), last_error: Default::default(), stderr: None, sent: 0, sent_at: None }
    }

    fn start(&mut self, ffmpeg: &Path, source: &str, job: &Job) {
        let Some(key) = self.key.clone() else { return };
        let url = target::publish_url(&self.target.ingest, &key);
        let mut cmd = Command::new(ffmpeg);
        cmd.args(ffmpeg_args(source, &url)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        no_window(&mut cmd);
        match cmd.spawn() {
            Ok(mut child) => {
                job.add(&child);
                *self.progress.lock().unwrap() = Progress::default();
                *self.last_error.lock().unwrap() = None;
                self.sent = 0;
                self.sent_at = Some(Instant::now());
                if let Some(out) = child.stdout.take() {
                    let p = self.progress.clone();
                    std::thread::spawn(move || {
                        for line in BufReader::new(out).lines().map_while(Result::ok) {
                            parse_progress_line(&mut p.lock().unwrap(), &line);
                        }
                    });
                }
                if let Some(err) = child.stderr.take() {
                    let (e, k) = (self.last_error.clone(), key.clone());
                    self.stderr = Some(std::thread::spawn(move || {
                        for line in BufReader::new(err).lines().map_while(Result::ok) {
                            let l = target::redact(line.trim(), &[&k, &url_tail(&k)]);
                            if !l.is_empty() {
                                *e.lock().unwrap() = Some(l.chars().take(240).collect());
                            }
                        }
                    }));
                }
                self.child = Some(child);
                self.started = Some(Instant::now());
                self.retry_at = None;
            }
            Err(e) => {
                *self.last_error.lock().unwrap() = Some(format!("ffmpeg : {e}"));
                self.retry_at = Some(Instant::now() + Duration::from_secs(30));
            }
        }
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill(); // processus lancé par ce superviseur
            let _ = c.wait();
        }
        if let Some(h) = self.stderr.take() {
            let _ = h.join();
        }
        self.started = None;
        self.live_since = None;
    }

    /// ffmpeg est terminé : programme la suite.
    fn ended(&mut self, now: Instant, network: bool) {
        let ran = self.started.map(|s| now - s).unwrap_or_default();
        self.stop();
        let network = network || self.last_error.lock().unwrap().as_deref().is_some_and(is_network_error);
        self.restarts += 1;
        match self.backoff.on_exit(ran, network) {
            Some(d) => self.retry_at = Some(now + d),
            None => self.failed = true,
        }
    }

    /// Un tour de supervision.
    fn tick(&mut self, ffmpeg: &Path, source: &str, source_ready: bool, job: &Job, now: Instant) {
        if !source_ready {
            // Fin du live : la prochaine diffusion repart de zéro, même après un abandon.
            self.stop();
            self.retry_at = None;
            self.failed = false;
            self.backoff = Backoff::default();
            return;
        }
        if self.failed || self.key.is_none() || !self.target.enabled {
            return;
        }
        if let Some(c) = self.child.as_mut() {
            match c.try_wait() {
                Ok(None) => {
                    let sent = self.progress.lock().unwrap().total_size.unwrap_or(0);
                    if sent > self.sent {
                        self.sent = sent;
                        self.sent_at = Some(now);
                        if self.live_since.is_none() {
                            self.live_since = Some(now);
                            *self.last_error.lock().unwrap() = None;
                        }
                    } else if self.sent_at.is_some_and(|t| now.saturating_duration_since(t) > STALL) {
                        self.ended(now, true);
                        *self.last_error.lock().unwrap() = Some("plus aucune donnée envoyée : connexion Internet coupée ?".into());
                    }
                    return;
                }
                _ => return self.ended(now, false),
            }
        }
        if self.retry_at.map(|t| now >= t).unwrap_or(true) {
            self.start(ffmpeg, source, job);
        }
    }

    fn status(&self, now: Instant) -> TargetStatus {
        let p = self.progress.lock().unwrap().clone();
        let state = if !self.target.enabled {
            TargetState::Disabled
        } else if self.key.is_none() || self.failed {
            TargetState::Failed
        } else if self.live_since.is_some() {
            TargetState::Live
        } else if self.child.is_some() {
            TargetState::Connecting
        } else if self.retry_at.is_some() {
            TargetState::Retrying
        } else {
            TargetState::Waiting
        };
        let last_error = if self.key.is_none() { Some("aucune clé enregistrée pour cette cible".into()) } else { self.last_error.lock().unwrap().clone() };
        TargetStatus {
            id: self.target.id.clone(),
            name: self.target.name.clone(),
            state,
            bitrate_kbps: if state == TargetState::Live { p.bitrate_kbps } else { None },
            speed: if state == TargetState::Live { p.speed } else { None },
            uptime_s: self.live_since.map(|s| (now - s).as_secs()).unwrap_or(0),
            restarts: self.restarts,
            retry_in_s: self.retry_at.map(|t| t.saturating_duration_since(now).as_secs()),
            last_error,
            suspect_key: self.backoff.suspect_key() || self.failed,
        }
    }
}

/// Une clé apparaît parfois encodée dans les messages d'ffmpeg (`%2F`…) : masque aussi sa fin.
fn url_tail(k: &str) -> String {
    k.chars().rev().take(12).collect::<Vec<_>>().into_iter().rev().collect()
}

// ── Superviseur ─────────────────────────────────────────────────────────────────

/// Lance le superviseur. Un échec au démarrage est publié dans l'état : l'interface affiche la vraie
/// raison (le relais tourne sans fenêtre).
pub fn run(app: &AppPaths) -> Result<(), String> {
    let r = supervise(app);
    if let Err(e) = &r {
        let me = std::process::id();
        if !RelayStatus::load(app).is_some_and(|s| s.fresh() && s.pid != me) {
            RelayStatus { pid: me, running: false, updated_unix: util::now_unix(), error: Some(e.clone()), ..Default::default() }.save(app);
        }
    }
    r
}

fn supervise(app: &AppPaths) -> Result<(), String> {
    let cfg = Config::load(app).map_err(|e| e.to_string())?;
    if cfg.mode != Mode::Relay || cfg.relay.host != RelayHost::Local {
        return Err("le relais local n'est pas le mode choisi (Multistream → Relais local)".into());
    }
    if let Some(s) = RelayStatus::load(app) {
        if s.fresh() && s.pid != std::process::id() {
            return Err(format!("relais déjà lancé (PID {})", s.pid));
        }
    }
    let mediamtx = find_binary(app, "mediamtx.exe").ok_or("mediamtx.exe introuvable (%APPDATA%\\LiveSetup\\bin)")?;
    let ffmpeg = find_binary(app, "ffmpeg.exe").ok_or("ffmpeg.exe introuvable (%APPDATA%\\LiveSetup\\bin ou PATH)")?;
    for (port, role) in [(cfg.relay.rtmp_port, "RTMP"), (cfg.relay.api_port, "API MediaMTX")] {
        if !net::port_free(port) {
            return Err(format!("port {port} ({role}) déjà utilisé"));
        }
    }
    let _ = std::fs::remove_file(RelayStatus::stop_flag(app));
    let dir = app.state_dir.join("relay");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let yml = dir.join("mediamtx.yml");
    let log = dir.join("mediamtx.log");
    let api_pass = util::random_password(32);
    util::write_atomic(&yml, crate::mediamtx::local_config(&cfg, Some(&log.display().to_string()), &api_pass).as_bytes()).map_err(|e| e.to_string())?;

    let job = Job::new().ok_or("Job Windows indisponible")?;
    let spawn_mtx = || -> Result<Child, String> {
        let mut c = Command::new(&mediamtx);
        c.arg(&yml).current_dir(&dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        no_window(&mut c);
        let child = c.spawn().map_err(|e| format!("mediamtx : {e}"))?;
        job.add(&child);
        Ok(child)
    };
    let mut mtx = spawn_mtx()?;
    let mut mtx_backoff = Backoff::default();
    let mut mtx_retry: Option<Instant> = None;

    let mut workers: Vec<Worker> = cfg.targets.iter().map(|t| Worker::new(t.clone(), target::load_key(app, &t.id).ok().flatten())).collect();
    let source = |f: Feed| format!("rtmp://127.0.0.1:{}/{}", cfg.relay.rtmp_port, f.path());
    let mut st = RelayStatus { pid: std::process::id(), running: true, ..Default::default() };
    let mut next_poll = Instant::now();
    let mut mtx_started = Instant::now();
    let mut api_misses = 0;

    loop {
        let now = Instant::now();
        if RelayStatus::stop_flag(app).exists() {
            break;
        }
        // MediaMTX vivant ?
        match mtx.try_wait() {
            Ok(None) => {}
            _ => {
                st.source_ready = false;
                st.vertical_ready = false;
                if mtx_retry.is_none() {
                    let d = mtx_backoff.on_exit(now - mtx_started, false).unwrap_or(Duration::from_secs(60));
                    mtx_retry = Some(now + d);
                    st.error = Some("MediaMTX s'est arrêté : relance programmée".into());
                }
                if mtx_retry.map(|t| now >= t).unwrap_or(false) {
                    if let Ok(c) = spawn_mtx() {
                        mtx = c;
                        mtx_started = now;
                        mtx_retry = None;
                        st.error = None;
                    }
                }
            }
        }
        if now >= next_poll {
            next_poll = now + Duration::from_secs(2);
            match net::http_get_local(cfg.relay.api_port, "/v3/paths/list", Some((crate::mediamtx::API_USER, &api_pass))) {
                Ok(body) => {
                    api_misses = 0;
                    let ready = ready_paths(&body);
                    st.source_ready = ready.iter().any(|p| p == Feed::Horizontal.path());
                    st.vertical_ready = ready.iter().any(|p| p == Feed::Vertical.path());
                }
                // Une réponse manquée (PC chargé) ne doit pas couper toutes les plateformes.
                Err(_) => {
                    api_misses += 1;
                    if api_misses >= API_MISSES {
                        st.source_ready = false;
                        st.vertical_ready = false;
                    }
                }
            }
            for w in workers.iter_mut() {
                let ready = if w.target.feed == Feed::Vertical { st.vertical_ready } else { st.source_ready };
                w.tick(&ffmpeg, &source(w.target.feed), ready, &job, now);
            }
            st.targets = workers.iter().map(|w| w.status(now)).collect();
            st.updated_unix = util::now_unix();
            st.save(app);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    for w in workers.iter_mut() {
        w.stop();
    }
    let _ = mtx.kill();
    let _ = mtx.wait();
    let _ = std::fs::remove_file(RelayStatus::stop_flag(app));
    st.running = false;
    st.source_ready = false;
    st.updated_unix = util::now_unix();
    for t in st.targets.iter_mut() {
        t.state = if t.state == TargetState::Disabled { TargetState::Disabled } else { TargetState::Waiting };
        t.bitrate_kbps = None;
        t.speed = None;
    }
    st.save(app);
    Ok(())
}

/// Demande l'arrêt du relais (pris en compte en < 1 s).
pub fn request_stop(app: &AppPaths) -> Result<(), String> {
    util::write_atomic(&RelayStatus::stop_flag(app), b"stop").map_err(|e| e.to_string())
}

/// Résultat d'un test de débit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measure {
    pub kbps: u32,
    /// La connexion a suivi le débit demandé : la vraie capacité est au moins celle-là, sans doute
    /// plus. Ne jamais enregistrer cette valeur comme le débit d'envoi.
    pub capped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TestError {
    /// ffmpeg absent, cible inconnue, clé non enregistrée…
    Tool(String),
    /// Pas d'Internet, serveur injoignable, délai dépassé : ne dit rien de la clé.
    Network(String),
    /// La plateforme a accepté la connexion puis refusé la clé.
    Refused(String),
}

impl std::fmt::Display for TestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TestError::Tool(e) => write!(f, "{e}"),
            TestError::Network(e) => write!(f, "Twitch est injoignable, vérifie ta connexion Internet ({e})"),
            TestError::Refused(e) => write!(f, "Twitch a refusé cette clé ({e})"),
        }
    }
}

/// Débit entre le premier et le dernier relevé d'octets : ni le temps de connexion ni le lancement
/// d'ffmpeg ne le faussent. `None` si la fenêtre est trop courte.
fn measure(first: Option<(Instant, u64)>, last: Option<(Instant, u64)>, requested: u32) -> Option<Measure> {
    let ((t0, b0), (t1, b1)) = (first?, last?);
    let secs = t1.saturating_duration_since(t0).as_secs_f64();
    if secs < 2.0 || b1 <= b0 {
        return None;
    }
    let kbps = ((b1 - b0) as f64 * 8.0 / 1000.0 / secs).round() as u32;
    Some(Measure { kbps, capped: kbps as f64 >= requested as f64 * 0.9 })
}

/// Test de débit **Twitch uniquement** : ✅ paramètre `?bandwidthtest=true` de Twitch (le flux
/// n'est pas diffusé). Envoie une mire 1280×720 encodée en x264 (charge CPU ~10 s) au débit
/// demandé et mesure le débit réellement écoulé. Valide aussi la clé (refus = erreur).
pub fn twitch_bandwidth_test(app: &AppPaths, id: &str, kbps: u32, seconds: u32) -> Result<Measure, TestError> {
    let tool = |e: String| TestError::Tool(e);
    let cfg = Config::load(app).map_err(|e| tool(e.to_string()))?;
    let t = cfg.targets.iter().find(|t| t.id == id).ok_or_else(|| tool("cible inconnue".into()))?;
    if t.platform != target::Platform::Twitch {
        return Err(tool("test de débit disponible pour les cibles Twitch uniquement".into()));
    }
    let key = target::load_key(app, id).map_err(|e| tool(e.to_string()))?.ok_or_else(|| tool("aucune clé enregistrée".into()))?;
    twitch_bandwidth_test_key(app, &t.ingest, &key, kbps, seconds)
}

/// Test de débit Twitch avec une clé donnée (parcours débutant : clé hors cibles multistream).
/// `?bandwidthtest=true` : Twitch accepte le flux sans le diffuser (✅ documenté par Twitch) ;
/// une clé invalide est refusée à la connexion, ce qui valide aussi la clé. Durée bornée : une
/// connexion lente donne une mesure partielle, jamais une attente sans fin.
pub fn twitch_bandwidth_test_key(app: &AppPaths, ingest: &str, key: &str, kbps: u32, seconds: u32) -> Result<Measure, TestError> {
    let key = key.to_string();
    let seconds = seconds.clamp(5, 30);
    let ffmpeg = find_binary(app, "ffmpeg.exe").ok_or_else(|| TestError::Tool("ffmpeg.exe introuvable".into()))?;
    let url = format!("{}?bandwidthtest=true", target::publish_url(ingest, &key));
    let b = kbps.clamp(1000, 20000);
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-loglevel", "error", "-progress", "pipe:1", "-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"])
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-tune", "zerolatency", "-x264-params", "nal-hrd=cbr"])
        .args(["-b:v", &format!("{b}k"), "-minrate", &format!("{b}k"), "-maxrate", &format!("{b}k"), "-bufsize", &format!("{}k", b * 2), "-g", "60", "-c:a", "aac", "-b:a", "160k"])
        .args(["-t", &seconds.to_string(), "-f", "flv", "-rw_timeout", "10000000", &url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    no_window(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| TestError::Tool(format!("ffmpeg : {e}")))?;
    let job = Job::new(); // ffmpeg s'arrête avec LiveSetup
    if let Some(j) = &job {
        j.add(&child);
    }
    let marks = child.stdout.take().map(|o| {
        std::thread::spawn(move || {
            let (mut p, mut first, mut last) = (Progress::default(), None, None);
            for line in BufReader::new(o).lines().map_while(Result::ok) {
                parse_progress_line(&mut p, &line);
                if let Some(n) = p.total_size.filter(|n| *n > 0 && line.starts_with("total_size=")) {
                    let at = (Instant::now(), n);
                    first.get_or_insert(at);
                    last = Some(at);
                }
            }
            (first, last)
        })
    });
    let errors = child.stderr.take().map(|o| std::thread::spawn(move || BufReader::new(o).lines().map_while(Result::ok).filter(|l| !l.trim().is_empty()).last()));
    let deadline = Instant::now() + Duration::from_secs(seconds as u64 + 15);
    let finished = loop {
        match child.try_wait() {
            Ok(Some(st)) => break Some(st.success()),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill(); // lancé par ce test
                let _ = child.wait();
                break None;
            }
        }
    };
    let (first, last) = marks.and_then(|h| h.join().ok()).unwrap_or_default();
    let err = errors.and_then(|h| h.join().ok()).flatten().map(|l| target::redact(l.trim(), &[&key, &url_tail(&key)])).unwrap_or_else(|| "aucune donnée envoyée".into());
    match (finished, measure(first, last, b)) {
        (Some(true) | None, Some(m)) => Ok(m),
        (Some(false), _) if !is_network_error(&err) => Err(TestError::Refused(err)),
        _ => Err(TestError::Network(err)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_resets_and_gives_up_on_repeated_quick_fails() {
        let mut b = Backoff::default();
        let d: Vec<u64> = (0..4).map(|_| b.on_exit(Duration::from_secs(20), false).unwrap().as_secs()).collect();
        assert_eq!(d, vec![2, 4, 8, 15]);
        assert!(!b.suspect_key());
        assert_eq!(b.on_exit(Duration::from_secs(120), false).unwrap().as_secs(), 2, "remis à zéro après 60 s en direct");
        // Clé refusée : la connexion tombe aussitôt.
        let mut b = Backoff::default();
        let quick = |b: &mut Backoff| b.on_exit(Duration::from_secs(1), false);
        for _ in 0..3 {
            quick(&mut b).unwrap();
        }
        assert!(b.suspect_key());
        quick(&mut b).unwrap();
        quick(&mut b).unwrap();
        assert!(quick(&mut b).is_none(), "6 échecs rapides : abandon");
        // Internet coupé : on réessaie toujours, et la clé n'est jamais accusée.
        let mut b = Backoff::default();
        assert!((0..50).all(|_| b.on_exit(Duration::from_secs(1), true).is_some()));
        assert!(!b.suspect_key());
        // Un échec plus tardif (coupure réseau) remet le compteur d'échecs rapides à zéro.
        let mut b = Backoff::default();
        quick(&mut b);
        quick(&mut b);
        b.on_exit(Duration::from_secs(30), false);
        assert_eq!(b.quick_fails, 0);
        let d: Vec<u64> = (0..4).map(|_| b.on_exit(Duration::from_secs(20), false).unwrap().as_secs()).collect();
        assert_eq!(d, vec![15, 30, 60, 60]);
    }

    #[test]
    fn network_errors_are_not_key_refusals() {
        for m in ["Failed to resolve hostname live.twitch.tv: No such host is known.", "[tcp] Connection to tcp://live.twitch.tv:1935 failed: Error number -138 occurred", "Connection refused", "Operation timed out"] {
            assert!(is_network_error(m), "{m}");
        }
        for m in ["Error opening output rtmp://live.twitch.tv/app/***: I/O error", "Error number -10053 occurred", "Broken pipe"] {
            assert!(!is_network_error(m), "{m}");
        }
    }

    #[test]
    fn measure_ignores_connection_time_and_flags_the_ceiling() {
        let t = Instant::now();
        let at = |s: u64, kb: u64| Some((t + Duration::from_secs(s), kb * 125));
        assert_eq!(measure(at(3, 0), at(11, 48_800), 6000), Some(Measure { kbps: 6100, capped: true }), "fibre : au moins 6 Mb/s");
        assert_eq!(measure(at(3, 0), at(11, 24_000), 6000), Some(Measure { kbps: 3000, capped: false }));
        assert_eq!(measure(at(3, 0), at(4, 6000), 6000), None, "fenêtre trop courte");
        assert_eq!(measure(None, None, 6000), None);
    }

    #[test]
    fn progress_and_api_parsing() {
        let mut p = Progress::default();
        for l in ["frame=120", "bitrate=6012.4kbits/s", "total_size=1503000", "speed=0.98x", "progress=continue", "bitrate=N/A"] {
            parse_progress_line(&mut p, l);
        }
        assert_eq!(p.bitrate_kbps, None, "N/A remet à inconnu");
        parse_progress_line(&mut p, "bitrate= 6012.4kbits/s");
        assert_eq!(p, Progress { bitrate_kbps: Some(6012), speed: Some(0.98), total_size: Some(1503000) });
        let body = r#"{"pageCount":1,"items":[{"name":"livesetup/main","ready":true},{"name":"livesetup/vertical","ready":false}]}"#;
        assert_eq!(ready_paths(body), vec!["livesetup/main".to_string()]);
        assert!(ready_paths("pas du json").is_empty());
        let a = ffmpeg_args("rtmp://127.0.0.1:1935/livesetup/main", "rtmp://x/app/KEY");
        assert_eq!(a.last().unwrap(), "rtmp://x/app/KEY");
        assert!(a.windows(2).any(|w| w == ["-c", "copy"]) && a.windows(2).any(|w| w == ["-f", "flv"]));
        let a = ffmpeg_args("rtmp://127.0.0.1:1935/livesetup/main", "srt://h:9000?streamid=k");
        assert!(a.windows(2).any(|w| w == ["-f", "mpegts"]) && !a.iter().any(|x| x == "-flvflags"));
    }

    #[test]
    fn relative_path_entries_are_never_searched() {
        // Le dossier courant des tests contient Cargo.toml : trouvé en absolu, jamais en relatif.
        let here = std::env::current_dir().unwrap();
        assert!(first_binary(vec!["".into(), ".".into(), "src/..".into()], "Cargo.toml").is_none());
        assert_eq!(first_binary(vec![".".into(), here.clone()], "Cargo.toml"), Some(here.join("Cargo.toml")));
    }

    #[test]
    fn startup_failure_is_published() {
        let app = AppPaths::at(&std::env::temp_dir().join(format!("ls-relay-{}", util::short_id())));
        app.ensure().unwrap();
        assert!(run(&app).is_err());
        let s = RelayStatus::load(&app).unwrap();
        assert!(!s.running && !s.fresh() && s.error.unwrap().contains("mode choisi"));
        std::fs::remove_dir_all(&app.data_dir).unwrap();
    }

    /// Coupure d'une cible : un « ffmpeg » factice qui s'arrête tout de suite est relancé
    /// avec backoff ; la cible sans clé reste en échec sans jamais rien lancer.
    #[cfg(windows)]
    #[test]
    fn worker_restarts_dead_target_and_skips_missing_key() {
        let job = Job::new().unwrap();
        let fake = PathBuf::from(std::env::var("ComSpec").unwrap_or_else(|_| r"C:\Windows\System32\cmd.exe".into()));
        let t = Target { id: "t".into(), name: "T".into(), platform: target::Platform::Custom, ingest: "rtmp://127.0.0.1:9/app".into(), enabled: true, feed: Feed::Horizontal };
        let mut w = Worker::new(t.clone(), Some("k".into()));
        let now = Instant::now();
        w.tick(&fake, "src", true, &job, now); // lance « cmd.exe <args ffmpeg> » qui sort aussitôt
        assert!(w.child.is_some());
        std::thread::sleep(Duration::from_millis(600));
        w.tick(&fake, "src", true, &job, Instant::now());
        assert_eq!(w.status(Instant::now()).state, TargetState::Retrying);
        assert_eq!(w.restarts, 1);
        // Flux d'OBS perdu → plus rien ne tourne ni n'attend, et un abandon est oublié.
        w.failed = true;
        w.tick(&fake, "src", false, &job, Instant::now());
        assert_eq!(w.status(Instant::now()).state, TargetState::Waiting);
        // Connexion figée : aucun octet pendant 20 s → relance, sans accuser la clé.
        let ping = PathBuf::from(r"C:\Windows\System32\ping.exe");
        w.child = Some(Command::new(&ping).args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).spawn().unwrap());
        w.started = Some(now);
        w.sent_at = Some(now);
        w.tick(&fake, "src", true, &job, now + Duration::from_secs(5));
        assert!(w.child.is_some(), "5 s : on attend");
        w.tick(&fake, "src", true, &job, now + Duration::from_secs(25));
        let s = w.status(now + Duration::from_secs(25));
        assert!(s.state == TargetState::Retrying && !s.suspect_key && s.last_error.is_some());

        let mut nokey = Worker::new(t, None);
        nokey.tick(&fake, "src", true, &job, now);
        let s = nokey.status(now);
        assert!(nokey.child.is_none() && s.state == TargetState::Failed && s.last_error.is_some());
    }
}
