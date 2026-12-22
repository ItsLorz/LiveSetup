//! # livesetup-multistream — Multistream Engine
//!
//! Trois modes, un seul encodage côté PC de jeu dans les deux premiers :
//!
//! | Mode | Chemin du flux | Upload du PC | Encodages |
//! |---|---|---|---|
//! | [`Mode::Relay`] local | OBS → MediaMTX 127.0.0.1 → ffmpeg `-c copy` ×N → cibles | **N ×** débit | 1 |
//! | [`Mode::Relay`] VPS | OBS → MediaMTX sur VPS → ffmpeg ×N → cibles | 1 × débit | 1 |
//! | [`Mode::Restream`] | OBS (service natif « Restream.io ») → Restream → cibles | 1 × débit | 1 |
//! | [`Mode::MultiRtmp`] | plugin obs-multi-rtmp dans OBS → cibles | N × débit | 1 à N |
//!
//! Le relais local économise l'**encodage** (GPU/CPU), pas l'upload : le pré-vol le dit.
//!
//! Sécurité :
//! - clés de stream / jetons : DPAPI (portée utilisateur Windows), jamais dans
//!   `multistream.toml`, jamais dans un export, jamais dans un journal ([`target::redact`]) ;
//! - limite connue : une clé passée à ffmpeg figure dans sa ligne de commande, lisible par les
//!   processus du **même** compte Windows (qui peuvent de toute façon déchiffrer DPAPI) ;
//! - services réseau du relais local liés à 127.0.0.1 uniquement.
//!
//! Binaires externes (non fournis, non téléchargés par LiveSetup) : `mediamtx.exe` et
//! `ffmpeg.exe`, cherchés dans `%APPDATA%\LiveSetup\bin` puis dans le PATH.

pub mod mediamtx;
pub mod multirtmp;
pub mod net;
pub mod obs_service;
pub mod preflight;
pub mod relay;
pub mod status;
pub mod target;

pub use target::{Config, Mode, Platform, Target};
