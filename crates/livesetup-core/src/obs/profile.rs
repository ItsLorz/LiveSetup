//! Générateur de profil OBS : `basic/profiles/<ProfileDir>/basic.ini`.
//!
//! On n'écrit que les clés nécessaires : OBS complète toutes les autres avec ses valeurs
//! par défaut au chargement (comportement de `config_set_default_*`).
//! Clés constatées dans un `basic.ini` OBS 33.0.3 : ✅. Les autres : VERIFY(OBS).
//!
//! Volontairement **absent** : `service.json` (service + clé de stream). La clé de stream se
//! saisit dans OBS (Paramètres → Stream) et n'est jamais écrite par LiveSetup.

use crate::ini::IniDoc;
use crate::obs::ids;

#[derive(Debug, Clone)]
pub struct ProfileSpec {
    pub name: String,
    pub base: (u32, u32),
    pub output: (u32, u32),
    pub fps: u32,
    pub downscale: String,
    pub encoder: ids::SimpleEncoder,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    pub nvenc_preset: Option<String>,
    pub x264_preset: Option<String>,
    pub recording_format: Option<String>,
    pub recording_quality: Option<String>,
    pub sample_rate: u32,
    /// (MonitoringDeviceId, MonitoringDeviceName)
    pub monitoring: Option<(String, String)>,
    /// Piste VOD Twitch : la rediffusion utilise la piste 2 (sans la musique) au lieu de la piste 1.
    pub vod_track: bool,
    /// Délai du stream en secondes (0 = désactivé).
    pub delay_sec: u32,
}

