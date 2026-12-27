//! Espace Utilisateur : profil local, thème Jour / Nuit, réinitialisation.
//!
//! Contrats TypeScript de ces commandes : `docs/commands.d.ts`.
//!
//! - **Profil** : voir [`livesetup_core::profile`]. La page envoie un WebP déjà recadré ; il est
//!   revérifié et reconstruit avant d'être écrit.
//! - **Thème** : `profile.json` fait foi. Il est lu **avant** la création de la fenêtre
//!   ([`open_window`]) : couleur de fond native, barre de titre et page partent du même thème, sans
//!   éclair au démarrage.
//! - **Réinitialisation** : résumé, puis exécution seulement si le résumé est toujours exact et si la
//!   confirmation correspond au périmètre. Voir [`livesetup_core::reset`] pour ce qui est effacé.

use crate::{blocking, daemon_exe, e, R};
use livesetup_core::inject::ObsGuard;
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::profile::{self, Profile, Theme};
use livesetup_core::reset::{self, Outcome, Preview, Scope};
use livesetup_core::{autostart, detect, process, util};
use livesetup_multistream::{relay, target};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tauri::window::Color;
use tauri::{Emitter, Manager};

const RELAY_EXE: &str = "livesetup-relay.exe";

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

// ── Profil ──────────────────────────────────────────────────────────────────

#[derive(Serialize)]
pub struct ProfileView {
    /// Vide : le nom affiché suit le pseudo des overlays.
    display_name: String,
    theme: Theme,
    /// `data:image/webp;base64,…`, ou `null` : la page dessine les initiales.
    avatar: Option<String>,
    avatar_bytes: usize,
}

fn view(app: &AppPaths) -> ProfileView {
    let p = Profile::load(app);
    let a = profile::load_avatar(app);
    ProfileView {
        display_name: p.display_name,
        theme: p.theme,
        avatar_bytes: a.as_ref().map_or(0, Vec::len),
        avatar: a.map(|b| format!("data:image/webp;base64,{}", util::base64(&b))),
    }
}

#[tauri::command]
pub async fn profile_get() -> R<ProfileView> {
    blocking(|| Ok(view(&app()?))).await
}

/// Nom choisi à la main ; vide pour suivre à nouveau le pseudo des overlays.
#[tauri::command]
pub async fn profile_set_name(name: String) -> R<ProfileView> {
    blocking(move || {
        let app = app()?;
        let mut p = Profile::load(&app);
        p.display_name = profile::clean_name(&name).map_err(e)?;
        p.save(&app).map_err(e)?;
        Ok(view(&app))
    })
    .await
}

#[tauri::command]
pub async fn profile_set_avatar(webp: Vec<u8>) -> R<ProfileView> {
    blocking(move || {
        let app = app()?;
        profile::set_avatar(&app, &webp).map_err(e)?;
        Ok(view(&app))
    })
    .await
}

#[tauri::command]
pub async fn profile_remove_avatar() -> R<ProfileView> {
    blocking(|| {
        let app = app()?;
        profile::remove_avatar(&app).map_err(e)?;
        Ok(view(&app))
    })
    .await
}

// ── Thème ───────────────────────────────────────────────────────────────────

/// Fond natif de la fenêtre : la valeur `--bg` de `style.css` (contrôlé par un test).
fn background(t: Theme) -> Color {
    match t {
        Theme::Night => Color(0x0A, 0x0A, 0x12, 0xFF),
        Theme::Day => Color(0xF3, 0xF3, 0xFA, 0xFF),
    }
}
fn native(t: Theme) -> tauri::Theme {
    match t {
        Theme::Night => tauri::Theme::Dark,
        Theme::Day => tauri::Theme::Light,
    }
}
fn slug(t: Theme) -> &'static str {
    match t {
        Theme::Night => "night",
        Theme::Day => "day",
    }
}

