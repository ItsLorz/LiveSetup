//! Alertes de dons : connexion à StreamElements ou Streamlabs en copiant le jeton affiché par leur site.
//!
//! La page ne voit jamais le jeton. Après « Connecter », LiveSetup ouvre la page officielle et attend une
//! copie : le presse-papiers n'est lu que pendant cette attente, seulement quand il change, et tout ce
//! qui n'est pas un jeton du service demandé est ignoré ([`tips::recognize`]). Le jeton est vérifié auprès
//! du service, chiffré, puis effacé du presse-papiers. L'écoute se fait dans `livesetup-daemon`.

use crate::{blocking, e, R};
use livesetup_core::external;
use livesetup_core::paths::AppPaths;
use livesetup_core::tips::{self, Provider};
use livesetup_core::{process, util};
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Temps laissé pour se connecter au site et copier.
const WAIT: Duration = Duration::from_secs(300);

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

fn provider(id: &str) -> R<Provider> {
    Provider::parse(id).ok_or_else(|| "service inconnu".into())
}

/// Page où le jeton se copie.
fn page(p: Provider) -> &'static str {
    match p {
        Provider::StreamElements => "https://streamelements.com/dashboard/account/channels",
        Provider::Streamlabs => "https://streamlabs.com/dashboard#/settings/api-settings",
    }
}

#[derive(Serialize)]
pub struct TipState {
    id: &'static str,
    label: &'static str,
    connected: bool,
    /// Le service ne veut plus du jeton : à reconnecter.
    denied: bool,
    /// Écoute confirmée il y a moins de deux minutes.
    watching: bool,
}

#[derive(Serialize)]
pub struct TipsState {
    services: Vec<TipState>,
    daemon_running: bool,
}

#[tauri::command]
pub async fn tips_state() -> R<TipsState> {
    blocking(|| {
        let app = app()?;
        let now = util::now_unix();
        let services = Provider::ALL
            .into_iter()
            .map(|p| {
                let connected = tips::connected(&app, p);
                let recent = tips::last_ok(&app, p).is_some_and(|t| now.saturating_sub(t) < 120);
                TipState { id: p.id(), label: p.label(), connected, denied: connected && tips::denied(&app, p), watching: connected && recent }
            })
            .collect();
        Ok(TipsState { services, daemon_running: !process::daemon_pids().is_empty() })
    })
    .await
}

/// Vérifie auprès du service, puis enregistre.
fn adopt(app: &AppPaths, p: Provider, token: &str) -> R<()> {
    tips::check_form(p, token)?;
    match tips::check(p, token.trim()) {
        Ok(()) => tips::save(app, p, token).map_err(e),
        Err(tips::Fail::Denied) => Err(format!("{} refuse ce jeton : recopie-le depuis la page.", p.label())),
        Err(tips::Fail::Other(_)) => Err(format!("{} ne répond pas : vérifie ta connexion Internet, puis réessaie.", p.label())),
    }
}

/// Attente en cours : une nouvelle demande, ou une annulation, met fin à la précédente.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Ouvre la page du service et attend que l'utilisateur y copie son jeton. `false` : annulé ou trop long.
#[tauri::command]
pub async fn tips_connect(window: tauri::WebviewWindow, service: String) -> R<bool> {
    let owner = crate::clipboard::owner(&window)?;
    blocking(move || {
        let (app, p) = (app()?, provider(&service)?);
        let me = WAITING.fetch_add(1, Ordering::SeqCst) + 1;
        // Ce qui a été copié avant ce clic n'est jamais lu.
        let mut seen = crate::clipboard::sequence();
        external::open_url(page(p)).map_err(e)?;
        let end = Instant::now() + WAIT;
        while WAITING.load(Ordering::SeqCst) == me && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(400));
            let now = crate::clipboard::sequence();
            if now == seen {
                continue;
            }
            seen = now;
            let Some(token) = crate::clipboard::read(owner).filter(|t| tips::recognize(t) == Some(p)) else { continue };
            adopt(&app, p, &token)?;
            crate::clipboard::clear_if(owner, now);
            return Ok(true);
        }
        Ok(false)
    })
    .await
}

#[tauri::command]
pub fn tips_cancel() {
    WAITING.fetch_add(1, Ordering::SeqCst);
}

/// Jeton collé à la main (« Overlay Token » de StreamElements, ou copie non reconnue).
#[tauri::command]
pub async fn tips_set_token(service: String, token: String) -> R<()> {
    blocking(move || {
        WAITING.fetch_add(1, Ordering::SeqCst);
        adopt(&app()?, provider(&service)?, &token)
    })
    .await
}

#[tauri::command]
pub async fn tips_forget(service: String) -> R<()> {
    blocking(move || tips::forget(&app()?, provider(&service)?).map_err(e)).await
}

#[tauri::command]
pub fn tips_open_page(service: String) -> R<()> {
    external::open_url(page(provider(&service)?)).map_err(e)
}
