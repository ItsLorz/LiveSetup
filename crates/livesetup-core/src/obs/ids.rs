//! Table de correspondance alias LiveSetup → identifiants OBS.
//!
//! `id` = identifiant « non versionné » écrit par OBS dans le champ `id`,
//! `versioned_id` = identifiant réel du type (ex. `color_source_v3`). OBS lit `versioned_id`
//! en priorité et retombe sur `id` s'il est absent.
//!
//! Légende des notes :
//! - ✅ constaté dans une collection OBS 33.0.3 réelle.
//! - VERIFY(OBS) : issu de la connaissance du code source d'OBS, à confirmer en test réel.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kind {
    pub id: &'static str,
    pub versioned_id: &'static str,
    /// Module OBS fournissant ce type (dossier `core/<module>` sur OBS 33, DLL ailleurs).
    pub plugin: &'static str,
    pub audio_only: bool,
}

const fn k(id: &'static str, versioned_id: &'static str, plugin: &'static str, audio_only: bool) -> Kind {
    Kind { id, versioned_id, plugin, audio_only }
}

pub fn source_kind(alias: &str) -> Option<Kind> {
    Some(match alias {
        "game_capture" => k("game_capture", "game_capture", "win-capture", false), // VERIFY(OBS) settings capture_mode
        "display_capture" => k("monitor_capture", "monitor_capture", "win-capture", false), // ✅ monitor_id, method
        "window_capture" => k("window_capture", "window_capture", "win-capture", false),
        "webcam" => k("dshow_input", "dshow_input", "win-dshow", false), // ✅ video_device_id
        "overlay" | "browser" => k("browser_source", "browser_source", "obs-browser", false), // VERIFY(OBS) clés settings
        "image" => k("image_source", "image_source", "image-source", false),
        "color" => k("color_source", "color_source_v3", "image-source", false), // VERIFY(OBS) suffixe _v3
        "text" => k("text_gdiplus", "text_gdiplus_v3", "obs-text", false), // VERIFY(OBS) suffixe _v3
        "media" => k("ffmpeg_source", "ffmpeg_source", "obs-ffmpeg", false),
        // Audio
        "mic_input" => k("wasapi_input_capture", "wasapi_input_capture", "win-wasapi", true), // ✅
        "desktop_output" => k("wasapi_output_capture", "wasapi_output_capture", "win-wasapi", true), // ✅
        "app_audio" => k("wasapi_process_output_capture", "wasapi_process_output_capture", "win-wasapi", true), // VERIFY(OBS)
        _ => return None,
    })
}

