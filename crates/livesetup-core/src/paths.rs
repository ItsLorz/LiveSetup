//! Localisation des dossiers OBS et LiveSetup.
//!
//! OBS (constaté sur 33.0.3, Windows) :
//! - Config utilisateur : `%APPDATA%\obs-studio\` (ou `<install>\config\obs-studio` en mode portable).
//! - `global.ini` : réglages application. Depuis OBS 31, il contient une section
//!   `[Locations]` (`Configuration`, `SceneCollections`, `Profiles`) = **dossier parent**
//!   de `obs-studio`, valeurs échappées (`C:\\Users\\...`). VERIFY(OBS) : sémantique exacte
//!   lorsque l'utilisateur a déplacé ses profils.
//! - `user.ini` (OBS 31+) : sélection courante `[Basic] Profile / ProfileDir / SceneCollection /
//!   SceneCollectionFile`. Avant 31, ces clés étaient dans `global.ini`.
//! - Profils : `<Profiles>\obs-studio\basic\profiles\<ProfileDir>\basic.ini`
//! - Collections : `<SceneCollections>\obs-studio\basic\scenes\<fichier>.json`
//!
//! Surcharges pour tests / mode portable LiveSetup :
//! - `LIVESETUP_OBS_CONFIG` : dossier `obs-studio` à utiliser (ex. dossier factice de test).
//! - `LIVESETUP_HOME` : racine des données LiveSetup (overlays, config, snapshots).