/// Crée la fenêtre décrite dans `tauri.conf.json` (`create: false`) avec le bon thème dès la première
/// image : `theme.js`, chargé avant la feuille de style, lit `__LS_THEME`.
///
/// Pendant sa création, WebView2 peint un document vide selon le thème de **Windows**, pas celui de
/// LiveSetup : éclair sombre d'environ 150 ms en mode Jour sur un Windows sombre, une fois sur trois
/// (mesuré). La fenêtre reste donc voilée jusqu'à ce que la page soit à l'écran : voir [`page_ready`].
/// Voilée et non masquée : masquée, elle ne dessine rien et l'éclair arrive à l'ouverture.
pub fn open_window(app: &tauri::App) -> tauri::Result<()> {
    let theme = AppPaths::detect().map(|a| Profile::load(&a).theme).unwrap_or_default();
    let conf = app.config().app.windows.first().cloned().unwrap_or_default();
    let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &conf)?
        .initialization_script(format!("window.__LS_THEME = '{}'; window.__LS_QUIET = {};", slug(theme), std::env::args().any(|a| a == "--open")))
        .background_color(background(theme))
        .theme(Some(native(theme)))
        .visible(false)
        .build()?;
    veil(&window, true);
    window.show()?;
    // Page qui ne donnerait jamais signe de vie : ne pas laisser LiveSetup invisible.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        veil(&window, false);
    });
    Ok(())
}

/// Voile une fenêtre ouverte (« cloak » de Windows) : elle dessine normalement, sans être affichée.
/// En cas de refus de Windows, elle reste simplement visible.
fn veil(w: &tauri::WebviewWindow, on: bool) {
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    let Ok(h) = w.hwnd() else { return };
    let v = BOOL::from(on);
    // SAFETY : fenêtre de ce processus ; `v` est un BOOL valide le temps de l'appel, de la taille annoncée.
    let _ = unsafe { DwmSetWindowAttribute(HWND(h.0), DWMWA_CLOAK, (&raw const v).cast(), size_of::<BOOL>() as u32) };
}

/// La première image de la page est à l'écran, dans le bon thème : lever le voile.
#[tauri::command]
pub async fn page_ready(window: tauri::WebviewWindow) -> R<()> {
    veil(&window, false);
    Ok(())
}

#[tauri::command]
pub async fn theme_set(window: tauri::WebviewWindow, theme: Theme) -> R<()> {
    blocking(move || {
        let app = app()?;
        let mut p = Profile::load(&app);
        p.theme = theme;
        p.save(&app).map_err(e)?;
        let _ = window.set_background_color(Some(background(theme)));
        let _ = window.set_theme(Some(native(theme)));
        Ok(())
    })
    .await
}

// ── Réinitialisation ────────────────────────────────────────────────────────

/// Banc de test (`LIVESETUP_HOME`) : les programmes et le registre du LiveSetup réellement installé
/// ne doivent jamais être touchés. Renvoie alors le seul dossier de programmes concerné.
fn bench_dir() -> Option<PathBuf> {
    std::env::var_os("LIVESETUP_HOME")?;
    std::env::current_exe().ok()?.parent().map(PathBuf::from)
}

/// Dossier de données de la fenêtre. Au banc de test, uniquement celui qui lui est donné : jamais le
/// cache du LiveSetup installé.
fn webview_dir() -> Option<PathBuf> {
    let custom = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").map(PathBuf::from);
    if std::env::var_os("LIVESETUP_HOME").is_some() {
        return custom;
    }
    if custom.is_some() {
        return None; // dossier choisi par quelqu'un d'autre, peut-être partagé : on n'y touche pas
    }
    std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("app.livesetup.desktop"))
}

/// À appeler avant l'ouverture de la fenêtre.
pub fn purge_at_startup() {
    if let Some(d) = webview_dir() {
        reset::purge_webview(&d, Duration::from_secs(8));
    }
}

fn install_dir() -> Option<PathBuf> {
    detect::obs_install::detect().map(|i| i.install_dir)
}

/// OBS introuvable n'empêche pas d'effacer LiveSetup.
fn obs_paths() -> Option<ObsPaths> {
    ObsPaths::detect(install_dir().as_deref()).ok().filter(|o| o.config_dir.is_dir())
}

