//! Copie d'une clé de stream dans le presse-papiers, sans passer par la page (et lecture du jeton que
//! l'utilisateur vient de copier, pour les alertes de dons : voir `tips.rs`).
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
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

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

    pub fn sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    /// Texte copié, s'il est court : un jeton tient en quelques centaines de caractères.
    pub fn read(owner: isize) -> Option<String> {
        let _open = Open::new(owner)?;
        // SAFETY : la poignée reste au presse-papiers, ouvert pendant toute la lecture ; la taille lue
        // est celle que Windows donne pour ce bloc.
        unsafe {
            let mem = HGLOBAL(GetClipboardData(CF_UNICODETEXT).ok()?.0);
            let len = GlobalSize(mem) / 2;
            let p = GlobalLock(mem) as *const u16;
            if p.is_null() {
                return None;
            }
            let text = (len <= 8192).then(|| {
                let all = std::slice::from_raw_parts(p, len);
                String::from_utf16_lossy(&all[..all.iter().position(|c| *c == 0).unwrap_or(len)])
            });
            let _ = GlobalUnlock(mem);
            text
        }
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

/// Numéro d'ordre : change à chaque copie, sans rien lire.
pub fn sequence() -> u32 {
    #[cfg(windows)]
    return win::sequence();
    #[cfg(not(windows))]
    0
}
/// Texte du presse-papiers. Réservé à l'attente d'un jeton demandée par l'utilisateur (`tips.rs`).
pub fn read(owner: isize) -> Option<String> {
    #[cfg(windows)]
    return win::read(owner);
    #[cfg(not(windows))]
    {
        let _ = owner;
        None
    }
}
/// Vide le presse-papiers, sauf si autre chose a été copié depuis `seq`.
pub fn clear_if(owner: isize, seq: u32) {
    #[cfg(windows)]
    win::clear_if(owner, seq);
    #[cfg(not(windows))]
    let _ = (owner, seq);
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
