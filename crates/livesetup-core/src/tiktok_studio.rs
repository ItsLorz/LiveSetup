//! TikTok sans clé de stream : TikTok LIVE Studio (application officielle) reçoit l'image 9:16 d'OBS
//! par la caméra virtuelle, et c'est lui qui diffuse.
//!
//! Ce que LiveSetup fait : trouver l'application, démarrer la caméra virtuelle d'OBS sur l'image 9:16,
//! ouvrir l'application. Ce qu'il ne fait pas : se connecter au compte, ni écrire dans les scènes de
//! TikTok LIVE Studio (format interne, non documenté).
//!
//! Limites fixées par TikTok, relevées dans les textes français de l'application (version 1.42.4) :
//! - « les nouveaux(elles) utilisateur(trice)s ne peuvent pas ajouter de caméras virtuelles » : l'accès
//!   s'ouvre après plusieurs lives de 25 minutes dans LIVE Studio, sous 48 heures ;
//! - TikTok décide seul quels comptes peuvent passer en live.

use serde::Serialize;
use std::path::PathBuf;

/// Page officielle de téléchargement.
pub const DOWNLOAD_URL: &str = "https://www.tiktok.com/studio/download";
const LAUNCHER: &str = "TikTok LIVE Studio Launcher.exe";
/// Processus de l'application (le lanceur se ferme après l'avoir ouverte).
const PROCESS: &str = "TikTok LIVE Studio.exe";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Studio {
    #[serde(skip)]
    pub launcher: PathBuf,
    pub version: Option<String>,
}

#[cfg(windows)]
fn uninstall_value(name: &str) -> Option<String> {
    use windows::core::{w, HSTRING};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY : lecture d'une valeur du registre dans un tampon dont la taille est transmise.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\tiktoklivestudio"),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    r.is_ok().then(|| crate::process::wide_to_string(&buf)).filter(|s| !s.is_empty())
}
#[cfg(not(windows))]
fn uninstall_value(_: &str) -> Option<String> {
    None
}

/// Installation trouvée par l'entrée « Applications installées » de Windows, sinon au chemin habituel.
pub fn detect() -> Option<Studio> {
    let dirs = [uninstall_value("InstallLocation").map(PathBuf::from), Some(PathBuf::from(r"C:\Program Files\TikTok LIVE Studio"))];
    let launcher = dirs.into_iter().flatten().map(|d| d.join(LAUNCHER)).find(|p| p.is_absolute() && p.is_file())?;
    Some(Studio { launcher, version: uninstall_value("DisplayVersion") })
}

pub fn running() -> bool {
    crate::process::list_processes().iter().any(|p| p.exe.eq_ignore_ascii_case(PROCESS))
}

/// Caméra virtuelle d'OBS enregistrée dans Windows (composant DirectShow installé avec OBS).
#[cfg(windows)]
pub fn virtual_camera_installed() -> bool {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};
    let mut key = HKEY::default();
    // SAFETY : ouverture en lecture seule, poignée refermée aussitôt.
    unsafe {
        let ok = RegOpenKeyExW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Classes\\CLSID\\{A3FCE0F5-3493-419F-958A-ABA1250EC20B}"), 0, KEY_READ, &mut key).is_ok();
        if ok {
            let _ = RegCloseKey(key);
        }
        ok
    }
}
#[cfg(not(windows))]
pub fn virtual_camera_installed() -> bool {
    false
}
