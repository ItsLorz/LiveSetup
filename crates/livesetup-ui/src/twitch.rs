//! Compte Twitch lié (facultatif) : étape « Comptes », accueil (titre et catégorie), « Mon espace ».
//! La page ne reçoit que le code à vérifier, le nom, la photo, le nombre de followers, le titre et la
//! catégorie : jamais un jeton, ni la clé de stream, qui va droit au stockage chiffré. La page
//! d'autorisation s'ouvre dans le navigateur par défaut, jamais dans la fenêtre de LiveSetup.

use crate::{blocking, daemon_exe, e, easy, R};
use livesetup_core::paths::AppPaths;
use livesetup_core::twitch::{self, Api, Category, Channel, Poll};
use livesetup_core::{destination, external, inject, process, secrets, util};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Demande en cours : code secret de l'appareil, gardé côté Rust, et page d'autorisation.
static PENDING: Mutex<Option<(String, String)>> = Mutex::new(None);

#[derive(Serialize)]
pub struct FollowState {
    /// Cette version de LiveSetup sait se connecter à Twitch.
    available: bool,
    login: Option<String>,
    expired: bool,
    /// Clé, titre et catégorie autorisés (compte lié ou relié depuis la version 2.0).
    can_manage: bool,
    /// D'où vient la clé de stream enregistrée : `auto` (Twitch), `manual` (collée), ou aucune.
    key: Option<&'static str>,
    /// Dernier total de followers connu du compte lié.
    followers: Option<u64>,
    /// Le programme de fond, qui surveille les follows, tourne.
    daemon_running: bool,
    /// Follows relus avec succès il y a moins d'une minute.
    watching: bool,
}

// ── Clé de stream ───────────────────────────────────────────────────────────

/// Présent : la clé enregistrée vient de Twitch, et suit donc le compte lié.
fn key_mark(app: &AppPaths) -> std::path::PathBuf {
    app.state_dir.join("twitch-key.auto")
}
/// La clé vient d'être collée ou effacée à la main : elle ne suit plus le compte lié.
pub(crate) fn key_is_manual(app: &AppPaths) {
    let _ = std::fs::remove_file(key_mark(app));
}
fn fetch_key(app: &AppPaths, api: &Api) -> R<()> {
    let key = twitch::manage(app, api, |s| api.stream_key(s)).map_err(e)?;
    destination::check_twitch_key(&key)?;
    let dir = secrets::dir(app);
    std::fs::create_dir_all(&dir).map_err(e)?;
    secrets::store(&dir, easy::TWITCH_KEY, &key).map_err(e)?;
    util::write_atomic(&key_mark(app), b"").map_err(e)
}

/// Clé à jour avant un live : elle a pu être changée sur Twitch. Une clé collée à la main est gardée.
/// `false` : rien à faire (compte non lié, ou clé choisie par l'utilisateur).
#[tauri::command]
pub async fn twitch_key() -> R<bool> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let Some(api) = twitch::api() else { return Ok(false) };
        let st = state(&app);
        if !st.can_manage || st.key == Some("manual") {
            return Ok(false);
        }
        fetch_key(&app, &api).map(|_| true)
    })
    .await
}

// ── Titre et catégorie ──────────────────────────────────────────────────────

fn manage<T>(f: impl FnOnce(&AppPaths, &Api) -> livesetup_core::error::Result<T>) -> R<T> {
    let app = AppPaths::detect().map_err(e)?;
    let api = twitch::api().ok_or("indisponible")?;
    f(&app, &api).map_err(e)
}

#[tauri::command]
pub async fn twitch_channel() -> R<Channel> {
    blocking(|| manage(|app, api| twitch::manage(app, api, |s| api.channel(s)))).await
}

/// Titre : 1 à 140 caractères sur une ligne. `category` : identifiant donné par Twitch, ou vide.
fn check_title(title: &str, category: &str) -> R<String> {
    let t = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() {
        return Err("Écris un titre : c'est ce que tes viewers lisent en premier.".into());
    }
    if t.chars().count() > 140 {
        return Err("Titre trop long : 140 caractères au maximum.".into());
    }
    if category.len() > 20 || !category.chars().all(|c| c.is_ascii_digit()) {
        return Err("Catégorie inconnue : choisis-la dans la liste.".into());
    }
    Ok(t)
}

#[tauri::command]
pub async fn twitch_set_channel(title: String, category: String) -> R<()> {
    blocking(move || {
        let t = check_title(&title, &category)?;
        manage(|app, api| twitch::manage(app, api, |s| api.set_channel(s, &t, &category))).map_err(|m| if m.contains("code 400") { "Twitch refuse ce titre : change quelques mots, puis réessaie.".into() } else { m })
    })
    .await
}

#[tauri::command]
pub async fn twitch_categories(query: String) -> R<Vec<Category>> {
    let q: String = query.trim().chars().take(60).collect();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    blocking(move || manage(|app, api| twitch::manage(app, api, |s| api.categories(s, &q)))).await
}

#[derive(Serialize)]
pub struct Code {
    code: String,
    interval: u64,
    expires_in: u64,
}

fn watching(app: &AppPaths) -> bool {
    twitch::last_ok(app).is_some_and(|t| util::now_unix().saturating_sub(t) < 60)
}