fn preview(scope: Scope) -> R<Preview> {
    let app = app()?;
    let mut p = reset::preview(scope, obs_paths().as_ref(), &app, webview_dir().as_deref()).map_err(e)?;
    if scope.livesetup && app.secrets_dir().join(format!("{}.dpapi", target::SERVICE_BACKUP)).is_file() {
        p.warnings.push("Le multistream a mis de côté ton réglage Stream d'origine. Pour le récupérer, annule et clique d'abord sur « Rétablir mon service OBS » dans Mode Avancé · Multistream.".into());
    }
    if scope.livesetup && autostart_is_ours() {
        p.warnings.push("Le lancement de LiveSetup avec Windows est désactivé.".into());
    }
    Ok(p)
}

fn autostart_is_ours() -> bool {
    match bench_dir() {
        Some(_) => daemon_exe().is_some_and(|d| autostart::is_enabled_for(&d)),
        None => autostart::current().is_some(),
    }
}

#[tauri::command]
pub async fn reset_preview(scope: Scope) -> R<Preview> {
    blocking(move || preview(scope)).await
}

/// Confirmation attendue : le mot à taper si c'est définitif, sinon la seconde pression du bouton.
fn confirmed(p: &Preview, plan_id: &str, confirm: &str) -> R<()> {
    if p.plan_id != plan_id {
        return Err("La liste a changé depuis que tu l'as lue : vérifie-la à nouveau. Rien n'a été effacé.".into());
    }
    if confirm.trim() != p.phrase.unwrap_or("double-clic") {
        return Err("Confirmation incorrecte. Rien n'a été effacé.".into());
    }
    Ok(())
}

#[derive(Serialize)]
pub struct ResetReport {
    scope: Scope,
    snapshot_id: Option<String>,
    removed: usize,
    locked: Vec<String>,
    notes: Vec<String>,
    /// LiveSetup doit redémarrer ([`reset_restart`]) pour finir d'effacer son cache.
    restart: bool,
}

static BUSY: AtomicBool = AtomicBool::new(false);

#[tauri::command]
pub async fn reset_run(window: tauri::WebviewWindow, scope: Scope, plan_id: String, confirm: String) -> R<ResetReport> {
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("Une réinitialisation est déjà en cours.".into());
    }
    let r = blocking(move || run(&window, scope, &plan_id, &confirm)).await;
    BUSY.store(false, Ordering::SeqCst);
    r
}

fn run(window: &tauri::WebviewWindow, scope: Scope, plan_id: &str, confirm: &str) -> R<ResetReport> {
    let step = |s: &str| {
        let _ = window.emit("reset-progress", s);
    };
    let app = app()?;
    confirmed(&preview(scope)?, plan_id, confirm)?;
    let install = install_dir();
    let obs = obs_paths();

    // 1. OBS, jamais pendant un live ni un enregistrement (refus dans `close_obs`).
    step("obs");
    let was_open = !process::obs_pids().is_empty();
    if was_open {
        let o = obs.as_ref().ok_or("OBS est ouvert, mais sa configuration est introuvable : ferme-le, puis réessaie.")?;
        if !process::close_obs(o, Duration::from_secs(25)).map_err(e)? {
            return Err("OBS est resté ouvert (il attend peut-être ta réponse) : ferme-le, puis réessaie. Rien n'a été effacé.".into());
        }
    }
    let r = erase(window, scope, &app, obs.as_ref(), &step);
    // Échec avant tout effacement : l'utilisateur retrouve OBS ouvert, comme avant.
    if let (Err(_), true, Some(dir)) = (&r, was_open, &install) {
        if process::obs_pids().is_empty() {
            let _ = process::reopen_obs(dir);
        }
    }
    r
}

