//! Transitions animées des looks ([`KINDS`]) : un Stinger OBS fabriqué sur ce PC.
//!
//! L'interface dessine la transition (`ui/ribbon.js`, `ui/ink-slash.js`, `ui/holo-wave.js`,
//! `ui/brush-slash.js`, `ui/paw-bloom.js` : le même
//! dessin que l'aperçu)
//! et l'encode en WebM VP9 transparent (`ui/transition-worker.js`). Ce module dit quel fichier il
//! faut ([`wanted`]), le garde en cache, et l'injection le copie à côté des overlays. La collection
//! générée le déclare comme transition courante : OBS la joue à **chaque** changement de scène,
//! qu'il vienne d'un clic, d'un raccourci, d'un Stream Deck ou de LiveSetup.
//!
//! Synchronisation : la scène change à `point_ms`, au milieu de la plage où l'écran est entièrement
//! couvert. Sans fichier en cache (outil en ligne de commande), OBS garde son fondu : jamais de
//! chemin cassé.

use crate::error::{Error, IoCtx, Result};
use crate::layout::Format;
use crate::overlay::{self, Branding};
use crate::paths::AppPaths;
use crate::util;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Nom du fichier dans le dossier des overlays.
pub const FILE: &str = "transition.webm";

/// Une transition : son nom dans OBS, l'instant du changement de scène et sa durée (mêmes nombres que
/// le dessin, contrôlés par un test).
#[derive(Debug, PartialEq)]
pub struct Kind {
    /// Identifiant du dessin (`Stinger.define` dans l'interface).
    pub id: &'static str,
    /// Nom affiché dans OBS (« Transitions de scène »).
    pub name: &'static str,
    pub point_ms: u32,
    pub duration_ms: u32,
    /// Le dessin utilise aussi la couleur secondaire : la changer refait le fichier.
    accent2: bool,
    /// Sources du dessin : une nouvelle version de LiveSetup refait le fichier.
    js: &'static [&'static str],
}

const INK_JS: &str = include_str!("../../livesetup-ui/ui/ink.js");
const NGP_ART_JS: &str = include_str!("../../livesetup-ui/ui/ngp-art.js");
const GIRLY_ART_JS: &str = include_str!("../../livesetup-ui/ui/girly-art.js");
pub const KINDS: &[Kind] = &[
    Kind { id: "ribbon", name: "LiveSetup - Neon Ribbon", point_ms: 620, duration_ms: 1400, accent2: false, js: &[include_str!("../../livesetup-ui/ui/ribbon.js")] },
    Kind { id: "ink", name: "LiveSetup - Ink Slash", point_ms: 550, duration_ms: 1200, accent2: false, js: &[include_str!("../../livesetup-ui/ui/ink-slash.js"), INK_JS] },
    Kind { id: "holo", name: "LiveSetup - Holo Wave", point_ms: 720, duration_ms: 1500, accent2: true, js: &[include_str!("../../livesetup-ui/ui/holo-wave.js")] },
    Kind { id: "ngp", name: "LiveSetup - NGP Brush Slash", point_ms: 660, duration_ms: 1400, accent2: true, js: &[include_str!("../../livesetup-ui/ui/brush-slash.js"), INK_JS, NGP_ART_JS] },
    Kind { id: "paw", name: "LiveSetup - Paw Stamp & Bloom", point_ms: 660, duration_ms: 1400, accent2: true, js: &[include_str!("../../livesetup-ui/ui/paw-bloom.js"), GIRLY_ART_JS] },
];

/// Transition du look, s'il en a une.
pub fn kind_of(theme: &str) -> Option<&'static Kind> {
    let id = overlay::THEMES.iter().find(|t| t.id == theme)?.transition;
    KINDS.iter().find(|k| k.id == id)
}

const WORKER_JS: &str = include_str!("../../livesetup-ui/ui/transition-worker.js");
const MAX_BYTES: usize = 24 * 1024 * 1024;
/// Transitions gardées en cache (une par look, couleurs et format).
const KEEP: usize = 8;

