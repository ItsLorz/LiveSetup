//! v1.0 · partie 1 : carte « Tes Alertes & Chatbox » (étape 4) et « Partager / Importer ma config ».
//!
//! - Les liens de widgets tiers restent chiffrés (DPAPI, `secrets::widget_urls`) : la page ne
//!   reçoit que « enregistré : oui/non », jamais l'URL (elle contient un jeton).
//! - Le fichier `.livesetup` est produit et lu par [`livesetup_core::share`], qui n'exporte aucun
//!   secret ni identifiant matériel, et refuse d'importer un fichier qui en contiendrait.

use crate::{blocking, e, R};
use livesetup_core::config::UserConfig;
use livesetup_core::paths::AppPaths;
use livesetup_core::{secrets, share};
use serde::Serialize;
use std::path::{Path, PathBuf};

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

/// `C:\Dossier avec espace\alerts.html` → `file:///C:/Dossier%20avec%20espace/alerts.html`.
fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            '?' => out.push_str("%3F"),
            _ => out.push(c),
        }
    }
    out
}

#[derive(Serialize)]
pub struct AlertsState {
    /// Lien personnalisé enregistré (chiffré) pour `alerts` / `chat`.
    pub custom_alerts: bool,
    pub custom_chat: bool,
    /// Chaîne Twitch utilisée par le chat et les alertes intégrés (`None` = à renseigner).
    pub channel: Option<String>,
    /// Les overlays intégrés ont déjà été générés pour ce style (lien copiable).
    pub generated: bool,
}

#[tauri::command]
pub async fn easy_alerts_state(preset_id: String) -> R<AlertsState> {
    blocking(move || {
        let app = app()?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        let urls = secrets::widget_urls(&app);
        let generated = app.overlays_dir().join(&preset_id).join("alerts.html").is_file();
        Ok(AlertsState {
            custom_alerts: urls.contains_key("alerts"),
            custom_chat: urls.contains_key("chat"),
            channel: cfg.branding.twitch_channel(),
            generated,
        })
    })
    .await
}

/// Lien de l'overlay intégré (`alerts` ou `chat`) généré pour ce style, à coller dans une autre
/// source navigateur. Aucun jeton : c'est un fichier local.
#[tauri::command]
pub async fn easy_overlay_link(preset_id: String, element: String) -> R<String> {
    blocking(move || {
        if !matches!(element.as_str(), "alerts" | "chat") {
            return Err("élément inconnu".into());
        }
        if preset_id.is_empty() || !preset_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err("style inconnu".into());
        }
        let p = app()?.overlays_dir().join(&preset_id).join(format!("{element}.html"));
        if !p.is_file() {
            return Err("Le lien sera disponible après « Préparer et lancer mon OBS ».".into());
        }
        Ok(file_url(&p))
    })
    .await
}

// ── Partager / importer ma config ──────────────────────────────────────────

#[cfg(windows)]
fn documents_dir() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
    // SAFETY : appel Win32 documenté ; la chaîne renvoyée est libérée avec CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

#[cfg(not(windows))]
fn documents_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Documents"))
}

/// Écrit `Documents\LiveSetup\<pseudo>-<style>.livesetup` et l'affiche dans l'Explorateur.
#[tauri::command]
pub async fn easy_export_config(preset_id: String) -> R<String> {
    blocking(move || {
        let app = app()?;
        let cfg = UserConfig::load(&app.config_file()).map_err(e)?;
        let text = share::export(&cfg, &preset_id).map_err(e)?;
        let dir = documents_dir().unwrap_or_else(|| app.state_dir.join("exports")).join("LiveSetup");
        std::fs::create_dir_all(&dir).map_err(e)?;
        let path = dir.join(share::file_name(&cfg, &preset_id));
        livesetup_core::util::write_atomic(&path, text.as_bytes()).map_err(e)?;
        // `/select,` : ouvre le dossier avec le fichier sélectionné (prêt à glisser dans Discord).
        let _ = livesetup_core::external::show_file(&path);
        Ok(path.display().to_string())
    })
    .await
}

#[derive(Serialize)]
pub struct ImportOutcome {
    pub cfg: UserConfig,
    pub preset_id: String,
}

/// Applique un fichier `.livesetup` (contenu lu par la page) et enregistre la config.
#[tauri::command]
pub async fn easy_import_config(text: String, keep_identity: bool) -> R<ImportOutcome> {
    blocking(move || {
        let app = app()?;
        let current = UserConfig::load(&app.config_file()).map_err(e)?;
        let got = share::import(&text, &current, keep_identity).map_err(e)?;
        got.cfg.save(&app.config_file()).map_err(e)?;
        Ok(ImportOutcome { cfg: got.cfg, preset_id: got.preset_id })
    })
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_url_escapes_spaces_and_hash() {
        let u = super::file_url(std::path::Path::new(r"C:\Users\Jo Doe\#live\alerts.html"));
        assert_eq!(u, "file:///C:/Users/Jo%20Doe/%23live/alerts.html");
    }
}