fn erase(window: &tauri::WebviewWindow, scope: Scope, app: &AppPaths, obs: Option<&ObsPaths>, step: &dyn Fn(&str)) -> R<ResetReport> {
    // 2. Programmes de LiveSetup : relais (arrêt demandé, il ferme ses connexions), surveillance de
    //    « OBS Vertical » (se termine avec OBS), puis scènes automatiques.
    step("programs");
    let dir = bench_dir();
    let dir = dir.as_deref();
    if !process::others(RELAY_EXE, dir).is_empty() {
        relay::request_stop(app)?;
        if !process::wait_gone(RELAY_EXE, dir, Duration::from_secs(12)) {
            return Err("Le relais multistream ne s'arrête pas : arrête-le dans Mode Avancé, puis réessaie. Rien n'a été effacé.".into());
        }
    }
    if !process::wait_gone("LiveSetup.exe", dir, Duration::from_secs(6)) {
        return Err("LiveSetup est ouvert dans une autre fenêtre : ferme-la, puis réessaie. Rien n'a été effacé.".into());
    }
    if !process::stop_daemons(dir) {
        return Err("Les scènes automatiques ne s'arrêtent pas : redémarre le PC, puis réessaie. Rien n'a été effacé.".into());
    }

    let guard = || ObsGuard::System.check();
    let mut out = Outcome::default();
    if scope.obs {
        step("clean-obs");
        out = reset::reset_obs(obs.ok_or("configuration d'OBS introuvable")?, app, &guard).map_err(e)?;
    }
    if scope.livesetup {
        step("clean-app");
        if autostart_is_ours() {
            autostart::set(None).map_err(e)?;
        }
        let o = reset::reset_livesetup(obs, app, &guard).map_err(e)?;
        out.snapshot_id = None; // effacée avec l'historique
        out.removed += o.removed;
        out.locked.extend(o.locked);
        out.notes.extend(o.notes);
        step("cache");
        let _ = window.clear_all_browsing_data();
        if let Some(d) = webview_dir() {
            if let Err(err) = reset::request_webview_purge(&d) {
                out.notes.push(format!("cache de la fenêtre non effacé : {err}"));
            }
        }
    }
    Ok(ResetReport { scope, snapshot_id: out.snapshot_id, removed: out.removed, locked: out.locked, notes: out.notes, restart: scope.livesetup })
}

// ── Appels de l'installateur Windows (`installer/hooks.nsh`) ────────────────

/// Codes de sortie lus par `installer/hooks.nsh` : à garder identiques des deux côtés.
const DONE: i32 = 0;
const FAILED: i32 = 1;
const RELAY_BUSY: i32 = 2;
/// Terminé, et les scènes automatiques tournaient : l'installateur les relance après une mise à jour.
const DAEMON_WAS_ON: i32 = 3;
const OBS_OPEN: i32 = 4;

/// Avant une mise à jour ou une désinstallation. `--fermer-arriere-plan` arrête les programmes de
/// fond de **ce** dossier (jamais ceux d'une autre copie, jamais un multistream en cours) ;
/// `--effacer-donnees` efface en plus les données de LiveSetup, si la personne a coché la case.
/// `None` : lancement normal.
pub fn installer_call(args: &[String]) -> Option<i32> {
    let has = |f: &str| args.iter().any(|a| a == f);
    let erase = has("--effacer-donnees");
    if !erase && !has("--fermer-arriere-plan") {
        return None;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)) else { return Some(FAILED) };
    if !process::others(RELAY_EXE, Some(&dir)).is_empty() {
        return Some(RELAY_BUSY);
    }
    // Vérifié avant d'arrêter quoi que ce soit : un refus ne doit rien changer.
    if erase && ObsGuard::System.check().is_err() {
        return Some(OBS_OPEN);
    }
    let was_on = !process::others(process::DAEMON_EXE, Some(&dir)).is_empty();
    if was_on && !process::stop_daemons(Some(&dir)) {
        return Some(FAILED);
    }
    if erase {
        let wiped = AppPaths::detect().and_then(|a| reset::reset_livesetup(obs_paths().as_ref(), &a, &|| ObsGuard::System.check()));
        return Some(if wiped.is_ok_and(|o| o.locked.is_empty()) { DONE } else { FAILED });
    }
    Some(if was_on { DAEMON_WAS_ON } else { DONE })
}

