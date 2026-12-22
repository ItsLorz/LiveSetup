//! Schéma déclaratif d'un preset LiveSetup (`livesetup/preset@1`, TOML).
//! Spécification lisible : `docs/PRESET_SCHEMA.md`.
//!
//! Principes :
//! - **Partageable** : aucun secret, aucun identifiant de périphérique codé en dur
//!   (on référence des *rôles* résolus par la calibration locale).
//! - **Strict** : `deny_unknown_fields` partout sauf dans les tables `settings`
//!   (passées telles quelles à OBS) ⇒ une faute de frappe est une erreur, pas un réglage ignoré.
//! - **Abstrait mais échappable** : `kind` est un alias LiveSetup (cf. [`crate::obs::ids`]) ;
//!   `obs_id` permet d'utiliser n'importe quel type de source OBS (plugins tiers).

use crate::error::{Error, Result};
use crate::obs::ids;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub const SCHEMA_V1: &str = "livesetup/preset@1";

/// Clés interdites (insensible à la casse), où qu'elles apparaissent dans le fichier.
const FORBIDDEN_KEYS: &[&str] = &[
    "key", "stream_key", "streamkey", "password", "passwd", "server_password", "token", "secret",
    "auth", "authentication", "bearer", "oauth", "api_key", "apikey", "client_secret",
];

pub const AUDIO_ROLES: &[&str] = &["mic", "game", "chat", "music", "desktop", "monitoring"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub schema: String,
    pub meta: Meta,
    pub video: Video,
    pub output: Output,
    pub audio: Audio,
    #[serde(default)]
    pub overlay: Option<OverlayCfg>,
    #[serde(default)]
    pub sources: Vec<SourceSpec>,
    pub scenes: Vec<SceneSpec>,
    #[serde(default)]
    pub auto_context: Option<AutoContext>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub min_obs: String,
    #[serde(default)]
    pub tested_obs: Vec<String>,
}

