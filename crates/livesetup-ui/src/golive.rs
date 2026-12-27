//! « Lancer mon live » : ouvre OBS sur la configuration de LiveSetup et reprend la clé TikTok du jour.
//!
//! La page ne voit jamais la clé. Après « Récupérer ma clé », LiveSetup ouvre TikTok LIVE Producer et
//! attend les deux copies : le presse-papiers n'est lu que pendant cette attente, seulement quand il
//! change, et tout ce qui n'est ni l'URL ni la clé de TikTok est ignoré
//! ([`destination::recognize_tiktok`]). Rien n'est mis à l'antenne ici : c'est `live_stream`, après clic.

use crate::{blocking, e, R};
use livesetup_core::destination::{self, TiktokCopy};
use livesetup_core::hotkeys::Action;
use livesetup_core::inject::load_auto_context;
use livesetup_core::paths::AppPaths;
use livesetup_core::{external, live, secrets};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::Emitter;

/// Temps laissé pour se connecter à TikTok, remplir le titre et copier.
const WAIT: Duration = Duration::from_secs(600);

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

#[derive(Serialize)]
pub struct Ready {
    /// Un live tourne déjà : rien n'a été changé dans OBS.
    streaming: bool,
    /// Écran d'attente affiché, s'il existe.
    scene: Option<String>,
}

/// OBS ouvert sur notre collection, écran « Le live commence » affiché. En plein live, ne touche à rien.
#[tauri::command]
pub async fn golive_prepare() -> R<Ready> {
    blocking(|| {
        let app = app()?;
        let mut c = crate::tiktok::obs_ready(&app)?;
        let lost = |_| "OBS ne répond plus : attends qu'il soit complètement ouvert, puis réessaie.".to_string();
        if c.is_streaming().map_err(lost)? {
            return Ok(Ready { streaming: true, scene: None });
        }
        let known = load_auto_context(&app).ok().flatten().map(|a| a.scenes).unwrap_or_default();
        let scene = live::resolve_scene(Action::Starting, &known, &c.scene_names().map_err(lost)?);
        if let Some(s) = &scene {
            c.set_program_scene(s).map_err(lost)?;
        }
        Ok(Ready { streaming: false, scene })
    })
    .await
}

/// Attente en cours : une nouvelle demande, ou une annulation, met fin à la précédente.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Ouvre TikTok LIVE Producer et attend l'URL du serveur et la clé, copiées dans n'importe quel ordre.
/// Chaque copie reconnue est annoncée à la page (`tiktok-key` : `server` ou `key`, jamais la valeur).
/// `false` : annulé ou trop long.
#[tauri::command]
pub async fn tiktok_key_wait(window: tauri::WebviewWindow) -> R<bool> {
    let owner = crate::clipboard::owner(&window)?;
    let win = window.clone();
    let ok = blocking(move || {
        let app = app()?;
        let me = WAITING.fetch_add(1, Ordering::SeqCst) + 1;
        // Ce qui a été copié avant ce clic n'est jamais lu.
        let mut seen = crate::clipboard::sequence();
        external::open_url(crate::easy::TIKTOK_PRODUCER).map_err(e)?;
        let (mut server, mut key) = (None, None);
        let end = Instant::now() + WAIT;
        while WAITING.load(Ordering::SeqCst) == me && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(250));
            let now = crate::clipboard::sequence();
            if now == seen {
                continue;
            }
            seen = now;
            let Some(found) = crate::clipboard::read(owner).and_then(|t| destination::recognize_tiktok(&t)) else { continue };
            match found {
                TiktokCopy::Server(s) => server = Some(s),
                TiktokCopy::Key(k) => key = Some(k),
                TiktokCopy::Both(s, k) => (server, key) = (Some(s), Some(k)),
            }
            for (name, got) in [("server", server.is_some()), ("key", key.is_some())] {
                if got {
                    let _ = win.emit("tiktok-key", name);
                }
            }
            if let (Some(s), Some(k)) = (&server, &key) {
                destination::check_tiktok(s, k)?;
                let dir = secrets::dir(&app);
                std::fs::create_dir_all(&dir).map_err(e)?;
                secrets::store(&dir, crate::easy::TIKTOK_SERVER, s).map_err(e)?;
                secrets::store(&dir, crate::easy::TIKTOK_KEY, k).map_err(e)?;
                crate::clipboard::clear_if(owner, now);
                return Ok(true);
            }
        }
        Ok(false)
    })
    .await?;
    if ok {
        // La suite se passe ici : LiveSetup revient devant le navigateur.
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(ok)
}

#[tauri::command]
pub fn tiktok_key_cancel() {
    WAITING.fetch_add(1, Ordering::SeqCst);
}