/// Fichier attendu : ce que l'interface doit dessiner s'il n'est pas en cache.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Wanted {
    pub key: String,
    /// Dessin à utiliser ([`Kind::id`]).
    pub id: &'static str,
    pub w: u32,
    pub h: u32,
    pub accent: String,
    pub accent2: String,
    pub bg: String,
}

/// `None` : ce look n'a pas de transition, ou elle est désactivée.
pub fn wanted(b: &Branding, theme: &str, format: Format) -> Option<Wanted> {
    let kind = kind_of(theme).filter(|_| b.transition)?;
    let (w, h) = match format {
        Format::Horizontal => (1920, 1080),
        Format::Vertical => (1080, 1920),
    };
    let (accent, accent2, bg) = (b.accent.to_ascii_uppercase(), b.accent2.to_ascii_uppercase(), b.background.to_ascii_uppercase());
    let second = if kind.accent2 { accent2.as_str() } else { "" };
    let key = util::sha256_hex(format!("{w}x{h}|{accent}|{second}|{bg}|{}|{}|{WORKER_JS}", kind.id, kind.js.concat()).as_bytes())[..20].to_string();
    Some(Wanted { key, id: kind.id, w, h, accent, accent2, bg })
}

fn dir(app: &AppPaths) -> PathBuf {
    app.state_dir.join("transitions")
}

/// Transition prête, relue et contrôlée.
pub fn cached(app: &AppPaths, w: &Wanted) -> Option<Vec<u8>> {
    let b = fs::read(dir(app).join(format!("{}.webm", w.key))).ok()?;
    check(&b).is_ok().then_some(b)
}

/// Range le fichier fabriqué par l'interface.
pub fn store(app: &AppPaths, key: &str, bytes: &[u8]) -> Result<()> {
    check(bytes)?;
    let d = dir(app);
    fs::create_dir_all(&d).ctx(&d)?;
    util::write_atomic(&d.join(format!("{key}.webm")), bytes)?;
    let mut old: Vec<_> = fs::read_dir(&d).ctx(&d)?.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "webm")).collect();
    old.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
    for f in old.iter().skip(KEEP) {
        let _ = fs::remove_file(f.path());
    }
    Ok(())
}

/// WebM complet avec piste transparente : en-tête EBML, type `webm`, `AlphaMode` = 1.
fn check(b: &[u8]) -> Result<()> {
    let has = |needle: &[u8]| b[..b.len().min(1024)].windows(needle.len()).any(|w| w == needle);
    let ok = (4096..=MAX_BYTES).contains(&b.len()) && b.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) && has(b"webm") && has(b"V_VP9") && has(&[0x53, 0xC0]);
    ok.then_some(()).ok_or_else(|| Error::Other("transition : fichier WebM inattendu".into()))
}

