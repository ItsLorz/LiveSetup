//! Connexion Twitch facultative (alertes de follow), carte « Tes Alertes & Chatbox ».
//! La page ne reçoit que le code à vérifier et le nom de la chaîne, jamais un jeton. La page
//! d'autorisation s'ouvre dans le navigateur par défaut, jamais dans la fenêtre de LiveSetup.

use crate::{blocking, e, R};
use livesetup_core::paths::AppPaths;
use livesetup_core::twitch::{self, Poll};
use livesetup_core::{external, process, util};
use serde::Serialize;
use std::sync::Mutex;

/// Demande en cours : code secret de l'appareil, gardé côté Rust, et page d'autorisation.
static PENDING: Mutex<Option<(String, String)>> = Mutex::new(None);

#[derive(Serialize)]
pub struct FollowState {
    /// Cette version de LiveSetup sait se connecter à Twitch.
    available: bool,
    login: Option<String>,
    expired: bool,
    /// Le programme de fond, qui surveille les follows, tourne.
    daemon_running: bool,
    /// Follows relus avec succès il y a moins d'une minute.
    watching: bool,
}

#[derive(Serialize)]
pub struct Code {
    code: String,
    interval: u64,
    expires_in: u64,
}

#[tauri::command]
pub async fn twitch_state() -> R<FollowState> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let api = twitch::api();
        let s = api.as_ref().and_then(|a| twitch::load(&app, &a.client_id));
        Ok(FollowState {
            available: api.is_some(),
            expired: s.as_ref().is_some_and(|s| s.expired),
            login: s.map(|s| s.login),
            daemon_running: !process::daemon_pids().is_empty(),
            watching: twitch::last_ok(&app).is_some_and(|t| util::now_unix().saturating_sub(t) < 60),
        })
    })
    .await
}

#[tauri::command]
pub async fn twitch_start() -> R<Code> {
    blocking(|| {
        let api = twitch::api().ok_or("La connexion Twitch n'est pas disponible dans cette version.")?;
        let d = api.start().map_err(e)?;
        *PENDING.lock().map_err(e)? = Some((d.device_code, d.url.clone()));
        external::open_url(&d.url).map_err(e)?;
        Ok(Code { code: d.user_code, interval: d.interval, expires_in: d.expires_in })
    })
    .await
}

/// Rouvre la page d'autorisation de la demande en cours (onglet fermé, mauvais navigateur…).
#[tauri::command]
pub async fn twitch_reopen() -> R<()> {
    blocking(|| {
        let url = PENDING.lock().map_err(e)?.as_ref().map(|(_, u)| u.clone()).ok_or("Demande annulée.")?;
        external::open_url(&url).map_err(e)
    })
    .await
}

/// `None` : pas encore accepté. Sinon, la chaîne connectée.
#[tauri::command]
pub async fn twitch_poll() -> R<Option<String>> {
    blocking(|| {
        let api = twitch::api().ok_or("indisponible")?;
        let code = PENDING.lock().map_err(e)?.as_ref().map(|(c, _)| c.clone()).ok_or("Demande annulée.")?;
        let Poll::Done(s) = api.poll(&code).map_err(e)? else { return Ok(None) };
        // Annulé pendant l'appel : on ne garde rien.
        if PENDING.lock().map_err(e)?.take().map(|(c, _)| c) != Some(code) {
            api.revoke(&s);
            return Err("Demande annulée.".into());
        }
        let app = AppPaths::detect().map_err(e)?;
        app.ensure().map_err(e)?;
        twitch::save(&app, &s).map_err(e)?;
        Ok(Some(s.login.clone()))
    })
    .await
}

#[tauri::command]
pub fn twitch_cancel() {
    if let Ok(mut p) = PENDING.lock() {
        *p = None;
    }
}

/// Efface la connexion de ce PC, puis retire l'autorisation chez Twitch si Internet répond.
#[tauri::command]
pub async fn twitch_disconnect() -> R<()> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let old = twitch::api().and_then(|a| twitch::load(&app, &a.client_id).map(|s| (a, s)));
        twitch::forget(&app).map_err(e)?;
        if let Some((api, s)) = old.filter(|(_, s)| !s.expired) {
            api.revoke(&s);
        }
        Ok(())
    })
    .await
}
