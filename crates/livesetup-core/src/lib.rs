//! # livesetup-core
//!
//! Cœur sans UI de LiveSetup. Réseau : WinHTTP de Windows ([http]), aucun runtime async :
//! tout est synchrone, déterministe et testable sur un dossier OBS factice.
//!
//! Flux principal (voir [`inject`]) :
//! `detect` → `preset::load` → `inject::build_plan` (dry-run, pré-vol) →
//! `inject::apply` (fermeture propre d'OBS → snapshot → écriture atomique → relance).
//!
//! ⚠ Les formats OBS manipulés ici (basic.ini, collections .json) ne sont pas une API
//! publique stable d'OBS. Chaque champ « à vérifier » est marqué `VERIFY(OBS)` dans le
//! code et recensé dans `docs/OBS_FORMAT_NOTES.md`.

pub mod autostart;
pub mod backup;
pub mod bus;
pub mod camera;
pub mod camframe;
pub mod config;
pub mod delay;
pub mod destination;
pub mod share;
pub mod detect;
pub mod dual;
pub mod error;
pub mod external;
pub mod health;
pub mod hotkeys;
pub mod http;
pub mod autobitrate;
pub mod ini;
pub mod inject;
pub mod keywatch;
pub mod layout;
pub mod live;
pub mod obs;
pub mod obsws;
pub mod overlay;
pub mod paths;
pub mod preflight;
pub mod preset;
pub mod process;
pub mod profile;
pub mod report;
pub mod reset;
pub mod secrets;
pub mod tiktok_studio;
pub mod tips;
pub mod transition;
pub mod twitch;
pub mod update;
pub mod util;
pub mod ws;

pub use error::{Error, Result};
