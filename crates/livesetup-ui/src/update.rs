//! Bouton « Vérifier les mises à jour » du pied de page. Aucune vérification automatique : LiveSetup
//! ne contacte GitHub que sur un clic.

use crate::{blocking, e, R};
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::process::{self, Activity};
use livesetup_core::{detect, external, update};
use serde::Serialize;
use tauri::Emitter;

#[derive(Serialize)]
pub struct Check {
    current: String,
    latest: String,
    /// Une version plus récente est publiée.
    newer: bool,
    /// Version portable (.zip) : LiveSetup ne s'installe pas à la place de l'utilisateur.
    portable: bool,
}

fn exe_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

#[tauri::command]
pub async fn update_check() -> R<Check> {
    blocking(|| {
        let current = env!("CARGO_PKG_VERSION");
        let latest = update::latest().map_err(e)?;
        Ok(Check {
            newer: update::parse(current).is_some_and(|c| latest > c),
            current: current.into(),
            latest: update::show(latest),
            portable: !exe_dir().is_some_and(|d| update::installed(&d)),
        })
    })
    .await
}

/// Télécharge, vérifie, lance l'installateur, puis ferme LiveSetup (l'installateur le rouvre).
#[tauri::command]
pub async fn update_install(app: tauri::AppHandle) -> R<()> {
    let handle = app.clone();
    blocking(move || {
        let latest = update::latest().map_err(e)?;
        if update::parse(env!("CARGO_PKG_VERSION")).is_none_or(|c| latest <= c) {
            return Err("LiveSetup est déjà à jour.".into());
        }
        if !exe_dir().is_some_and(|d| update::installed(&d)) {
            return external::open_url(&update::page()).map_err(e);
        }
        if !process::obs_pids().is_empty() {
            let install = detect::obs_install::detect();
            let busy = ObsPaths::detect(install.as_ref().map(|o| o.install_dir.as_path())).ok().map(|o| process::obs_activity(&o));
            if matches!(busy, Some(Activity::Streaming | Activity::Recording)) {
                return Err("OBS diffuse ou enregistre en ce moment. Fais la mise à jour après ton live.".into());
            }
        }
        if !process::find_pids("livesetup-relay.exe").is_empty() {
            return Err("Le multistream est en cours. Arrête-le, puis relance la mise à jour.".into());
        }
        let paths = AppPaths::detect().map_err(e)?;
        paths.ensure().map_err(e)?;
        let mut last = 0;
        let setup = update::download(&paths, latest, &mut |n, total| {
            let pct = (n * 100).checked_div(total).unwrap_or(0).min(100);
            if pct != last {
                last = pct;
                let _ = handle.emit("update-progress", pct);
            }
        })
        .map_err(e)?;
        process::spawn_detached_args(&setup, &update::SETUP_ARGS).map_err(e)?;
        handle.exit(0);
        Ok(())
    })
    .await
}
