//! Copie d'une clé de stream dans le presse-papiers, sans passer par la page.
//!
//! La clé ne quitte pas Rust : l'interface web demande la copie et ne reçoit que « fait ». Trois
//! précautions, pour une valeur qui donne le contrôle d'une chaîne :
//! - exclue de l'historique du presse-papiers (Win + V) et de sa synchronisation entre PC. Formats
//!   documentés par Microsoft : `ExcludeClipboardContentFromMonitorProcessing`,
//!   `CanIncludeInClipboardHistory`, `CanUploadToCloudClipboard` ;
//! - effacée après [`KEEP`], sauf si l'utilisateur a copié autre chose entre-temps ;
//! - jamais écrite dans un message d'erreur.

use crate::R;
use std::time::Duration;

/// Temps laissé pour coller.
pub const KEEP: Duration = Duration::from_secs(60);

#[cfg(windows)]
mod win {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    struct Open;
    impl Open {
        /// Le presse-papiers peut être tenu un instant par une autre application : quelques essais.
        fn new(owner: isize) -> Option<Open> {
            for _ in 0..10 {
                if unsafe { OpenClipboard(HWND(owner as *mut _)) }.is_ok() {
                    return Some(Open);
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            None
        }
    }
    impl Drop for Open {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    /// Donne `bytes` au presse-papiers, qui en devient propriétaire (libéré ici si refusé).
    unsafe fn put(format: u32, bytes: &[u8]) -> windows::core::Result<()> {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            let err = windows::core::Error::from_win32();
            let _ = GlobalFree(mem);
            return Err(err);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(mem);
        SetClipboardData(format, HANDLE(mem.0)).map(|_| ()).inspect_err(|_| {
            let _ = GlobalFree(mem);
        })
    }

    /// Place `text` et renvoie le numéro d'ordre du presse-papiers juste après.
    pub fn set(owner: isize, text: &str) -> Option<u32> {
        let wide: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        let open = Open::new(owner)?;
        // SAFETY : presse-papiers ouvert par ce fil, mémoire allouée et transmise selon la
        // documentation de SetClipboardData.
        unsafe {
            EmptyClipboard().ok()?;
            // Marqueurs d'abord : si l'un d'eux est refusé, le texte n'est pas copié du tout.
            let mark = |name: PCWSTR| match RegisterClipboardFormatW(name) {
                0 => None,
                f => put(f, &0u32.to_le_bytes()).ok(),
            };
            mark(w!("ExcludeClipboardContentFromMonitorProcessing"))?;
            mark(w!("CanIncludeInClipboardHistory"))?;
            mark(w!("CanUploadToCloudClipboard"))?;
            put(CF_UNICODETEXT, &wide).ok()?;
        }
        drop(open);
        Some(unsafe { GetClipboardSequenceNumber() })
    }

    pub fn clear_if(owner: isize, seq: u32) {
        if unsafe { GetClipboardSequenceNumber() } != seq {
            return; // l'utilisateur a copié autre chose
        }
        if let Some(_open) = Open::new(owner) {
            unsafe {
                let _ = EmptyClipboard();
            }
        }
    }
}

/// Copie `secret`, puis l'efface du presse-papiers après [`KEEP`]. `owner` : fenêtre de LiveSetup.
#[cfg(windows)]
pub fn copy_secret(owner: isize, secret: &str) -> R<()> {
    let seq = win::set(owner, secret).ok_or("Copie impossible pour le moment : réessaie dans un instant.")?;
    std::thread::spawn(move || {
        std::thread::sleep(KEEP);
        win::clear_if(owner, seq);
    });
    Ok(())
}
#[cfg(not(windows))]
pub fn copy_secret(_: isize, _: &str) -> R<()> {
    Err("disponible sous Windows uniquement".into())
}

/// Fenêtre de LiveSetup, propriétaire du presse-papiers le temps de la copie.
pub fn owner(window: &tauri::WebviewWindow) -> R<isize> {
    #[cfg(windows)]
    return window.hwnd().map(|h| h.0 as isize).map_err(crate::e);
    #[cfg(not(windows))]
    {
        let _ = window;
        Ok(0)
    }
}