/// `"monitor"` | `"base"` | `[largeur, hauteur]`
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum Res {
    Keyword(String),
    Size([u32; 2]),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Video {
    pub base: Res,
    pub output: Res,
    pub fps: u32,
    #[serde(default = "d_downscale")]
    pub downscale: String,
}
fn d_downscale() -> String {
    "lanczos".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Output {
    #[serde(default = "d_simple")]
    pub mode: String,
    pub encoders: Vec<String>,
    pub video_bitrate_kbps: u32,
    pub audio_bitrate_kbps: u32,
    #[serde(default)]
    pub nvenc_preset: Option<String>,
    #[serde(default)]
    pub x264_preset: Option<String>,
    #[serde(default)]
    pub recording_format: Option<String>,
    #[serde(default)]
    pub recording_quality: Option<String>,
}
fn d_simple() -> String {
    "simple".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Audio {
    #[serde(default = "d_rate")]
    pub sample_rate: u32,
    #[serde(default)]
    pub monitoring_role: Option<String>,
    #[serde(default)]
    pub inputs: Vec<AudioInput>,
}
fn d_rate() -> u32 {
    48_000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioInput {
    pub role: String,
    pub name: String,
    /// `global_mic` | `global_desktop` | `app_capture` | `device_input` | `device_output`
    pub kind: String,
    /// Exécutable capturé (kind = app_capture), ex. `Discord.exe`.
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub volume_db: f64,
    #[serde(default)]
    pub muted: bool,
    /// `off` | `monitor_only` | `monitor_and_output`
    #[serde(default)]
    pub monitoring: Option<String>,
    #[serde(default)]
    pub filters: Vec<FilterSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilterSpec {
    pub kind: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub obs_id: Option<String>,
    #[serde(default)]
    pub settings: toml::Table,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverlayCfg {
    pub theme: String,
    pub elements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceSpec {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub obs_id: Option<String>,
    /// Élément d'overlay (kind = overlay), ex. `starting_soon`.
    #[serde(default)]
    pub overlay: Option<String>,
    #[serde(default)]
    pub settings: toml::Table,
    #[serde(default)]
    pub filters: Vec<FilterSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneSpec {
    pub name: String,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub items: Vec<ItemSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemSpec {
    pub source: String,
    /// `"canvas"` : plein cadre (ratio conservé).
    #[serde(default)]
    pub fit: Option<String>,
    /// `[x, y, w, h]` en fraction du canvas.
    #[serde(default)]
    pub rect: Option<[f64; 4]>,
    /// `"fit"` (défaut, ratio conservé, bandes possibles) | `"cover"` (remplit + recadre) | `"stretch"`.
    #[serde(default)]
    pub scale: Option<String>,
    #[serde(default = "d_true")]
    pub visible: bool,
    #[serde(default)]
    pub locked: bool,
}
fn d_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AutoContext {
    #[serde(default = "d_debounce")]
    pub debounce_ms: u64,
    #[serde(default)]
    pub fallback_scene: Option<String>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}
fn d_debounce() -> u64 {
    2500
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub priority: i32,
    pub when: When,
    #[serde(default)]
    pub scene: Option<String>,
    #[serde(default)]
    pub mute: Vec<String>,
    #[serde(default)]
    pub unmute: Vec<String>,
    #[serde(default)]
    pub volume_db: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct When {
    /// Vrai tant qu'un de ces exécutables tourne (robuste à l'Alt-Tab).
    #[serde(default)]
    pub process_running: Vec<String>,
    /// Vrai si la fenêtre au premier plan appartient à l'un de ces exécutables.
    #[serde(default)]
    pub foreground_exe: Vec<String>,
    /// Vrai si le titre de la fenêtre au premier plan contient l'une de ces chaînes.
    #[serde(default)]
    pub window_title_contains: Vec<String>,
    /// Règle par défaut (toujours vraie).
    #[serde(default)]
    pub always: bool,
}

// ── Chargement ───────────────────────────────────────────────────────────────

/// Presets livrés, embarqués dans le binaire (aucun lien cassé possible). Un fichier du même
/// `meta.id` dans le dossier `presets/` utilisateur les remplace.
pub const BUILTIN: &[(&str, &str)] = &[
    ("fps-competitif.toml", include_str!("../../../presets/fps-competitif.toml")),
    ("lets-play.toml", include_str!("../../../presets/lets-play.toml")),
    ("live-irl.toml", include_str!("../../../presets/live-irl.toml")),
    ("just-chatting.toml", include_str!("../../../presets/just-chatting.toml")),
];

impl Preset {
    pub fn from_toml_str(src: &str) -> Result<Self> {
        let raw: toml::Value = toml::from_str(src).map_err(|e| Error::Toml(e.to_string()))?;
        let mut secrets = Vec::new();
        scan_secrets(&raw, "", &mut secrets);
        if !secrets.is_empty() {
            return Err(Error::Preset(format!(
                "clé(s) sensible(s) interdite(s) dans un preset partageable : {}",
                secrets.join(", ")
            )));
        }
        let p: Preset = toml::from_str(src).map_err(|e| Error::Toml(e.to_string()))?;
        let errors = p.validate();
        if !errors.is_empty() {
            return Err(Error::Preset(format!("{} : {}", p.meta.id, errors.join(" ; "))));
        }
        Ok(p)
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let s = std::fs::read_to_string(path).map_err(|e| Error::Io { path: path.into(), source: e })?;
        Self::from_toml_str(&s).map_err(|e| Error::Preset(format!("{} : {e}", path.display())))
    }

    /// Validation sémantique. Retourne la liste exhaustive des problèmes (vide = OK).
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        if self.schema != SCHEMA_V1 {
            e.push(format!("schema « {} » non supporté (attendu « {SCHEMA_V1} »)", self.schema));
        }
        if self.meta.id.is_empty() || !self.meta.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            e.push("meta.id doit être en kebab-case ASCII (a-z, 0-9, -)".into());
        }
        if parse_version(&self.meta.min_obs).is_none() {
            e.push(format!("meta.min_obs « {} » n'est pas une version x.y.z", self.meta.min_obs));
        }
        match &self.video.base {
            Res::Keyword(k) if k != "monitor" => e.push(format!("video.base « {k} » : attendu \"monitor\" ou [l, h]")),
            Res::Size([w, h]) if *w < 320 || *h < 240 || *w > 7680 || *h > 4320 => e.push("video.base hors limites".into()),
            _ => {}
        }
        match &self.video.output {
            Res::Keyword(k) if k != "base" => e.push(format!("video.output « {k} » : attendu \"base\" ou [l, h]")),
            Res::Size([w, h]) if *w < 320 || *h < 240 || *w > 7680 || *h > 4320 => e.push("video.output hors limites".into()),
            _ => {}
        }
        if !(1..=240).contains(&self.video.fps) {
            e.push("video.fps doit être entre 1 et 240".into());
        }
        if !["bilinear", "bicubic", "lanczos", "area"].contains(&self.video.downscale.as_str()) {
            e.push(format!("video.downscale « {} » inconnu", self.video.downscale));
        }
        if self.output.mode != "simple" {
            e.push("output.mode : seul \"simple\" est supporté en itération 1".into());
        }
        if self.output.encoders.is_empty() {
            e.push("output.encoders ne peut pas être vide".into());
        }
        for enc in &self.output.encoders {
            if ids::simple_encoder(enc).is_none() {
                e.push(format!("encodeur « {enc} » inconnu"));
            }
        }
        if !(500..=50_000).contains(&self.output.video_bitrate_kbps) {
            e.push("output.video_bitrate_kbps doit être entre 500 et 50000".into());
        }

        // Noms uniques : sources vidéo + audio + scènes partagent l'espace de noms d'OBS.
        let mut names = HashSet::new();
        let mut check_name = |n: &str, e: &mut Vec<String>| {
            if n.trim().is_empty() {
                e.push("nom vide".into());
            } else if !names.insert(n.to_string()) {
                e.push(format!("nom « {n} » utilisé deux fois (OBS exige des noms uniques)"));
            }
        };
        let (mut has_global_mic, mut has_global_desktop) = (0, 0);
        for a in &self.audio.inputs {
            check_name(&a.name, &mut e);
            if !AUDIO_ROLES.contains(&a.role.as_str()) {
                e.push(format!("audio « {} » : rôle « {} » inconnu", a.name, a.role));
            }
            match a.kind.as_str() {
                "global_mic" => has_global_mic += 1,
                "global_desktop" => has_global_desktop += 1,
                "app_capture" if a.app.as_deref().is_none_or(|s| !s.to_lowercase().ends_with(".exe")) => {
                    e.push(format!("audio « {} » : app_capture exige app = \"xxx.exe\"", a.name))
                }
                "app_capture" | "device_input" | "device_output" => {}
                k => e.push(format!("audio « {} » : kind « {k} » inconnu", a.name)),
            }
            if let Some(m) = &a.monitoring {
                if ids::monitoring_type(m).is_none() {
                    e.push(format!("audio « {} » : monitoring « {m} » inconnu", a.name));
                }
            }
            for f in &a.filters {
                validate_filter(f, &a.name, &mut e);
            }
        }
        if has_global_mic > 4 || has_global_desktop > 2 {
            e.push("OBS limite à 4 micros globaux et 2 sorties bureau globales".into());
        }
        if let Some(r) = &self.audio.monitoring_role {
            if !AUDIO_ROLES.contains(&r.as_str()) {
                e.push(format!("audio.monitoring_role « {r} » inconnu"));
            }
        }

        let elements: Vec<&str> = self.overlay.as_ref().map(|o| o.elements.iter().map(String::as_str).collect()).unwrap_or_default();
        if let Some(o) = &self.overlay {
            for el in &o.elements {
                if !crate::overlay::ELEMENTS.contains(&el.as_str()) {
                    e.push(format!("overlay.elements : « {el} » inconnu"));
                }
            }
            if !o.theme.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                e.push("overlay.theme : nom de dossier invalide".into());
            }
        }
        for s in &self.sources {
            check_name(&s.name, &mut e);
            if s.obs_id.is_none() && ids::source_kind(&s.kind).is_none() {
                e.push(format!("source « {} » : kind « {} » inconnu (utiliser obs_id pour un type tiers)", s.name, s.kind));
            }
            if s.kind == "overlay" {
                match &s.overlay {
                    None => e.push(format!("source « {} » : overlay = \"<élément>\" requis", s.name)),
                    Some(el) if !elements.contains(&el.as_str()) => {
                        e.push(format!("source « {} » : l'élément « {el} » n'est pas listé dans overlay.elements", s.name))
                    }
                    _ => {}
                }
            }
            for f in &s.filters {
                validate_filter(f, &s.name, &mut e);
            }
        }
        let scene_names: HashSet<&str> = self.scenes.iter().map(|s| s.name.as_str()).collect();
        for s in &self.scenes {
            check_name(&s.name, &mut e);
        }
        if self.scenes.is_empty() {
            e.push("au moins une scène est requise".into());
        }
        let source_names: HashSet<&str> = self
            .sources
            .iter()
            .map(|s| s.name.as_str())
            .chain(self.audio.inputs.iter().filter(|a| !a.kind.starts_with("global_")).map(|a| a.name.as_str()))
            .collect();
        for s in &self.scenes {
            for it in &s.items {
                if !source_names.contains(it.source.as_str()) && !scene_names.contains(it.source.as_str()) {
                    e.push(format!("scène « {} » : source « {} » inexistante", s.name, it.source));
                }
                if it.source == s.name {
                    e.push(format!("scène « {} » s'inclut elle-même", s.name));
                }
                if it.fit.is_some() == it.rect.is_some() {
                    e.push(format!("scène « {} » / « {} » : préciser fit OU rect", s.name, it.source));
                }
                if let Some(sc) = &it.scale {
                    if !["fit", "cover", "stretch"].contains(&sc.as_str()) {
                        e.push(format!("scale « {sc} » inconnu (fit | cover | stretch)"));
                    }
                }
                if let Some(f) = &it.fit {
                    if f != "canvas" {
                        e.push(format!("fit « {f} » inconnu (seul \"canvas\" est supporté)"));
                    }
                }
                if let Some([x, y, w, h]) = it.rect {
                    if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) || w <= 0.0 || h <= 0.0 || x + w > 1.0001 || y + h > 1.0001 {
                        e.push(format!("scène « {} » / « {} » : rect hors canvas", s.name, it.source));
                    }
                }
            }
        }
        if let Some(ac) = &self.auto_context {
            let audio_names: HashSet<&str> = self.audio.inputs.iter().map(|a| a.name.as_str()).collect();
            if let Some(f) = &ac.fallback_scene {
                if !scene_names.contains(f.as_str()) {
                    e.push(format!("auto_context.fallback_scene « {f} » inexistante"));
                }
            }
            for r in &ac.rules {
                if let Some(sc) = &r.scene {
                    if !scene_names.contains(sc.as_str()) {
                        e.push(format!("règle « {} » : scène « {sc} » inexistante", r.name));
                    }
                }
                for n in r.mute.iter().chain(&r.unmute).chain(r.volume_db.keys()) {
                    if !audio_names.contains(n.as_str()) {
                        e.push(format!("règle « {} » : entrée audio « {n} » inexistante", r.name));
                    }
                }
                let w = &r.when;
                if !w.always && w.process_running.is_empty() && w.foreground_exe.is_empty() && w.window_title_contains.is_empty() {
                    e.push(format!("règle « {} » : condition `when` vide", r.name));
                }
            }
        }
        e
    }

    pub fn summary(&self) -> PresetSummary {
        PresetSummary {
            id: self.meta.id.clone(),
            name: self.meta.name.clone(),
            version: self.meta.version.clone(),
            description: self.meta.description.clone(),
            tags: self.meta.tags.clone(),
            scenes: self.scenes.iter().map(|s| s.name.clone()).collect(),
            fps: self.video.fps,
            bitrate_kbps: self.output.video_bitrate_kbps,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub tags: Vec<String>,
    pub scenes: Vec<String>,
    pub fps: u32,
    pub bitrate_kbps: u32,
}

fn validate_filter(f: &FilterSpec, owner: &str, e: &mut Vec<String>) {
    if f.obs_id.is_none() && ids::filter_kind(&f.kind).is_none() {
        e.push(format!("« {owner} » : filtre « {} » inconnu (utiliser obs_id pour un filtre tiers)", f.kind));
    }
}

fn scan_secrets(v: &toml::Value, path: &str, out: &mut Vec<String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, child) in t {
                let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                if FORBIDDEN_KEYS.contains(&k.to_ascii_lowercase().as_str()) {
                    out.push(p.clone());
                }
                scan_secrets(child, &p, out);
            }
        }
        toml::Value::Array(a) => {
            for (i, child) in a.iter().enumerate() {
                scan_secrets(child, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// `"33.0.3"` → `(33, 0, 3)`.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let mut it = s.trim().split('.').map(|p| p.parse::<u32>().ok());
    Some((it.next()??, it.next().unwrap_or(Some(0))?, it.next().unwrap_or(Some(0))?))
}

/// Charge les presets embarqués puis ceux du dossier `dir` (qui priment à `meta.id` égal).
pub fn load_all(dir: Option<&Path>) -> (Vec<Preset>, Vec<String>) {
    let mut out: Vec<Preset> = Vec::new();
    let mut errors = Vec::new();
    for (file, src) in BUILTIN {
        match Preset::from_toml_str(src) {
            Ok(p) => out.push(p),
            Err(e) => errors.push(format!("{file} (embarqué) : {e}")),
        }
    }
    if let Some(dir) = dir {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "toml")).collect();
            files.sort();
            for f in files {
                match Preset::from_file(&f) {
                    Ok(p) => {
                        out.retain(|q| q.meta.id != p.meta.id);
                        out.push(p);
                    }
                    Err(e) => errors.push(e.to_string()),
                }
            }
        }
    }
    (out, errors)
}

pub fn find(id: &str, dir: Option<&Path>) -> Result<Preset> {
    let (all, errors) = load_all(dir);
    all.into_iter().find(|p| p.meta.id == id).ok_or_else(|| {
        Error::NotFound(format!(
            "preset « {id} »{}",
            if errors.is_empty() { String::new() } else { format!(" (erreurs : {})", errors.join(" | ")) }
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_presets_are_valid() {
        let (all, errors) = load_all(None);
        assert!(errors.is_empty(), "{errors:#?}");
        let ids: Vec<_> = all.iter().map(|p| p.meta.id.as_str()).collect();
        assert_eq!(ids, ["fps-competitif", "lets-play", "live-irl", "just-chatting"]);
    }

    #[test]
    fn secrets_are_rejected_anywhere() {
        let src = BUILTIN[0].1.replace(
            "name = \"Webcam\"\n",
            "name = \"Webcam\"\nsettings = { nested = { Stream_Key = \"live_123\" } }\n",
        );
        let err = Preset::from_toml_str(&src).unwrap_err().to_string();
        assert!(err.contains("settings.nested.Stream_Key"), "{err}");
    }

    #[test]
    fn dangling_references_are_reported() {
        let src = BUILTIN[0].1.replace("source = \"Capture Écran\", fit", "source = \"Inexistante\", fit");
        let err = Preset::from_toml_str(&src).unwrap_err().to_string();
        assert!(err.contains("Inexistante"), "{err}");
    }

    #[test]
    fn typos_are_errors_not_silent() {
        let src = BUILTIN[0].1.replace("fps = 60", "fps = 60\nfsp = 30");
        assert!(Preset::from_toml_str(&src).is_err());
    }

    #[test]
    fn versions() {
        assert_eq!(parse_version("33.0.3"), Some((33, 0, 3)));
        assert_eq!(parse_version("31"), Some((31, 0, 0)));
        assert_eq!(parse_version("abc"), None);
    }
}
