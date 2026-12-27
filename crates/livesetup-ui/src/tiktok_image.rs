//! Fenêtre « Image pour TikTok » : l'image 9:16 d'OBS dans une fenêtre, pour les comptes à qui TikTok
//! refuse encore la caméra virtuelle. Dans LIVE Studio : « Ajouter une source » → « Capture de fenêtre ».
//!
//! C'est un second `LiveSetup.exe --image-tiktok` : l'image continue quand LiveSetup est fermé. Il lit la
//! caméra virtuelle d'OBS, la même qu'en temps normal : « TikTok » et « Twitch + TikTok » marchent donc
//! pareil. Il se ferme tout seul après OBS.

use crate::R;
use livesetup_core::process;
use std::time::Duration;
use tauri::Manager;

pub const ARG: &str = "--image-tiktok";
/// Nom affiché dans la liste des fenêtres de TikTok LIVE Studio.
pub const TITLE: &str = "Image pour TikTok (LiveSetup)";
/// Taille de l'image, en pixels réels, celle d'un live TikTok. Elle dépasse un écran 1080p : la capture
/// reprend quand même la fenêtre entière (✅ essayé avec la capture de fenêtre d'OBS 33).
const SIZE: (u32, u32) = (1080, 1920);

#[cfg(windows)]
fn is_open() -> bool {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    // SAFETY : simple recherche par titre ; la chaîne vit le temps de l'appel.
    unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }.is_ok_and(|h| !h.0.is_null())
}
#[cfg(not(windows))]
fn is_open() -> bool {
    false
}

/// Derrière toutes les autres fenêtres, sans la rendre active.
#[cfg(windows)]
fn to_back(w: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, HWND_BOTTOM, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE};
    let Ok(h) = w.hwnd() else { return };
    // SAFETY : fenêtre de ce processus ; ni position ni taille ne sont lues.
    let _ = unsafe { SetWindowPos(HWND(h.0), HWND_BOTTOM, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) };
}
#[cfg(not(windows))]
fn to_back(_: &tauri::WebviewWindow) {}

/// Ouvre la fenêtre si elle ne l'est pas déjà, et attend qu'elle existe : LIVE Studio doit la voir.
pub fn open() -> R<()> {
    if is_open() {
        return Ok(());
    }
    const FAILED: &str = "La fenêtre « Image pour TikTok » ne s'est pas ouverte : réessaie.";
    std::env::current_exe().and_then(|exe| std::process::Command::new(exe).arg(ARG).spawn()).map_err(|_| FAILED)?;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(150));
        if is_open() {
            return Ok(());
        }
    }
    Err(FAILED.into())
}

/// Corps du second processus. Renvoie son code de sortie.
pub fn run(context: tauri::Context) -> i32 {
    let done = tauri::Builder::default()
        .setup(|app| {
            let w = tauri::WebviewWindowBuilder::new(app, "tiktok-image", tauri::WebviewUrl::App("tiktok-image.html".into()))
                .title(TITLE)
                // Profil à part : ces réglages du navigateur ne concernent que cette fenêtre.
                .data_directory(app.path().app_local_data_dir()?.join("image-tiktok"))
                // Cachée derrière un jeu, Chromium cesserait de dessiner : l'image se figerait sur TikTok.
                // Caméra acceptée d'office : la page est la nôtre et n'ouvre que celle d'OBS.
                .additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --use-fake-ui-for-media-stream")
                .decorations(false)
                .shadow(false)
                .resizable(false)
                .minimizable(false)
                .maximizable(false)
                // Pas de bouton dans la barre des tâches : un clic dessus la réduirait, et couperait l'image.
                .skip_taskbar(true)
                .focused(false)
                .visible(false)
                .background_color(tauri::window::Color(0, 0, 0, 0xFF))
                .build()?;
            w.set_size(tauri::PhysicalSize::new(SIZE.0, SIZE.1))?;
            // En haut à droite de l'écran principal, derrière les autres fenêtres : elle n'a pas à être vue.
            if let Some(m) = w.primary_monitor()? {
                w.set_position(tauri::PhysicalPosition::new(m.position().x + m.size().width.saturating_sub(SIZE.0) as i32, m.position().y))?;
            }
            w.show()?;
            to_back(&w);
            std::thread::spawn(|| {
                let mut gone = 0;
                while gone < 3 {
                    std::thread::sleep(Duration::from_secs(10));
                    gone = if process::obs_pids().is_empty() { gone + 1 } else { 0 };
                }
                std::process::exit(0);
            });
            Ok(())
        })
        .run(context);
    i32::from(done.is_err())
}
