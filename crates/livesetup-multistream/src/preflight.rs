//! Pré-vol du multistream : débit cumulé vs upload, 16:9 + 9:16 en parallèle, ports locaux,
//! VRAM, binaires. Fonction pure ([`run`]) : testable sans réseau ni OBS.

use crate::target::{Config, Feed, Mode, RelayHost};
use livesetup_core::detect::gpu::VramUsage;
use livesetup_core::preflight::Report;
use serde::Serialize;

/// Marge réseau : au-delà de 75 % de l'upload, avertissement ; au-delà de 90 %, blocage.
pub const WARN_RATIO: f64 = 0.75;
pub const FAIL_RATIO: f64 = 0.90;
/// Surcoût protocolaire RTMP/TCP estimé sur le débit vidéo+audio.
pub const OVERHEAD: f64 = 1.05;

#[derive(Debug, Clone, Default)]
pub struct Input {
    /// Débit de sortie OBS 16:9 (vidéo + audio), kb/s.
    pub horizontal_kbps: u32,
    /// Débit 9:16 (si une sortie verticale existe), kb/s.
    pub vertical_kbps: Option<u32>,
    /// Ports locaux : (port, rôle, libre ?, déjà pris par LiveSetup ?).
    pub ports: Vec<(u16, &'static str, bool, bool)>,
    pub vram: Option<VramUsage>,
    pub ffmpeg: bool,
    pub mediamtx: bool,
    /// obs-multi-rtmp détecté et chargé par OBS.
    pub multirtmp_loaded: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Budget {
    /// Upload sortant du PC de jeu, kb/s (surcoût compris).
    pub upload_needed_kbps: u32,
    pub upload_kbps: Option<u32>,
    /// Encodages vidéo simultanés côté PC.
    pub encodes: u32,
    pub streams_out: u32,
}

/// Calcule le budget réseau du mode choisi.
pub fn budget(cfg: &Config, inp: &Input) -> Budget {
    let rate = |f: Feed| match f {
        Feed::Horizontal => inp.horizontal_kbps,
        Feed::Vertical => inp.vertical_kbps.unwrap_or(0),
    };
    let vert = cfg.vertical_live && inp.vertical_kbps.is_some();
    let feeds: u32 = inp.horizontal_kbps + if vert { inp.vertical_kbps.unwrap_or(0) } else { 0 };
    let targets: Vec<_> = cfg.enabled().collect();
    let (raw, streams) = match cfg.mode {
        Mode::Off => (feeds, 1 + vert as u32),
        // Local : chaque cible repart du PC. VPS : un flux par source, le VPS duplique.
        Mode::Relay if cfg.relay.host == RelayHost::Local => (targets.iter().map(|t| rate(t.feed)).sum(), targets.len() as u32),
        Mode::Relay => (feeds, 1 + vert as u32),
        // Restream : un flux vers Restream (+ le 9:16 s'il part ailleurs).
        Mode::Restream => (feeds, 1 + vert as u32),
        // obs-multi-rtmp : sortie principale + une sortie par cible.
        Mode::MultiRtmp => (inp.horizontal_kbps + targets.iter().map(|t| rate(t.feed)).sum::<u32>(), 1 + targets.len() as u32),
    };
    Budget { upload_needed_kbps: (raw as f64 * OVERHEAD).round() as u32, upload_kbps: cfg.upload_kbps, encodes: 1 + vert as u32, streams_out: streams }
}

pub fn run(cfg: &Config, inp: &Input) -> (Report, Budget) {
    let mut r = Report::default();
    let b = budget(cfg, inp);
    let mbps = |k: u32| format!("{:.1} Mb/s", k as f64 / 1000.0);

    // ── Débit ────────────────────────────────────────────────────────────────
    match cfg.upload_kbps {
        Some(up) if up > 0 => {
            let ratio = b.upload_needed_kbps as f64 / up as f64;
            let msg = format!("upload nécessaire {} sur {} ({:.0} %) — {} flux sortant(s)", mbps(b.upload_needed_kbps), mbps(up), ratio * 100.0, b.streams_out);
            if ratio > FAIL_RATIO {
                r.fail("ms.upload", msg, Some("Saturation : réduis le débit, désactive une cible, ou passe par un VPS / Restream (un seul flux sortant)."));
            } else if ratio > WARN_RATIO {
                r.warn("ms.upload", msg, Some("Marge < 25 % : risque d'images perdues aux heures chargées."));
            } else {
                r.ok("ms.upload", msg);
            }
        }
        _ => r.warn("ms.upload", format!("upload inconnu : {} nécessaires", mbps(b.upload_needed_kbps)), Some("Lance « Tester le débit » (cible Twitch) ou saisis ton upload (speedtest).")),
    }
    if cfg.mode == Mode::Relay && cfg.relay.host == RelayHost::Local && b.streams_out > 1 {
        r.info("ms.relay.local", "relais local : 1 seul encodage, mais l'upload est multiplié par le nombre de cibles (un VPS l'évite)");
    }

    // ── 16:9 + 9:16 en parallèle ─────────────────────────────────────────────
    if cfg.vertical_live {
        match inp.vertical_kbps {
            Some(v) => r.warn(
                "ms.dual",
                format!("16:9 et 9:16 diffusés en parallèle : 2 encodages ({} + {})", mbps(inp.horizontal_kbps), mbps(v)),
                Some("Vérifie la charge GPU en jeu (GetStats : images sautées au rendu / à l'encodage)."),
            ),
            None => r.fail("ms.dual", "9:16 en direct demandé mais aucune sortie verticale préparée", Some("Prépare le Dual-Preview d'abord.")),
        }
    }
    if cfg.enabled().any(|t| t.feed == Feed::Vertical) && !cfg.vertical_live {
        r.warn("ms.dual.feed", "une cible attend le flux 9:16 mais le 9:16 n'est pas marqué « en direct »", None);
    }

    // ── Mode ─────────────────────────────────────────────────────────────────
    let n = cfg.enabled().count();
    match cfg.mode {
        Mode::Off => r.info("ms.mode", "multistream désactivé"),
        Mode::Relay | Mode::MultiRtmp if n == 0 => r.fail("ms.targets", "aucune cible active", Some("Ajoute au moins une cible.")),
        Mode::Relay => {
            if cfg.relay.host == RelayHost::Local {
                if !inp.mediamtx {
                    r.fail("ms.bin.mediamtx", "mediamtx.exe introuvable", Some("Place mediamtx.exe dans %APPDATA%\\LiveSetup\\bin (github.com/bluenviron/mediamtx, version ≥ 1.9)."));
                }
                if !inp.ffmpeg {
                    r.fail("ms.bin.ffmpeg", "ffmpeg.exe introuvable", Some("Place ffmpeg.exe dans %APPDATA%\\LiveSetup\\bin ou dans le PATH."));
                }
            } else if cfg.relay.vps_url.trim().is_empty() {
                r.fail("ms.vps", "adresse du VPS manquante", Some("Saisis l'adresse de ton VPS, par exemple rtmp://mon-vps.fr:1935."));
            }
        }
        Mode::Restream => r.info("ms.restream", "Restream : un seul flux sortant ; les cibles se gèrent dans le tableau de bord Restream"),
        Mode::MultiRtmp => match inp.multirtmp_loaded {
            Some(true) => r.ok("ms.multirtmp", "obs-multi-rtmp chargé par OBS"),
            Some(false) => r.fail("ms.multirtmp", "obs-multi-rtmp installé mais non chargé par OBS (incompatible avec cette version ?)", Some("Mets le plugin à jour pour OBS 33.")),
            None => r.fail("ms.multirtmp", "obs-multi-rtmp non installé", Some("Choisis le mode Relais ou Restream, ou installe le plugin.")),
        },
    }

    // ── Ports locaux ─────────────────────────────────────────────────────────
    for (port, role, free, ours) in &inp.ports {
        if *free || *ours {
            r.ok(&format!("ms.port.{port}"), format!("port {port} ({role}) disponible"));
        } else if cfg.mode == Mode::Relay && cfg.relay.host == RelayHost::Local && *role != "bus overlays" {
            r.fail(&format!("ms.port.{port}"), format!("port {port} ({role}) déjà utilisé par un autre programme"), Some("Change le port du relais dans les réglages avancés."));
        } else {
            r.warn(&format!("ms.port.{port}"), format!("port {port} ({role}) déjà utilisé"), None);
        }
    }

    // ── VRAM ─────────────────────────────────────────────────────────────────
    if let Some(v) = &inp.vram {
        let need = if cfg.vertical_live { livesetup_core::dual::VERTICAL_INSTANCE_VRAM_MB } else { 0 };
        let msg = format!("VRAM libre {} Mo / {} Mo", v.free_mb(), v.budget_mb);
        if v.free_mb() < 300 + need {
            r.warn("ms.vram", msg, Some("VRAM presque pleine : l'encodeur matériel peut perdre des images."));
        } else {
            r.ok("ms.vram", msg);
        }
    }
    (r, b)
}

/// Débit de sortie (vidéo + audio, kb/s) d'un profil OBS : mode Simple (`[SimpleOutput]
/// VBitrate/ABitrate` ✅) ou Avancé (`streamEncoder.json` → `bitrate` ✅, audio
/// `[AdvOut] Track1Bitrate`, 160 par défaut). `None` si illisible (débit à débit constant
/// inconnu, CQP…).
pub fn profile_bitrate_kbps(profile_dir: &std::path::Path) -> Option<u32> {
    let ini = livesetup_core::ini::IniDoc::parse(&std::fs::read_to_string(profile_dir.join("basic.ini")).ok()?);
    let num = |s: Option<String>| s.and_then(|v| v.trim().parse::<u32>().ok());
    if ini.get("Output", "Mode").as_deref() == Some("Advanced") {
        let enc: serde_json::Value = serde_json::from_slice(&std::fs::read(profile_dir.join("streamEncoder.json")).ok()?).ok()?;
        let v = enc["bitrate"].as_u64()? as u32;
        Some(v + num(ini.get("AdvOut", "Track1Bitrate")).unwrap_or(160))
    } else {
        Some(num(ini.get("SimpleOutput", "VBitrate")).unwrap_or(2500) + num(ini.get("SimpleOutput", "ABitrate")).unwrap_or(160))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::{Platform, RelaySettings, Target};
    use livesetup_core::preflight::Level;

    fn cfg(mode: Mode, n: usize, up: Option<u32>) -> Config {
        let targets = (0..n).map(|i| Target { id: format!("t{i}"), name: format!("T{i}"), platform: Platform::Custom, ingest: "rtmp://h/app".into(), enabled: true, feed: Feed::Horizontal }).collect();
        Config { mode, upload_kbps: up, targets, ..Default::default() }
    }
    fn inp() -> Input {
        Input { horizontal_kbps: 6000, ffmpeg: true, mediamtx: true, ..Default::default() }
    }
    fn level(r: &Report, id: &str) -> Level {
        r.checks.iter().find(|c| c.id == id).map(|c| c.level).unwrap()
    }

    #[test]
    fn reads_profile_bitrates() {
        let d = std::env::temp_dir().join(format!("ls-br-{}", livesetup_core::util::short_id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("basic.ini"), "[Output]\nMode=Simple\n[SimpleOutput]\nVBitrate=6000\nABitrate=160\n").unwrap();
        assert_eq!(profile_bitrate_kbps(&d), Some(6160));
        std::fs::write(d.join("basic.ini"), "[Output]\nMode=Advanced\n[AdvOut]\nTrack1Bitrate=192\n").unwrap();
        assert_eq!(profile_bitrate_kbps(&d), None, "streamEncoder.json absent");
        std::fs::write(d.join("streamEncoder.json"), r#"{"bitrate":8000,"rate_control":"CBR"}"#).unwrap();
        assert_eq!(profile_bitrate_kbps(&d), Some(8192));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn local_relay_multiplies_upload_vps_does_not() {
        let (r, b) = run(&cfg(Mode::Relay, 3, Some(30000)), &inp());
        assert_eq!(b.upload_needed_kbps, 18900);
        assert_eq!(level(&r, "ms.upload"), Level::Ok);
        let mut c = cfg(Mode::Relay, 3, Some(30000));
        c.relay = RelaySettings { host: RelayHost::Vps, vps_url: "rtmp://v:1935".into(), ..Default::default() };
        assert_eq!(budget(&c, &inp()).upload_needed_kbps, 6300);
        assert_eq!(budget(&cfg(Mode::Restream, 3, None), &inp()).upload_needed_kbps, 6300);
        assert_eq!(budget(&cfg(Mode::MultiRtmp, 2, None), &inp()).upload_needed_kbps, 18900);
    }

    #[test]
    fn upload_saturation_blocks() {
        let (r, _) = run(&cfg(Mode::Relay, 3, Some(20000)), &inp());
        assert_eq!(level(&r, "ms.upload"), Level::Fail, "18,9 / 20 Mb/s = 94 %");
        let (r, _) = run(&cfg(Mode::Relay, 3, Some(24000)), &inp());
        assert_eq!(level(&r, "ms.upload"), Level::Warn);
        let (r, _) = run(&cfg(Mode::Relay, 1, None), &inp());
        assert_eq!(level(&r, "ms.upload"), Level::Warn, "upload inconnu");
    }

    #[test]
    fn dual_parallel_is_flagged_and_missing_vertical_blocks() {
        let mut c = cfg(Mode::Restream, 0, Some(50000));
        c.vertical_live = true;
        let (r, b) = run(&c, &inp());
        assert_eq!(level(&r, "ms.dual"), Level::Fail);
        let i = Input { vertical_kbps: Some(4000), ..inp() };
        let (r, b2) = run(&c, &i);
        assert_eq!(level(&r, "ms.dual"), Level::Warn);
        assert_eq!((b.encodes, b2.encodes, b2.upload_needed_kbps), (1, 2, 10500));
    }

    #[test]
    fn missing_binaries_busy_ports_and_plugins() {
        let i = Input { ffmpeg: false, mediamtx: false, ports: vec![(1935, "RTMP relais", false, false), (4466, "bus overlays", false, true)], ..inp() };
        let (r, _) = run(&cfg(Mode::Relay, 1, Some(50000)), &i);
        assert_eq!(level(&r, "ms.bin.ffmpeg"), Level::Fail);
        assert_eq!(level(&r, "ms.bin.mediamtx"), Level::Fail);
        assert_eq!(level(&r, "ms.port.1935"), Level::Fail);
        assert_eq!(level(&r, "ms.port.4466"), Level::Ok, "port tenu par le daemon LiveSetup");
        let (r, _) = run(&cfg(Mode::MultiRtmp, 1, Some(50000)), &inp());
        assert_eq!(level(&r, "ms.multirtmp"), Level::Fail, "plugin absent");
        let (r, _) = run(&cfg(Mode::Relay, 0, Some(50000)), &inp());
        assert_eq!(level(&r, "ms.targets"), Level::Fail);
    }
}
