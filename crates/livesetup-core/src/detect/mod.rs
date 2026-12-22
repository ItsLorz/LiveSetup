//! Détection (lecture seule) : installation OBS, GPU/encodeurs, écrans, audio, et
//! identifiants de périphériques déjà connus d'OBS (« moisson » des collections existantes).
//!
//! Tout est passif : aucune écriture, aucun service réveillé en permanence. Coût typique < 100 ms.

pub mod audio;
pub mod displays;
pub mod gpu;
pub mod obs_install;
pub mod video;

use crate::obs::ids::{self, Vendor};
use crate::paths::{ActiveSelection, ObsPaths};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Detection {
    pub obs: Option<obs_install::ObsInstall>,
    pub obs_paths: Option<ObsPaths>,
    pub obs_selection: ActiveSelection,
    pub obs_running: Vec<u32>,
    pub gpus: Vec<gpu::Gpu>,
    /// Encodeurs du mode Simple utilisables (matériel détecté + module OBS présent), par préférence.
    pub encoders: Vec<String>,
    pub displays: Vec<displays::Display>,
    pub audio: audio::AudioDevices,
    /// Caméras branchées en ce moment (DirectShow), physiques d'abord.
    pub webcams: Vec<video::VideoDevice>,
    pub harvested: Harvested,
    pub warnings: Vec<String>,
}

/// Identifiants repris des collections OBS existantes : le format `video_device_id` de dshow
/// (nom + chemin encodé par OBS) n'est pas documenté ; le réutiliser tel qu'OBS l'a écrit est
/// le seul moyen fiable de pré-sélectionner la webcam sans risque.
#[derive(Debug, Clone, Serialize, Default)]
pub struct Harvested {
    pub webcams: Vec<(String, String)>,  // (nom de source, video_device_id)
    pub monitors: Vec<(String, String)>, // (nom de source, monitor_id)
}

pub fn harvest(paths: &ObsPaths) -> Harvested {
    let mut h = Harvested::default();
    let Ok(rd) = std::fs::read_dir(&paths.scenes_dir) else { return h };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.ends_with(".json") || name.ends_with(".json.bak")) {
            continue;
        }
        let Ok(bytes) = std::fs::read(e.path()) else { continue };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
        for s in v.get("sources").and_then(|s| s.as_array()).into_iter().flatten() {
            let sname = s.get("name").and_then(|x| x.as_str()).unwrap_or_default().to_string();
            let set = s.get("settings");
            match s.get("id").and_then(|x| x.as_str()) {
                Some("dshow_input") => {
                    if let Some(id) = set.and_then(|x| x.get("video_device_id")).and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                        if !h.webcams.iter().any(|(_, i)| i == id) {
                            h.webcams.push((sname, id.to_string()));
                        }
                    }
                }
                Some("monitor_capture") => {
                    if let Some(id) = set.and_then(|x| x.get("monitor_id")).and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                        if !h.monitors.iter().any(|(_, i)| i == id) {
                            h.monitors.push((sname, id.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    h
}

/// Encodeurs disponibles = GPU présent ∧ module OBS présent. x264 toujours en dernier recours.
pub fn available_encoders(gpus: &[gpu::Gpu], obs: Option<&obs_install::ObsInstall>) -> Vec<String> {
    let has_plugin = |p: &str| obs.is_none_or(|o| o.has_plugin(p));
    let mut out = Vec::new();
    for g in gpus {
        let candidates: &[&str] = match g.vendor {
            Vendor::Nvidia => &["nvenc", "nvenc_hevc", "nvenc_av1"],
            Vendor::Amd => &["amd", "amd_hevc", "amd_av1"],
            Vendor::Intel => &["qsv", "qsv_av1"],
            Vendor::Cpu => &[],
        };
        for c in candidates {
            let enc = ids::simple_encoder(c).unwrap();
            // AV1 : génération GPU non déductible de façon fiable → listé, l'UI le marque « à confirmer ».
            if has_plugin(enc.plugin) && !out.iter().any(|x| x == c) {
                out.push(c.to_string());
            }
        }
    }
    if has_plugin("obs-x264") {
        out.push("x264".into());
    }
    out
}

pub fn run() -> Detection {
    let mut warnings = Vec::new();
    let obs = obs_install::detect();
    if obs.is_none() {
        warnings.push("OBS Studio introuvable (registre HKLM\\SOFTWARE\\OBS Studio et Program Files)".into());
    }
    let obs_paths = match ObsPaths::detect(obs.as_ref().map(|o| o.install_dir.as_path())) {
        Ok(p) => Some(p),
        Err(e) => {
            warnings.push(e.to_string());
            None
        }
    };
    let gpus = gpu::detect().unwrap_or_else(|e| {
        warnings.push(format!("GPU : {e}"));
        vec![]
    });
    let displays = displays::detect().unwrap_or_else(|e| {
        warnings.push(format!("écrans : {e}"));
        vec![]
    });
    let audio = audio::detect().unwrap_or_else(|e| {
        warnings.push(format!("audio : {e}"));
        audio::AudioDevices::default()
    });
    let webcams = video::detect().unwrap_or_else(|e| {
        warnings.push(format!("caméras : {e}"));
        vec![]
    });
    let encoders = available_encoders(&gpus, obs.as_ref());
    let harvested = obs_paths.as_ref().map(harvest).unwrap_or_default();
    Detection {
        obs_selection: obs_paths.as_ref().map(|p| p.active_selection()).unwrap_or_default(),
        obs_running: crate::process::obs_pids(),
        obs,
        obs_paths,
        gpus,
        encoders,
        displays,
        audio,
        webcams,
        harvested,
        warnings,
    }
}

impl Detection {
    pub fn primary_display(&self) -> Option<&displays::Display> {
        self.displays.iter().find(|d| d.primary).or(self.displays.first())
    }
}