fn state(app: &AppPaths) -> FollowState {
    let api = twitch::api();
    let s = api.as_ref().and_then(|a| twitch::load(app, &a.client_id));
    FollowState {
        available: api.is_some(),
        expired: s.as_ref().is_some_and(|s| s.expired),
        can_manage: s.as_ref().is_some_and(|s| s.can_manage()),
        key: easy::has(app, easy::TWITCH_KEY).then(|| if key_mark(app).exists() { "auto" } else { "manual" }),
        followers: s.as_ref().and_then(|s| twitch::total(app, s)),
        login: s.map(|s| s.login),
        daemon_running: !process::daemon_pids().is_empty(),
        watching: watching(app),
    }
}

#[tauri::command]
pub async fn twitch_state() -> R<FollowState> {
    blocking(|| Ok(state(&AppPaths::detect().map_err(e)?))).await
}

/// Le programme de fond a tourné depuis l'ouverture de l'interface.
static DAEMON_SEEN: AtomicBool = AtomicBool::new(false);

/// Démarrer le programme de fond ? Une fois au plus par ouverture : s'il a tourné puis s'est arrêté, c'est
/// que l'utilisateur l'a voulu (« Arrêter LiveSetup en arrière-plan »).
fn start_daemon(seen: &AtomicBool, running: bool, needed: impl Fn() -> bool) -> bool {
    let start = !running && !seen.load(Ordering::Relaxed) && needed();
    if running || start {
        seen.store(true, Ordering::Relaxed);
    }
    start
}

/// Total de followers à jour. OBS ouvert directement, sans passer par LiveSetup : le programme de fond ne
/// tourne pas et rien ne suit les followers. On le démarre, si OBS a déjà été préparé par LiveSetup.
#[tauri::command]
pub async fn twitch_sync() -> R<FollowState> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let Some(api) = twitch::api() else { return Ok(state(&app)) };
        if twitch::load(&app, &api.client_id).is_none_or(|s| s.expired) {
            return Ok(state(&app));
        }
        let prepared = || inject::load_auto_context(&app).ok().flatten().is_some();
        let running = !process::daemon_pids().is_empty();
        if start_daemon(&DAEMON_SEEN, running, || prepared() && !process::obs_pids().is_empty()) {
            if let Some(exe) = daemon_exe().filter(|p| p.exists()) {
                process::spawn_detached(&exe).map_err(e)?;
            }
        }
        if !watching(&app) {
            twitch::refresh_total(&app, &api).map_err(e)?;
        }
        Ok(state(&app))
    })
    .await
}

#[derive(Serialize)]
pub struct Identity {
    name: String,
    /// Image d'origine : la page la recadre et l'allège comme une photo choisie à la main.
    picture: Vec<u8>,
}

/// Nom et photo du compte lié, pour le profil LiveSetup.
#[tauri::command]
pub async fn twitch_identity() -> R<Identity> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let api = twitch::api().ok_or("indisponible")?;
        let (name, picture) = twitch::identity(&app, &api).map_err(e)?;
        Ok(Identity { name, picture })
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
        // Compte lié : sa clé arrive avec. Un échec ne bloque rien, « Lancer mon live » réessaie.
        let _ = fetch_key(&app, &api);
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

/// Efface la connexion de ce PC (et la clé qui en venait), puis retire l'autorisation chez Twitch si Internet répond.
#[tauri::command]
pub async fn twitch_disconnect() -> R<()> {
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        let old = twitch::api().and_then(|a| twitch::load(&app, &a.client_id).map(|s| (a, s)));
        twitch::forget(&app).map_err(e)?;
        if key_mark(&app).exists() {
            secrets::remove(&secrets::dir(&app), easy::TWITCH_KEY).map_err(e)?;
            key_is_manual(&app);
        }
        if let Some((api, s)) = old.filter(|(_, s)| !s.expired) {
            api.revoke(&s);
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_cleaned_and_bounded() {
        assert_eq!(check_title("  Ranked\n jusqu'à  Radiant ", "516575").unwrap(), "Ranked jusqu'à Radiant");
        assert!(check_title(&"é".repeat(140), "").is_ok() && check_title(&"é".repeat(141), "").is_err());
        assert!(check_title(" \n ", "").is_err() && check_title("x", "1&title=y").is_err());
    }

    /// Une clé collée à la main n'est jamais prise pour une clé reçue de Twitch.
    #[test]
    fn key_origin_is_known() {
        let app = AppPaths::at(&std::env::temp_dir().join(format!("ls-twk-{}", util::short_id())));
        app.ensure().unwrap();
        assert_eq!(state(&app).key, None);
        secrets::store(&secrets::dir(&app), easy::TWITCH_KEY, "live_1_x").unwrap();
        assert_eq!(state(&app).key, Some("manual"));
        util::write_atomic(&key_mark(&app), b"").unwrap();
        assert_eq!(state(&app).key, Some("auto"));
        key_is_manual(&app);
        assert_eq!(state(&app).key, Some("manual"));
    }

    #[test]
    fn daemon_is_started_once_and_never_against_the_user() {
        let seen = AtomicBool::new(false);
        assert!(!start_daemon(&seen, false, || false), "OBS fermé");
        assert!(start_daemon(&seen, false, || true), "OBS ouvert");
        assert!(!start_daemon(&seen, false, || true), "arrêté ensuite par l'utilisateur");
        let seen = AtomicBool::new(false);
        assert!(!start_daemon(&seen, true, || true), "déjà lancé");
        assert!(!start_daemon(&seen, false, || true), "puis arrêté");
    }
}
