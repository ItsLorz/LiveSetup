//! Démarrage automatique du daemon avec Windows (clé utilisateur, aucun droit admin) :
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` → valeur `LiveSetup`.

use crate::error::{Error, Result};
use std::path::Path;

pub const VALUE_NAME: &str = "LiveSetup";

/// Commande enregistrée (chemin du daemon entre guillemets), si présente.
pub fn current() -> Option<String> {
    #[cfg(windows)]
    {
        win::get()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

pub fn is_enabled_for(exe: &Path) -> bool {
    current().map(|c| c.trim_matches('"').eq_ignore_ascii_case(&exe.to_string_lossy())).unwrap_or(false)
}

/// Active (`Some(exe)`) ou retire (`None`) le démarrage automatique.
pub fn set(exe: Option<&Path>) -> Result<()> {
    #[cfg(windows)]
    {
        win::set(exe.map(|p| format!("\"{}\"", p.display())))
    }
    #[cfg(not(windows))]
    {
        let _ = exe;
        Err(Error::Other("démarrage automatique : Windows uniquement".into()))
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_SZ, RRF_RT_REG_SZ,
    };

    const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn get() -> Option<String> {
        let name = wide(VALUE_NAME);
        let mut buf = [0u16; 1024];
        let mut size = (buf.len() * 2) as u32;
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, RUN, PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size))
        };
        r.is_ok().then(|| crate::process::wide_to_string(&buf)).filter(|s| !s.is_empty())
    }

    pub fn set(cmd: Option<String>) -> Result<()> {
        let name = wide(VALUE_NAME);
        unsafe {
            let mut key = HKEY::default();
            RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, KEY_SET_VALUE, &mut key).ok().map_err(|e| Error::Other(format!("registre : {e}")))?;
            let r = match cmd {
                Some(c) => {
                    let data = wide(&c);
                    let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
                    RegSetValueExW(key, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes))
                }
                None => match RegDeleteValueW(key, PCWSTR(name.as_ptr())) {
                    e if e == ERROR_FILE_NOT_FOUND => Default::default(),
                    e => e,
                },
            };
            let _ = RegCloseKey(key);
            r.ok().map_err(|e| Error::Other(format!("registre : {e}")))
        }
    }
}