pub fn filter_kind(alias: &str) -> Option<Kind> {
    Some(match alias {
        // VERIFY(OBS) : tous les identifiants de filtres et leurs clés de settings.
        "noise_suppress" => k("noise_suppress_filter", "noise_suppress_filter_v2", "obs-filters", true),
        "noise_gate" => k("noise_gate_filter", "noise_gate_filter", "obs-filters", true),
        "compressor" => k("compressor_filter", "compressor_filter", "obs-filters", true),
        "limiter" => k("limiter_filter", "limiter_filter", "obs-filters", true),
        "expander" => k("expander_filter", "expander_filter", "obs-filters", true),
        "gain" => k("gain_filter", "gain_filter", "obs-filters", true),
        "color_correction" => k("color_filter", "color_filter_v2", "obs-filters", false),
        "chroma_key" => k("chroma_key_filter", "chroma_key_filter_v2", "obs-filters", false),
        "sharpness" => k("sharpness_filter", "sharpness_filter_v2", "obs-filters", false),
        "crop" => k("crop_filter", "crop_filter", "obs-filters", false),
        "mask" => k("mask_filter", "mask_filter_v2", "obs-filters", false),
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Cpu,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimpleEncoder {
    /// Valeur de `[SimpleOutput] StreamEncoder` (✅ `nvenc` constaté sur OBS 33).
    pub value: &'static str,
    pub vendor: Vendor,
    pub plugin: &'static str,
    pub codec: &'static str,
}

/// VERIFY(OBS) : valeurs `StreamEncoder` du mode Simple autres que `nvenc` / `x264`.
pub fn simple_encoder(name: &str) -> Option<SimpleEncoder> {
    let e = |value, vendor, plugin, codec| SimpleEncoder { value, vendor, plugin, codec };
    Some(match name {
        "nvenc" => e("nvenc", Vendor::Nvidia, "obs-nvenc", "h264"),
        "nvenc_hevc" => e("nvenc_hevc", Vendor::Nvidia, "obs-nvenc", "hevc"),
        "nvenc_av1" => e("nvenc_av1", Vendor::Nvidia, "obs-nvenc", "av1"),
        "amd" => e("amd", Vendor::Amd, "obs-ffmpeg", "h264"),
        "amd_hevc" => e("amd_hevc", Vendor::Amd, "obs-ffmpeg", "hevc"),
        "amd_av1" => e("amd_av1", Vendor::Amd, "obs-ffmpeg", "av1"),
        "qsv" => e("qsv", Vendor::Intel, "obs-qsv11", "h264"),
        "qsv_av1" => e("qsv_av1", Vendor::Intel, "obs-qsv11", "av1"),
        "x264" => e("x264", Vendor::Cpu, "obs-x264", "h264"),
        _ => return None,
    })
}

/// `monitoring_type` : 0 = aucun, 1 = écoute seule, 2 = écoute et sortie. VERIFY(OBS)
pub fn monitoring_type(s: &str) -> Option<i64> {
    Some(match s {
        "off" => 0,
        "monitor_only" => 1,
        "monitor_and_output" => 2,
        _ => return None,
    })
}

/// `[Video] ScaleType` (✅ `bicubic` constaté).
pub fn scale_type(downscale: &str) -> &'static str {
    match downscale {
        "bilinear" => "bilinear",
        "bicubic" => "bicubic",
        "area" => "area",
        _ => "lanczos",
    }
}

/// Valeurs acceptées par `[Video] FPSCommon` (liste déroulante d'OBS). VERIFY(OBS)
pub fn fps_common(fps: u32) -> Option<&'static str> {
    Some(match fps {
        10 => "10",
        20 => "20",
        24 => "24 NTSC",
        25 => "25 PAL",
        30 => "30",
        48 => "48",
        50 => "50 PAL",
        60 => "60",
        _ => return None,
    })
}

// Alignement libobs : CENTER=0, LEFT=1, RIGHT=2, TOP=4, BOTTOM=8 (✅ 5 = haut-gauche constaté).
pub const ALIGN_TOP_LEFT: i64 = 5;
pub const ALIGN_CENTER: i64 = 0;
// obs_bounds_type : NONE=0, STRETCH=1, SCALE_INNER=2, SCALE_OUTER=3. VERIFY(OBS)
/// Élément sans boîte englobante (groupe à sa taille réelle).
pub const BOUNDS_NONE: i64 = 0;
pub const BOUNDS_STRETCH: i64 = 1;
pub const BOUNDS_SCALE_INNER: i64 = 2;
pub const BOUNDS_SCALE_OUTER: i64 = 3;
/// `monitor_capture` → `method` : 0 = automatique, 1 = DXGI, 2 = Windows Graphics Capture.
/// ✅ valeurs lues dans la liste de réglages d'OBS 33.0.3. WGC garde l'image quand un jeu passe en
/// plein écran ou qu'on revient au bureau (Alt+Tab) ; sans WGC (Windows 10 ancien), OBS revient
/// de lui-même à DXGI.
pub const MONITOR_METHOD_WGC: i64 = 2;
/// Priorité de correspondance de fenêtre (window-helpers) : CLASS=0, TITLE=1, EXE=2. VERIFY(OBS)
pub const WINDOW_PRIORITY_EXE: i64 = 2;

/// Encodage libobs `MAKE_SEMANTIC_VERSION` : (major << 24) | (minor << 16) | patch.
/// ✅ 33.0.3 → 553648131 (`prev_ver` / `LastVersion` constatés).
pub fn obs_version_int(v: (u32, u32, u32)) -> u64 {
    ((v.0 as u64) << 24) | ((v.1 as u64) << 16) | v.2 as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_encoding_matches_obs33() {
        assert_eq!(obs_version_int((33, 0, 3)), 553_648_131);
    }
}