/// Section `[Video]` : taille envoyée et images par seconde.
pub fn video_params(output: (u32, u32), fps: u32) -> [(&'static str, String); 4] {
    let (kind, key, val) = match ids::fps_common(fps) {
        Some(common) => ("0", "FPSCommon", common.to_string()), // ✅ 0 = valeurs courantes, "60"
        None => ("1", "FPSInt", fps.to_string()),               // VERIFY(OBS) 1 = entier ; ✅ clé
    };
    [("OutputCX", output.0.to_string()), ("OutputCY", output.1.to_string()), ("FPSType", kind.to_string()), (key, val)]
}

pub fn basic_ini(s: &ProfileSpec) -> String {
    let mut d = IniDoc::new();
    d.set("General", "Name", &s.name); // ✅

    d.set("Output", "Mode", "Simple"); // ✅
    d.set("Output", "Reconnect", "true"); // ✅
    d.set("Output", "RetryDelay", "2"); // ✅
    d.set("Output", "MaxRetries", "25"); // ✅
    // Délai du stream (Paramètres → Avancé). ✅ noms relevés dans obs64.exe 33.0.3 ; lus par OBS au
    // démarrage du stream seulement. DelayPreserve : garde le délai si la connexion coupe.
    for (k, v) in crate::delay::profile_params(s.delay_sec) {
        d.set("Output", k, &v);
    }

    d.set("SimpleOutput", "VBitrate", &s.video_bitrate_kbps.to_string()); // ✅
    d.set("SimpleOutput", "ABitrate", &s.audio_bitrate_kbps.to_string()); // ✅
    d.set("SimpleOutput", "UseAdvanced", "false"); // ✅
    d.set("SimpleOutput", "StreamEncoder", s.encoder.value); // ✅ (nvenc)
    // RecQuality=Stream : l'enregistrement réutilise l'encodeur du stream (pas de 2ᵉ encodage).
    d.set("SimpleOutput", "RecQuality", s.recording_quality.as_deref().unwrap_or("Stream")); // ✅ clé ; VERIFY valeur "Stream"
    if let Some(f) = &s.recording_format {
        d.set("SimpleOutput", "RecFormat2", f); // ✅ (hybrid_mp4)
    }
    if let Some(p) = &s.nvenc_preset {
        d.set("SimpleOutput", "NVENCPreset2", p); // ✅
    }
    if let Some(p) = &s.x264_preset {
        d.set("SimpleOutput", "Preset", p); // ✅
    }

    d.set("Video", "BaseCX", &s.base.0.to_string()); // ✅
    d.set("Video", "BaseCY", &s.base.1.to_string());
    for (k, v) in video_params(s.output, s.fps) {
        d.set("Video", k, &v);
    }
    d.set("Video", "ScaleType", ids::scale_type(&s.downscale)); // ✅
    d.set("Video", "ColorFormat", "NV12"); // ✅
    d.set("Video", "ColorSpace", "709"); // ✅
    d.set("Video", "ColorRange", "Partial"); // ✅

    d.set("Audio", "SampleRate", &s.sample_rate.to_string()); // ✅
    d.set("Audio", "ChannelSetup", "Stereo"); // ✅
    if let Some((id, name)) = &s.monitoring {
        d.set("Audio", "MonitoringDeviceId", id); // ✅ (« default » constaté)
        d.set("Audio", "MonitoringDeviceName", name); // ✅
    }

    if s.vod_track {
        // « Activer la piste VOD Twitch » (Paramètres → Sortie). Mode simple : la VOD utilise la
        // piste 2. Clés du mode avancé aussi écrites pour qu'un passage en avancé la conserve.
        // VERIFY(OBS) : noms de clés relevés dans le code d'OBS 30+ (window-basic-settings),
        // à confirmer dans un basic.ini 33.0.3 après avoir coché l'option à la main.
        // OBS n'ajoute cette piste que si le service est « Twitch ».
        d.set("SimpleOutput", "VodTrackEnabled", "true");
        d.set("AdvOut", "VodTrackEnabled", "true");
        d.set("AdvOut", "VodTrackIndex", "2");
    }
    d.set("Stream1", "IgnoreRecommended", "false"); // ✅
    d.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(fps: u32) -> ProfileSpec {
        ProfileSpec {
            name: "LiveSetup - FPS Compétitif".into(),
            base: (2560, 1440),
            output: (1920, 1080),
            fps,
            downscale: "lanczos".into(),
            encoder: ids::simple_encoder("nvenc").unwrap(),
            video_bitrate_kbps: 6000,
            audio_bitrate_kbps: 160,
            nvenc_preset: Some("p5".into()),
            x264_preset: None,
            recording_format: Some("hybrid_mp4".into()),
            recording_quality: None,
            sample_rate: 48000,
            monitoring: Some(("{0.0.0.00000000}.{abc}".into(), "Casque".into())),
            vod_track: false,
            delay_sec: 0,
        }
    }

    #[test]
    fn generates_expected_keys() {
        let ini = IniDoc::parse(&basic_ini(&spec(60)));
        assert_eq!(ini.get("General", "Name").as_deref(), Some("LiveSetup - FPS Compétitif"));
        assert_eq!(ini.get("SimpleOutput", "StreamEncoder").as_deref(), Some("nvenc"));
        assert_eq!(ini.get("Video", "BaseCX").as_deref(), Some("2560"));
        assert_eq!(ini.get("Video", "OutputCY").as_deref(), Some("1080"));
        assert_eq!(ini.get("Video", "FPSCommon").as_deref(), Some("60"));
        assert_eq!(ini.get("Audio", "MonitoringDeviceId").as_deref(), Some("{0.0.0.00000000}.{abc}"));
        assert!(ini.get("Stream1", "Key").is_none());
    }

    #[test]
    fn vod_track_only_when_asked() {
        let off = IniDoc::parse(&basic_ini(&spec(60)));
        assert!(off.get("SimpleOutput", "VodTrackEnabled").is_none());
        let on = IniDoc::parse(&basic_ini(&ProfileSpec { vod_track: true, ..spec(60) }));
        assert_eq!(on.get("SimpleOutput", "VodTrackEnabled").as_deref(), Some("true"));
        assert_eq!(on.get("AdvOut", "VodTrackIndex").as_deref(), Some("2"));
    }

    #[test]
    fn stream_delay_is_written_in_the_output_section() {
        let off = IniDoc::parse(&basic_ini(&spec(60)));
        assert_eq!(off.get("Output", "DelayEnable").as_deref(), Some("false"));
        let on = IniDoc::parse(&basic_ini(&ProfileSpec { delay_sec: 15, ..spec(60) }));
        assert_eq!(on.get("Output", "DelayEnable").as_deref(), Some("true"));
        assert_eq!(on.get("Output", "DelaySec").as_deref(), Some("15"));
        assert_eq!(on.get("Output", "DelayPreserve").as_deref(), Some("true"));
    }

    #[test]
    fn uncommon_fps_uses_integer_mode() {
        let ini = IniDoc::parse(&basic_ini(&spec(120)));
        assert_eq!(ini.get("Video", "FPSType").as_deref(), Some("1"));
        assert_eq!(ini.get("Video", "FPSInt").as_deref(), Some("120"));
    }
}
