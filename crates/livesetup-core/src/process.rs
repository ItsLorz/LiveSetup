//! Processus : présence d'OBS, fermeture **propre** (jamais de kill), relance.
//!
//! Points sensibles :
//! - Tuer OBS (TerminateProcess) laisse un « sentinel » (`.sentinel/` sur OBS 32+) et
//!   déclenche au lancement suivant la boîte « OBS ne s'est pas fermé correctement /
//!   mode sans échec ». LiveSetup ne fait donc QUE poster `WM_CLOSE` sur la fenêtre
//!   principale, comme un clic sur la croix, et attend.
//! - Avant de demander la fermeture, LiveSetup vérifie par obs-websocket qu'aucun live ni
//!   enregistrement n'est en cours ([`close_obs`]). Si OBS ne répond pas, c'est sa propre
//!   confirmation de sortie qui protège le live ; si elle est désactivée, LiveSetup refuse.
//! - On ne répond jamais à une confirmation d'OBS à la place de l'utilisateur : on expire et on
//!   rend la main.
//! - OBS doit être lancé avec `bin\64bit` comme répertoire courant (sinon il ne trouve pas
//!   ses fichiers `data/` de locale).

use crate::error::{Error, Result};
use crate::obsws::ObsClient;
use crate::paths::ObsPaths;
use std::collections::HashSet;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

pub const OBS_EXE: &str = "obs64.exe";

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub exe: String,
}

#[cfg(windows)]
mod win {
    use super::ProcInfo;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, WPARAM};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindow, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, GW_OWNER, WM_CLOSE,
    };

    /// Rend les poignées standard de ce processus non héritables : un processus lancé (OBS,
    /// daemon) ne garde pas ouverts la console ou les tubes de l'appelant. Sans effet pour
    /// l'application (pas de console) ; indispensable quand un script lit la sortie du CLI.
    pub fn no_inherit_std_handles() {
        use windows::Win32::Foundation::{SetHandleInformation, HANDLE_FLAGS, HANDLE_FLAG_INHERIT};
        use windows::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
        for id in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            unsafe {
                if let Ok(h) = GetStdHandle(id) {
                    if !h.0.is_null() {
                        let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
                    }
                }
            }
        }
    }

    pub fn wide_to_string(w: &[u16]) -> String {
        let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
        String::from_utf16_lossy(&w[..end])
    }

    /// Instantané Toolhelp (~1 ms) : appelé à la demande uniquement, jamais en boucle serrée.
    pub fn list() -> Vec<ProcInfo> {
        let mut out = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            if Process32FirstW(snap, &mut e).is_ok() {
                loop {
                    out.push(ProcInfo { pid: e.th32ProcessID, exe: wide_to_string(&e.szExeFile) });
                    if Process32NextW(snap, &mut e).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    pub fn exe_path_of(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            r.ok()?;
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        }
    }

    /// Processus terminé mais encore listé par Windows : un pilote (caméra virtuelle, carte graphique) le
    /// retient, parfois jusqu'au redémarrage. ✅ Constaté après l'arrêt forcé d'un OBS figé.
    pub fn ended(pid: u32) -> bool {
        use windows::Win32::System::Threading::GetExitCodeProcess;
        const STILL_ACTIVE: u32 = 259;
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let mut code = STILL_ACTIVE;
            let ok = GetExitCodeProcess(h, &mut code).is_ok();
            let _ = CloseHandle(h);
            ok && code != STILL_ACTIVE
        }
    }

    struct CloseCtx {
        pids: Vec<u32>,
        posted: u32,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
        let ctx = &mut *(lp.0 as *mut CloseCtx);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if !ctx.pids.contains(&pid) {
            return true.into();
        }
        // Fenêtre principale = top-level sans propriétaire dont le titre commence par « OBS ».
        // VERIFY(OBS) : titre « OBS 33.0.3 - Profil : … - Scènes : … » (localisé après le préfixe).
        if GetWindow(hwnd, GW_OWNER).map(|h| !h.0.is_null()).unwrap_or(false) {
            return true.into();
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, &mut title);
        let t = String::from_utf16_lossy(&title[..n.max(0) as usize]);
        if t.starts_with("OBS ") && PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() {
            ctx.posted += 1;
        }
        true.into()
    }

    /// Arrêt immédiat d'un processus **LiveSetup** (daemon). Jamais utilisé sur OBS.
    pub fn terminate(pid: u32) -> bool {
        use windows::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) else { return false };
            let ok = TerminateProcess(h, 0).is_ok();
            let _ = CloseHandle(h);
            ok
        }
    }

    pub fn post_close(pids: &[u32]) -> u32 {
        let mut ctx = CloseCtx { pids: pids.to_vec(), posted: 0 };
        unsafe {
            let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut _ as isize));
        }
        ctx.posted
    }
}