use crate::error::{Error, IoCtx, Result};
use crate::ini::IniDoc;
use crate::util::read_text_lossy;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct ObsPaths {
    /// Dossier `obs-studio` (contient global.ini).
    pub config_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub scenes_dir: PathBuf,
    pub global_ini: PathBuf,
    pub user_ini: PathBuf,
    pub plugin_config_dir: PathBuf,
    pub portable: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ActiveSelection {
    pub profile: Option<String>,
    pub profile_dir: Option<String>,
    pub scene_collection: Option<String>,
    pub scene_collection_file: Option<String>,
    /// Fichier d'où vient la sélection (`user.ini` OBS 31+, sinon `global.ini`).
    pub source_file: Option<PathBuf>,
}

impl ObsPaths {
    /// Détection : surcharge d'environnement → mode portable → `%APPDATA%\obs-studio`.
    pub fn detect(install_dir: Option<&Path>) -> Result<Self> {
        if let Ok(dir) = std::env::var("LIVESETUP_OBS_CONFIG") {
            return Ok(Self::from_config_dir(PathBuf::from(dir), false));
        }
        if let Some(install) = install_dir {
            // VERIFY(OBS) : marqueur du mode portable (`portable_mode.txt` à la racine d'install ;
            // anciennes versions : `obs_portable_mode.txt`).
            for marker in ["portable_mode.txt", "obs_portable_mode.txt", "portable_mode"] {
                if install.join(marker).exists() {
                    return Ok(Self::from_config_dir(install.join("config").join("obs-studio"), true));
                }
            }
        }
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| Error::NotFound("%APPDATA%".into()))?;
        let dir = appdata.join("obs-studio");
        if !dir.exists() {
            return Err(Error::NotFound(format!(
                "{} (OBS n'a jamais été lancé ? lance-le une fois pour créer sa configuration)",
                dir.display()
            )));
        }
        Ok(Self::from_config_dir(dir, false))
    }

    /// Construit les chemins à partir du dossier `obs-studio`, en honorant `[Locations]`.
    pub fn from_config_dir(config_dir: PathBuf, portable: bool) -> Self {
        let global_ini = config_dir.join("global.ini");
        let mut profiles_root = None;
        let mut scenes_root = None;
        if let Ok(text) = read_text_lossy(&global_ini) {
            let doc = IniDoc::parse(&text);
            profiles_root = doc.get("Locations", "Profiles").filter(|s| !s.is_empty()).map(PathBuf::from);
            scenes_root = doc.get("Locations", "SceneCollections").filter(|s| !s.is_empty()).map(PathBuf::from);
        }
        let basic_of = |root: Option<PathBuf>| -> PathBuf {
            match root {
                // [Locations] pointe vers le parent de « obs-studio ».
                Some(r) if !portable => r.join("obs-studio").join("basic"),
                _ => config_dir.join("basic"),
            }
        };
        ObsPaths {
            profiles_dir: basic_of(profiles_root).join("profiles"),
            scenes_dir: basic_of(scenes_root).join("scenes"),
            user_ini: config_dir.join("user.ini"),
            plugin_config_dir: config_dir.join("plugin_config"),
            global_ini,
            config_dir,
            portable,
        }
    }

    /// Sélection active (profil / collection) telle qu'OBS la relira au démarrage.
    pub fn active_selection(&self) -> ActiveSelection {
        for f in [&self.user_ini, &self.global_ini] {
            if let Ok(text) = read_text_lossy(f) {
                let doc = IniDoc::parse(&text);
                if doc.get("Basic", "Profile").is_some() || doc.get("Basic", "SceneCollection").is_some() {
                    return ActiveSelection {
                        profile: doc.get("Basic", "Profile"),
                        profile_dir: doc.get("Basic", "ProfileDir"),
                        scene_collection: doc.get("Basic", "SceneCollection"),
                        scene_collection_file: doc.get("Basic", "SceneCollectionFile"),
                        source_file: Some(f.clone()),
                    };
                }
            }
        }
        ActiveSelection::default()
    }

    /// OBS demande-t-il confirmation avant de se fermer en plein live / enregistrement ?
    /// ✅ `[General] ConfirmOnExit`, vrai par défaut (`user.ini` depuis OBS 31, `global.ini` avant).
    pub fn confirm_on_exit(&self) -> bool {
        [&self.user_ini, &self.global_ini]
            .iter()
            .filter_map(|f| read_text_lossy(f).ok())
            .find_map(|t| IniDoc::parse(&t).get("General", "ConfirmOnExit"))
            .is_none_or(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "false" | "0"))
    }

    pub fn list_profiles(&self) -> Vec<(String, Option<String>)> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.profiles_dir) {
            for e in rd.flatten() {
                let p = e.path();
                if !p.is_dir() || e.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let name = read_text_lossy(&p.join("basic.ini"))
                    .ok()
                    .and_then(|t| IniDoc::parse(&t).get("General", "Name"));
                out.push((e.file_name().to_string_lossy().into_owned(), name));
            }
        }
        out.sort();
        out
    }

    pub fn list_collections(&self) -> Vec<(String, Option<String>)> {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.scenes_dir) {
            for e in rd.flatten() {
                let file = e.file_name().to_string_lossy().into_owned();
                if !file.ends_with(".json") {
                    continue;
                }
                let name = fs::read(e.path())
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(str::to_string));
                out.push((file, name));
            }
        }
        out.sort();
        out
    }

    /// Port + mot de passe obs-websocket (OBS 28+ : `plugin_config/obs-websocket/config.json`).
    /// Le mot de passe est lu à la demande et **jamais** recopié par LiveSetup.
    /// VERIFY(OBS) : clés `server_enabled`, `server_port`, `auth_required`, `server_password`.
    pub fn websocket_config(&self) -> Option<WebsocketConfig> {
        let p = self.plugin_config_dir.join("obs-websocket").join("config.json");
        let v: serde_json::Value = serde_json::from_slice(&fs::read(p).ok()?).ok()?;
        Some(WebsocketConfig {
            enabled: v.get("server_enabled").and_then(|x| x.as_bool()).unwrap_or(false),
            port: v.get("server_port").and_then(|x| x.as_u64()).and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(4455),
            auth_required: v.get("auth_required").and_then(|x| x.as_bool()).unwrap_or(true),
            password: v
                .get("server_password")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        })
    }
}

pub struct WebsocketConfig {
    pub enabled: bool,
    pub port: u16,
    pub auth_required: bool,
    pub password: Option<String>,
}

impl std::fmt::Debug for WebsocketConfig {
    // Le mot de passe n'apparaît jamais dans les logs.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebsocketConfig")
            .field("enabled", &self.enabled)
            .field("port", &self.port)
            .field("auth_required", &self.auth_required)
            .field("password", &self.password.as_ref().map(|_| "***"))
            .finish()
    }
}

