//! Installation OBS : dossier, version (ressource de version d'obs64.exe), modules.
//!
//! ✅ Disposition des modules constatée sur OBS 33.0.3 : `<install>\core\<module>\<module>.dll`
//! (le dossier historique `obs-plugins\64bit` existe mais est vide). Les versions ≤ 32
//! utilisent `obs-plugins\64bit\<module>.dll`. Plugins tiers (OBS 28+) :
//! `%ProgramData%\obs-studio\plugins\<module>\bin\64bit\<module>.dll`. On gère les trois.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct ObsInstall {
    pub install_dir: PathBuf,
    pub version: Option<String>,
    /// Noms de modules (sans .dll), triés.
    pub plugins: Vec<String>,
}

impl ObsInstall {
    pub fn has_plugin(&self, name: &str) -> bool {
        self.plugins.iter().any(|p| p.eq_ignore_ascii_case(name))
    }
    pub fn version_tuple(&self) -> Option<(u32, u32, u32)> {
        self.version.as_deref().and_then(crate::preset::parse_version)
    }
}

pub fn list_plugins(install: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut push = |n: String| {
        if !out.iter().any(|x: &String| x.eq_ignore_ascii_case(&n)) {
            out.push(n);
        }
    };
    // OBS 33+ : core/<module>/<module>.dll
    if let Ok(rd) = std::fs::read_dir(install.join("core")) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().join(format!("{n}.dll")).exists() {
                push(n);
            }
        }
    }
    // ≤ 32 : obs-plugins/64bit/*.dll
    if let Ok(rd) = std::fs::read_dir(install.join("obs-plugins").join("64bit")) {
        for e in rd.flatten() {
            if let Some(n) = e.file_name().to_string_lossy().strip_suffix(".dll") {
                push(n.to_string());
            }
        }
    }
    // Tiers : %ProgramData%\obs-studio\plugins\<module>\bin\64bit\<module>.dll
    if let Some(pd) = std::env::var_os("ProgramData") {
        if let Ok(rd) = std::fs::read_dir(PathBuf::from(pd).join("obs-studio").join("plugins")) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if e.path().join("bin").join("64bit").join(format!("{n}.dll")).exists() {
                    push(n);
                }
            }
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    out
}

#[cfg(windows)]
fn registry_install_dir() -> Option<PathBuf> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\OBS Studio"),
            PCWSTR::null(),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return None;
    }
    let s = crate::process::wide_to_string(&buf);
    (!s.is_empty()).then(|| PathBuf::from(s))
}

#[cfg(windows)]
pub fn file_version(path: &Path) -> Option<String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    let wpath: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wpath.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(PCWSTR(wpath.as_ptr()), 0, size, data.as_mut_ptr() as *mut _).ok()?;
        let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if !VerQueryValueW(data.as_ptr() as *const _, w!("\\"), &mut ptr, &mut len).as_bool() || ptr.is_null() {
            return None;
        }
        let fi = &*(ptr as *const VS_FIXEDFILEINFO);
        // ✅ OBS 33.0.3 : ProductVersion binaire = 0.0.0.0, seule la FileVersion est renseignée.
        Some(format!("{}.{}.{}", fi.dwFileVersionMS >> 16, fi.dwFileVersionMS & 0xFFFF, fi.dwFileVersionLS >> 16))
    }
}

#[cfg(not(windows))]
pub fn file_version(_: &Path) -> Option<String> {
    None
}

pub fn detect() -> Option<ObsInstall> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("LIVESETUP_OBS_INSTALL") {
        candidates.push(p.into());
    }
    #[cfg(windows)]
    if let Some(p) = registry_install_dir() {
        candidates.push(p);
    }
    for var in ["ProgramFiles", "ProgramW6432"] {
        if let Some(pf) = std::env::var_os(var) {
            candidates.push(PathBuf::from(pf).join("obs-studio"));
        }
    }
    let dir = candidates.into_iter().find(|d| d.join("bin").join("64bit").join(crate::process::OBS_EXE).exists())?;
    Some(ObsInstall {
        version: file_version(&dir.join("bin").join("64bit").join(crate::process::OBS_EXE)),
        plugins: list_plugins(&dir),
        install_dir: dir,
    })
}
