use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("E/S « {path} » : {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("JSON : {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML : {0}")]
    Toml(String),
    #[error("preset invalide : {0}")]
    Preset(String),
    #[error("configuration invalide : {0}")]
    Config(String),
    #[error("OBS est en cours d'exécution (PID {0:?}) : fermeture propre requise avant toute écriture")]
    ObsRunning(Vec<u32>),
    #[error("introuvable : {0}")]
    NotFound(String),
    #[error("intégrité du snapshot compromise : {0}")]
    Integrity(String),
    #[error("pré-vol bloquant : {0}")]
    Preflight(String),
    #[error("Windows : {0}")]
    Win(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Attache le chemin concerné à une erreur d'E/S (messages exploitables pour l'utilisateur).
pub trait IoCtx<T> {
    fn ctx(self, path: impl AsRef<Path>) -> Result<T>;
}

impl<T> IoCtx<T> for std::io::Result<T> {
    fn ctx(self, path: impl AsRef<Path>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.as_ref().to_path_buf(), source })
    }
}

#[cfg(windows)]
impl From<windows::core::Error> for Error {
    fn from(e: windows::core::Error) -> Self {
        Error::Win(e.to_string())
    }
}