/// Dossiers propres à LiveSetup.
#[derive(Debug, Clone, Serialize)]
pub struct AppPaths {
    /// Données itinérantes : overlays générés (référencés en absolu par OBS), config.toml.
    pub data_dir: PathBuf,
    /// Données locales : snapshots, journal de restauration, secrets DPAPI.
    pub state_dir: PathBuf,
}

impl AppPaths {
    pub fn detect() -> Result<Self> {
        if let Ok(home) = std::env::var("LIVESETUP_HOME") {
            let h = PathBuf::from(home);
            return Ok(AppPaths { data_dir: h.join("data"), state_dir: h.join("state") });
        }
        let roaming = std::env::var_os("APPDATA").map(PathBuf::from);
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        match (roaming, local) {
            (Some(r), Some(l)) => Ok(AppPaths { data_dir: r.join("LiveSetup"), state_dir: l.join("LiveSetup") }),
            _ => Err(Error::NotFound("%APPDATA% / %LOCALAPPDATA%".into())),
        }
    }

    pub fn at(root: &Path) -> Self {
        AppPaths { data_dir: root.join("data"), state_dir: root.join("state") }
    }

    pub fn overlays_dir(&self) -> PathBuf {
        self.data_dir.join("overlays")
    }
    pub fn config_file(&self) -> PathBuf {
        self.data_dir.join("config.toml")
    }
    pub fn auto_context_file(&self) -> PathBuf {
        self.data_dir.join("auto_context.json")
    }
    pub fn owned_registry(&self) -> PathBuf {
        self.state_dir.join("owned.json")
    }
    pub fn snapshots_dir(&self) -> PathBuf {
        self.state_dir.join("snapshots")
    }
    pub fn journal_file(&self) -> PathBuf {
        self.state_dir.join("restore-journal.json")
    }
    pub fn secrets_dir(&self) -> PathBuf {
        self.state_dir.join("secrets")
    }

    pub fn ensure(&self) -> Result<()> {
        for d in [&self.data_dir, &self.state_dir] {
            fs::create_dir_all(d).ctx(d)?;
        }
        Ok(())
    }
}

/// Surcharge explicite des ressources (`presets/`, `templates/`) : `LIVESETUP_ASSETS` uniquement.
/// Presets et overlays sont **embarqués dans les binaires** : aucune recherche implicite sur
/// disque (une copie périmée — ex. ressources copiées par l'outillage Tauri dans `target/` —
/// masquerait sinon silencieusement les templates à jour). Pour créer ses propres thèmes :
/// `LIVESETUP_ASSETS=C:\chemin\vers\LiveSetup`.
pub fn assets_dir() -> Option<PathBuf> {
    std::env::var_os("LIVESETUP_ASSETS").map(PathBuf::from).filter(|p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_are_honored() {
        let root = std::env::temp_dir().join(format!("ls-paths-{}", crate::util::short_id()));
        let cfg = root.join("obs-studio");
        fs::create_dir_all(&cfg).unwrap();
        let elsewhere = root.join("D_drive");
        let ini = format!(
            "[Locations]\nConfiguration={}\nProfiles={}\nSceneCollections={}\n",
            crate::ini::escape(&root.to_string_lossy()),
            crate::ini::escape(&elsewhere.to_string_lossy()),
            crate::ini::escape(&root.to_string_lossy()),
        );
        fs::write(cfg.join("global.ini"), ini).unwrap();
        fs::write(cfg.join("user.ini"), "[Basic]\nProfile=Sans nom\nProfileDir=Sans_nom\nSceneCollection=Sans nom\nSceneCollectionFile=Sans_nom.json\n").unwrap();
        let p = ObsPaths::from_config_dir(cfg.clone(), false);
        assert_eq!(p.profiles_dir, elsewhere.join("obs-studio").join("basic").join("profiles"));
        assert_eq!(p.scenes_dir, cfg.join("basic").join("scenes"));
        let sel = p.active_selection();
        assert_eq!(sel.profile_dir.as_deref(), Some("Sans_nom"));
        assert_eq!(sel.source_file.as_deref(), Some(cfg.join("user.ini").as_path()));
        fs::remove_dir_all(root).unwrap();
    }
}