/// Après une réinitialisation de LiveSetup : dernier passage sur ses dossiers, puis redémarrage à neuf
/// (le nouveau processus efface le cache de la fenêtre avant de l'ouvrir).
#[tauri::command]
pub async fn reset_restart(handle: tauri::AppHandle) -> R<()> {
    let marked = webview_dir().is_none_or(|d| d.join("livesetup-purge").is_file());
    if !marked {
        return Err("aucune réinitialisation à terminer".into());
    }
    blocking(|| {
        let app = AppPaths::detect().map_err(e)?;
        reset::sweep(obs_paths().as_ref(), &app).map_err(e)?;
        process::spawn_detached(&std::env::current_exe().map_err(e)?).map_err(e)
    })
    .await?;
    for w in handle.webview_windows().values() {
        let _ = w.hide();
    }
    handle.exit(0);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSS: &str = include_str!("../ui/style.css");

    /// La couleur native (visible avant la page) et celle de la page doivent être identiques, sinon la
    /// fenêtre change de teinte en s'ouvrant.
    #[test]
    fn native_background_matches_the_page() {
        for (t, sel) in [(Theme::Night, ":root"), (Theme::Day, ":root[data-theme=\"day\"]")] {
            let block = &CSS[CSS.find(&format!("{sel} {{")).or_else(|| CSS.find(&format!("{sel},"))).unwrap()..];
            let bg = block.split("--bg: ").nth(1).unwrap().split(';').next().unwrap();
            let Color(r, g, b, _) = background(t);
            assert_eq!(bg, format!("#{r:02X}{g:02X}{b:02X}"), "{t:?}");
        }
        let page = include_str!("../ui/index.html");
        assert!(page.find("theme.js").unwrap() < page.find("style.css").unwrap(), "le thème est posé avant la feuille de style");
        assert!(include_str!("../tauri.conf.json").contains("\"create\": false"), "la fenêtre est créée par open_window");
    }

    /// Une couleur de texte ou de fond figée serait illisible dans l'un des deux thèmes.
    #[test]
    fn day_theme_redefines_every_night_colour() {
        let vars = |from: usize| -> std::collections::BTreeSet<&str> {
            let b = &CSS[from..from + CSS[from..].find('}').unwrap()];
            b.split([';', '{']).filter_map(|l| l.trim().strip_prefix("--")?.split_once(':')).map(|(k, _)| k).collect()
        };
        let night = vars(CSS.find(":root").unwrap());
        let day = vars(CSS.find(":root[data-theme=\"day\"] {").unwrap());
        let shared = ["r", "font", "display", "grad"];
        let missing: Vec<_> = night.iter().filter(|v| !day.contains(*v) && !shared.contains(v)).collect();
        assert!(missing.is_empty(), "absentes du mode Jour : {missing:?}");
        assert!(day.is_subset(&night));
    }

    #[test]
    fn a_reset_needs_the_right_confirmation() {
        let p = |phrase| Preview { scope: Scope::default(), obs: None, livesetup: vec![], warnings: vec![], kept: vec![], reversible: true, phrase, plan_id: "abc".into() };
        assert!(confirmed(&p(None), "abc", "double-clic").is_ok());
        assert!(confirmed(&p(Some(reset::PHRASE)), "abc", " EFFACER ").is_ok());
        for (phrase, plan, typed) in [(None, "abc", ""), (Some(reset::PHRASE), "abc", "double-clic"), (Some(reset::PHRASE), "abc", "effacer"), (Some(reset::PHRASE), "xyz", "EFFACER")] {
            assert!(confirmed(&p(phrase), plan, typed).is_err(), "{typed}");
        }
    }

    /// Le contrat TypeScript décrit exactement les commandes de ce fichier.
    #[test]
    fn typescript_contract_lists_every_command() {
        let ts = include_str!("../../../docs/commands.d.ts");
        let me = include_str!("space.rs");
        let cmds: Vec<&str> = me.split("#[tauri::command]\npub async fn ").skip(1).filter_map(|s| s.split('(').next()).filter(|s| s.chars().all(|c| c.is_ascii_lowercase() || c == '_')).collect();
        assert_eq!(cmds.len(), 9);
        for c in cmds {
            assert!(ts.contains(&format!("{c}:")), "{c} absente de commands.d.ts");
        }
    }
}
