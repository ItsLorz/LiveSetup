//! Détection du changement de fenêtre au premier plan **par événement** (SetWinEventHook,
//! EVENT_SYSTEM_FOREGROUND, hors-processus) : aucun polling ⇒ 0 % CPU entre deux Alt-Tab.
//! Le callback est appelé par la boucle de messages du thread qui a installé le hook.

use crate::engine::Event;
use std::cell::RefCell;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

static TX: OnceLock<Sender<Event>> = OnceLock::new();

thread_local! {
    static LAST: RefCell<(String, String)> = const { RefCell::new((String::new(), String::new())) };
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    pub fn describe(hwnd: HWND) -> Option<(String, String)> {
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        let path = livesetup_core::process::exe_path_of(pid)?;
        let exe = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
        Some((exe, String::from_utf16_lossy(&buf[..n.max(0) as usize])))
    }

    pub fn emit(hwnd: HWND) {
        let Some((exe, title)) = describe(hwnd) else { return };
        let changed = LAST.with(|l| {
            let mut l = l.borrow_mut();
            if l.0 == exe && l.1 == title {
                false
            } else {
                *l = (exe.clone(), title.clone());
                true
            }
        });
        if changed {
            if let Some(tx) = TX.get() {
                let _ = tx.send(Event::Foreground { exe, title });
            }
        }
    }

    unsafe extern "system" fn on_event(_h: HWINEVENTHOOK, _ev: u32, hwnd: HWND, id_object: i32, _id_child: i32, _thread: u32, _time: u32) {
        if id_object == 0 {
            // OBJID_WINDOW
            emit(hwnd);
        }
    }

    pub fn install() -> bool {
        let h = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
        // État initial.
        emit(unsafe { GetForegroundWindow() });
        !h.0.is_null()
    }
}

/// Installe le hook (à appeler depuis le thread qui exécute la boucle de messages).
pub fn install(tx: Sender<Event>) -> bool {
    let _ = TX.set(tx);
    #[cfg(windows)]
    {
        win::install()
    }
    #[cfg(not(windows))]
    {
        false
    }
}