#[cfg(windows)]
pub use win::{exe_path_of, wide_to_string};

pub fn list_processes() -> Vec<ProcInfo> {
    #[cfg(windows)]
    {
        win::list()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Noms d'exécutables en minuscules (comparaisons insensibles à la casse).
pub fn running_exe_names() -> HashSet<String> {
    list_processes().into_iter().map(|p| p.exe.to_lowercase()).collect()
}

pub fn find_pids(exe: &str) -> Vec<u32> {
    list_processes().into_iter().filter(|p| p.exe.eq_ignore_ascii_case(exe)).map(|p| p.pid).collect()
}

/// OBS ouverts, sans ceux déjà terminés que Windows liste encore.
pub fn obs_pids() -> Vec<u32> {
    #[allow(unused_mut)]
    let mut pids = find_pids(OBS_EXE);
    #[cfg(windows)]
    pids.retain(|p| !win::ended(*p));
    pids
}

pub const DAEMON_EXE: &str = "livesetup-daemon.exe";

/// Daemons LiveSetup en cours. Banc de test (`LIVESETUP_HOME`) : seulement ceux de ce dossier, pour ne
/// jamais voir ni arrêter celui du LiveSetup installé.
pub fn daemon_pids() -> Vec<u32> {
    if std::env::var_os("LIVESETUP_HOME").is_none() {
        return find_pids(DAEMON_EXE);
    }
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    dir.map(|d| others(DAEMON_EXE, Some(&d))).unwrap_or_default()
}

/// Autres processus `exe` que celui-ci. `only_in` : seulement ceux lancés depuis ce dossier (banc de
/// test : ne jamais toucher au LiveSetup installé de l'utilisateur).
pub fn others(exe: &str, only_in: Option<&Path>) -> Vec<u32> {
    let me = std::process::id();
    let here = |pid: u32| match only_in {
        None => true,
        #[cfg(windows)]
        Some(d) => exe_path_of(pid).is_some_and(|p| Path::new(&p).parent().is_some_and(|x| x.to_string_lossy().eq_ignore_ascii_case(&d.to_string_lossy()))),
        #[cfg(not(windows))]
        Some(_) => false,
    };
    find_pids(exe).into_iter().filter(|p| *p != me && here(*p)).collect()
}

/// Attend la fin de tous les `exe` (voir [`others`]). `false` : il en reste après `timeout`.
pub fn wait_gone(exe: &str, only_in: Option<&Path>, timeout: Duration) -> bool {
    let start = Instant::now();
    while !others(exe, only_in).is_empty() {
        if start.elapsed() > timeout {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    true
}

/// Arrête les daemons trouvés par [`others`] et attend leur fin (leurs fichiers sont alors libres).
pub fn stop_daemons(only_in: Option<&Path>) -> bool {
    #[cfg(windows)]
    for p in others(DAEMON_EXE, only_in) {
        win::terminate(p);
    }
    wait_gone(DAEMON_EXE, only_in, Duration::from_secs(5))
}

/// Arrête le daemon LiveSetup (son état est écrit atomiquement : l'arrêt brutal est sans risque).
pub fn stop_daemon() -> usize {
    #[cfg(windows)]
    {
        daemon_pids().into_iter().filter(|p| win::terminate(*p)).count()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// Lance un exécutable détaché (le daemon survit à la fermeture de l'UI).
pub fn spawn_detached(exe: &Path) -> Result<u32> {
    spawn_detached_args(exe, &[])
}

/// Idem avec arguments (ex. `livesetup-relay run`).
pub fn spawn_detached_args(exe: &Path, args: &[&str]) -> Result<u32> {
    if !exe.exists() {
        return Err(Error::NotFound(exe.display().to_string()));
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    // Aucune poignée héritée : le processus lancé ne garde pas ouverts la console ou les tubes
    // de l'appelant (sinon un script qui lit la sortie du CLI attendrait la fin d'OBS).
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    win::no_inherit_std_handles();
    let child = cmd.spawn().map_err(|e| Error::Io { path: exe.to_path_buf(), source: e })?;
    Ok(child.id())
}

/// Ce qu'OBS est en train de faire, vu par obs-websocket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    Idle,
    Streaming,
    Recording,
    /// OBS ne répond pas (WebSocket désactivé, deuxième instance…).
    Unknown,
}

/// Sortie qui diffuse ou enregistre, plugins compris (Aitum Vertical, multistream). La caméra
/// virtuelle et le tampon de replay ne bloquent pas la fermeture.
fn output_activity(kind: &str) -> Option<Activity> {
    let k = kind.to_ascii_lowercase();
    if ["virtualcam", "replay_buffer"].iter().any(|x| k.contains(x)) {
        return None;
    }
    if ["rtmp", "flv", "whip", "hls", "srt", "mpegts"].iter().any(|x| k.contains(x)) {
        return Some(Activity::Streaming);
    }
    ["ffmpeg", "mp4", "mov", "muxer"].iter().any(|x| k.contains(x)).then_some(Activity::Recording)
}

fn activity_of(c: &mut ObsClient) -> Activity {
    use serde_json::json;
    let Ok(st) = c.is_streaming() else { return Activity::Unknown };
    if st {
        return Activity::Streaming;
    }
    let Ok(rec) = c.request("GetRecordStatus", json!({})) else { return Activity::Unknown };
    if rec["outputActive"].as_bool() == Some(true) {
        return Activity::Recording;
    }
    // ✅ GetOutputList (v5.0) : { outputs: [{ outputName, outputKind, outputActive, … }] }.
    let outs = c.request("GetOutputList", json!({})).unwrap_or_default();
    outs["outputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|o| o["outputActive"].as_bool() == Some(true))
        .find_map(|o| output_activity(o["outputKind"].as_str().unwrap_or_default()))
        .unwrap_or(Activity::Idle)
}

pub fn obs_activity(obs: &ObsPaths) -> Activity {
    let Some(ws) = obs.websocket_config().filter(|w| w.enabled) else { return Activity::Unknown };
    match ObsClient::connect(ws.port, ws.password.as_deref(), Duration::from_secs(2)) {
        Ok(mut c) => activity_of(&mut c),
        Err(_) => Activity::Unknown,
    }
}

/// Peut-on demander à OBS de se fermer sans risquer de couper un live ?
fn may_close(activity: Activity, instances: usize, confirm_on_exit: bool) -> Result<()> {
    match activity {
        Activity::Streaming => Err(Error::Other("OBS est en direct : arrête le live avant de changer la configuration. Rien n'a été modifié.".into())),
        Activity::Recording => Err(Error::Other("OBS enregistre : arrête l'enregistrement avant de changer la configuration. Rien n'a été modifié.".into())),
        Activity::Idle if instances <= 1 => Ok(()),
        // État inconnu (ou 2e instance, que le WebSocket ne voit pas) : la confirmation d'OBS protège.
        _ if confirm_on_exit => Ok(()),
        _ => Err(Error::Other("impossible de savoir si OBS est en direct : ferme OBS toi-même, puis réessaie. Rien n'a été modifié.".into())),
    }
}

/// Ferme OBS proprement, **jamais pendant un live ou un enregistrement**.
/// `Ok(true)` = OBS fermé ; `Ok(false)` = toujours ouvert (confirmation affichée ?).
pub fn close_obs(obs: &ObsPaths, timeout: Duration) -> Result<bool> {
    let pids = obs_pids();
    if pids.is_empty() {
        return Ok(true);
    }
    may_close(obs_activity(obs), pids.len(), obs.confirm_on_exit())?;
    request_obs_close(timeout)
}

/// Demande la fermeture propre d'OBS et attend jusqu'à `timeout`.
fn request_obs_close(timeout: Duration) -> Result<bool> {
    let pids = obs_pids();
    if pids.is_empty() {
        return Ok(true);
    }
    #[cfg(windows)]
    {
        if win::post_close(&pids) == 0 {
            return Err(Error::Other(
                "fenêtre principale d'OBS introuvable (minimisé dans la zone de notification ?) : ferme OBS manuellement".into(),
            ));
        }
    }
    let start = Instant::now();
    while start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(250));
        if obs_pids().is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Seconde instance d'OBS (Dual-Preview sans plugin) : `--multi` supprime l'avertissement
/// « OBS est déjà lancé ». ✅ option documentée d'OBS (`--multi`, `-m`).
/// Les deux instances partagent le même dossier de configuration : VERIFY(OBS) — la dernière
/// fermée enregistre son profil / sa collection comme « derniers utilisés » (sans incidence :
/// les lanceurs LiveSetup passent toujours `--profile` / `--collection`), et le serveur
/// obs-websocket de la 2e instance ne peut pas écouter sur le même port (pas de pilotage
/// WebSocket de l'instance verticale : la synchronisation passe par le bus local).
pub fn launch_obs_multi(install_dir: &Path, profile: &str, collection: &str) -> Result<u32> {
    launch_obs_args(install_dir, &["--multi", "--profile", profile, "--collection", collection])
}

/// Lance OBS sur un profil + une collection donnés, via les options officielles
/// `--profile` et `--collection` : la sélection est faite par OBS lui-même, qui la persiste
/// dans user.ini. LiveSetup n'écrit donc **jamais** global.ini / user.ini pour sélectionner.
/// VERIFY(OBS) : la correspondance se fait sur le *nom* (pas le dossier/fichier).
pub fn launch_obs(install_dir: &Path, profile: &str, collection: &str) -> Result<u32> {
    launch_obs_args(install_dir, &["--profile", profile, "--collection", collection])
}

/// Rouvre OBS tel quel (dernière sélection de l'utilisateur) : après une opération annulée.
pub fn reopen_obs(install_dir: &Path) -> Result<u32> {
    launch_obs_args(install_dir, &[])
}

fn launch_obs_args(install_dir: &Path, args: &[&str]) -> Result<u32> {
    let bin = install_dir.join("bin").join("64bit");
    let exe = bin.join(OBS_EXE);
    if !exe.exists() {
        return Err(Error::NotFound(exe.display().to_string()));
    }
    #[cfg(windows)]
    win::no_inherit_std_handles();
    let child = std::process::Command::new(&exe)
        .current_dir(&bin)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Io { path: exe.clone(), source: e })?;
    Ok(child.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_finished_process_is_not_seen_as_running() {
        assert!(!win::ended(std::process::id()), "ce test tourne");
        let mut child = std::process::Command::new("cmd").args(["/c", "exit 3"]).stdin(Stdio::null()).spawn().unwrap();
        child.wait().unwrap(); // `child` garde le processus terminé visible
        assert!(win::ended(child.id()));
    }

    #[test]
    fn a_live_is_never_cut() {
        for confirm in [true, false] {
            assert!(may_close(Activity::Streaming, 1, confirm).is_err());
            assert!(may_close(Activity::Recording, 1, confirm).is_err());
            assert!(may_close(Activity::Idle, 1, confirm).is_ok());
        }
        assert!(may_close(Activity::Unknown, 1, true).is_ok(), "OBS demandera confirmation lui-même");
        assert!(may_close(Activity::Unknown, 1, false).is_err());
        assert!(may_close(Activity::Idle, 2, false).is_err(), "la 2e instance est invisible");
        assert_eq!(output_activity("rtmp_output"), Some(Activity::Streaming));
        assert_eq!(output_activity("ffmpeg_muxer"), Some(Activity::Recording));
        assert_eq!(output_activity("virtualcam_output"), None);
        assert_eq!(output_activity("replay_buffer"), None);
    }
}