/// Entrée `transitions` d'une collection OBS.
/// ✅ OBS 33.0.3 : `obs_stinger_transition`, `tp_type` 0 = point de transition en millisecondes.
pub fn obs_entry(file: &Path, kind: &Kind) -> Value {
    json!({
        "name": kind.name,
        "id": "obs_stinger_transition",
        "settings": {
            "path": util::to_obs_path(file),
            "tp_type": 0,
            "transition_point": kind.point_ms,
            // Chargée en mémoire au démarrage d'OBS : départ immédiat, aucun accès disque en live.
            "preload": true,
            "hw_decode": false,
            "track_matte_enabled": false,
            "audio_monitoring": 0,
            "audio_fade_style": 0
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake() -> Vec<u8> {
        let mut b = vec![0x1A, 0x45, 0xDF, 0xA3];
        b.extend_from_slice(b"..webm..V_VP9..\x53\xC0\x81");
        b.resize(5000, 7);
        b
    }

    /// Le point de coupure et la durée viennent du dessin : OBS et l'aperçu ne peuvent pas diverger.
    #[test]
    fn timing_matches_the_drawing() {
        for k in KINDS {
            let js = k.js[0];
            let num = |name: &str| -> f64 {
                let at = js.find(&format!("{name} = ")).unwrap() + name.len() + 3;
                js[at..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().unwrap()
            };
            assert!(js.contains(&format!("define('{}'", k.id)));
            assert_eq!(num("POINT_MS") as u32, k.point_ms);
            assert_eq!((num("FRAMES") / num("FPS") * 1000.0) as u32, k.duration_ms);
            let cover = js.split("COVER = [").nth(1).unwrap().split(']').next().unwrap();
            let c: Vec<f64> = cover.split(',').map(|v| v.trim().parse::<f64>().unwrap() * k.duration_ms as f64).collect();
            assert!(c[0] + 50.0 < k.point_ms as f64 && (k.point_ms as f64) < c[1] - 100.0, "{} : coupure hors de la plage couverte {c:?}", k.id);
        }
        for t in overlay::THEMES {
            assert_eq!((kind_of(t.id).is_some(), t.transition_name.is_empty()), (true, false), "{}", t.id);
        }
    }

    /// Les overlays et la transition peignent avec le même pinceau et le même logo.
    #[test]
    fn overlay_and_transition_share_the_same_ink() {
        assert_eq!(INK_JS, include_str!("../../../templates/overlays/black-white/ink.js"), "copier templates/overlays/black-white/ink.js vers crates/livesetup-ui/ui/ink.js");
        assert_eq!(INK_JS, include_str!("../../../templates/overlays/team-ngp/ink.js"), "copier templates/overlays/black-white/ink.js vers templates/overlays/team-ngp/ink.js");
        assert_eq!(NGP_ART_JS, include_str!("../../../templates/overlays/team-ngp/ngp-art.js"), "copier templates/overlays/team-ngp/ngp-art.js vers crates/livesetup-ui/ui/ngp-art.js");
        assert_eq!(GIRLY_ART_JS, include_str!("../../../templates/overlays/girly/girly-art.js"), "copier templates/overlays/girly/girly-art.js vers crates/livesetup-ui/ui/girly-art.js");
    }

    #[test]
    fn wanted_follows_look_colors_and_format() {
        let mut b = Branding::default();
        let h = wanted(&b, "relax-deluxe", Format::Horizontal).unwrap();
        let v = wanted(&b, "relax-deluxe", Format::Vertical).unwrap();
        assert_eq!(((h.w, h.h), (v.w, v.h)), ((1920, 1080), (1080, 1920)));
        assert_ne!(h.key, v.key);
        b.accent = b.accent.to_lowercase();
        assert_eq!(wanted(&b, "relax-deluxe", Format::Horizontal).unwrap().key, h.key);
        b.accent = "#FF0000".into();
        assert_ne!(wanted(&b, "relax-deluxe", Format::Horizontal).unwrap().key, h.key);
        assert_ne!(wanted(&b, "black-white", Format::Horizontal).unwrap(), wanted(&b, "relax-deluxe", Format::Horizontal).unwrap());
        // La couleur secondaire ne refait que les dessins qui l'utilisent.
        let key = |b: &Branding, t: &str| wanted(b, t, Format::Horizontal).unwrap().key;
        let before = (key(&b, "holo-topo"), key(&b, "relax-deluxe"));
        b.accent2 = "#00FF00".into();
        assert_ne!(key(&b, "holo-topo"), before.0);
        assert_eq!(key(&b, "relax-deluxe"), before.1);
        b.transition = false;
        assert!(wanted(&b, "relax-deluxe", Format::Horizontal).is_none());
    }

    #[test]
    fn cache_accepts_only_transparent_webm_and_stays_small() {
        let root = std::env::temp_dir().join(format!("ls-tr-{}", util::short_id()));
        let app = AppPaths::at(&root);
        let w = |i: usize| Wanted { key: format!("k{i}"), id: "ink", w: 1920, h: 1080, accent: "#FFFFFF".into(), accent2: "#FFFFFF".into(), bg: "#000000".into() };
        assert!(cached(&app, &w(0)).is_none());
        assert!(store(&app, "k0", b"<html>").is_err());
        for i in 0..KEEP + 3 {
            store(&app, &w(i).key, &fake()).unwrap();
        }
        assert_eq!(fs::read_dir(dir(&app)).unwrap().count(), KEEP);
        store(&app, "k1", &fake()).unwrap();
        assert_eq!(cached(&app, &w(1)).unwrap(), fake());
        fs::remove_dir_all(root).unwrap();
    }
}
