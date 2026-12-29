//! Injection « 1 clic » : plan (dry-run + pré-vol) puis application transactionnelle.
//!
//! ```text
//! build_plan  ──► Plan { fichiers en mémoire, rapport de pré-vol, étapes manuelles }
//!    │                (aucune écriture : c'est le dry-run)
//! apply ─► 1. OBS fermé ? sinon fermeture propre (WM_CLOSE), jamais en plein live, ou refus
//!          2. pré-vol sans échec bloquant
//!          3. snapshot horodaté (profils, collections, global.ini, user.ini, overlays)
//!          4. écritures atomiques : overlays → profil → collection → auto_context
//!             └─ échec ⇒ restauration automatique du snapshot, OBS rouvert s'il l'était
//!          5. relance d'OBS : --profile "<nom>" --collection "<nom>"
//! ```
//!
//! Ce que LiveSetup n'écrit **jamais** : `global.ini`, `user.ini` (la sélection passe par la
//! ligne de commande d'OBS ; seule exception, la fenêtre « Chat Twitch », voir
//! [`docks`]), `service.json` et les réglages d'encodeur du profil (conservés octet
//! pour octet d'une injection à l'autre, sans être lus), la disposition des docks
//! (sauf la place de cette fenêtre, à sa première pose), les profils/collections qu'il n'a pas créés.

use crate::backup::{self, SnapshotStore};
use crate::config::UserConfig;
use crate::detect::{audio, video, Detection};
use crate::error::{Error, IoCtx, Result};
use crate::obs::{collection, docks, ids, plugins, profile, vertical, websocket};
use crate::{layout, overlay, secrets, transition};
use crate::paths::{AppPaths, ObsPaths};
use crate::preflight::{self, Report};
use crate::preset::{self, AutoContext, Preset, Res, Rule};
use crate::{process, util};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PROFILE_PREFIX: &str = "LiveSetup - ";
pub const MARKER_FILE: &str = "livesetup.json";

/// Fichier lu par le daemon (`%APPDATA%\LiveSetup\auto_context.json`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct AutoContextFile {
    pub preset_id: String,
    pub profile: String,
    pub collection: String,
    pub debounce_ms: u64,
    pub fallback_scene: Option<String>,
    pub rules: Vec<Rule>,
    /// Scène « Pause » du style (rôle `brb`) : touche Pause du Streamdeck. Absente des fichiers
    /// écrits avant la v1.0 → repli sur une scène nommée « Pause ».
    #[serde(default)]
    pub pause_scene: Option<String>,
    /// Scène de chaque raccourci (`starting`, `game`, `just_chatting`, `pause_scene`, `ending`).
    /// Absent des fichiers écrits avant la v1.1 → repli sur les noms des scènes d'OBS.
    #[serde(default)]
    pub scenes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OwnedRegistry {
    pub profile_dirs: BTreeSet<String>,
    pub collection_files: BTreeSet<String>,
}

impl OwnedRegistry {
    pub fn load(app: &AppPaths) -> Self {
        std::fs::read(app.owned_registry()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlannedFile {
    pub path: PathBuf,
    /// `create` | `replace`
    pub action: &'static str,
    pub bytes: usize,
    #[serde(skip)]
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub preset_id: String,
    pub preset_version: String,
    pub profile_name: String,
    pub profile_dir: PathBuf,
    pub collection_name: String,
    pub collection_file: PathBuf,
    pub overlay_dir: PathBuf,
    pub encoder: String,
    pub canvas: (u32, u32),
    pub output: (u32, u32),
    pub fps: u32,
    pub video_kbps: u32,
    pub devices: collection::ResolvedDevices,
    pub files: Vec<PlannedFile>,
    pub overlay_names: Vec<String>,
    pub scenes: Vec<String>,
    pub theme: String,
    #[serde(skip)]
    pub overlay_files: Vec<(String, String)>,
    /// Masques de la caméra (PNG) et transition (WebM), écrits à côté des overlays.
    #[serde(skip)]
    pub media: Vec<(String, Vec<u8>)>,
    #[serde(skip)]
    pub profile_files: Vec<(String, String)>,
    /// Collection générée, **avant** reprise des scènes du dock vertical : la reprise est refaite
    /// une fois OBS fermé (il enregistre ses dernières modifications en fermant).
    #[serde(skip)]
    pub collection_base: String,
    /// Twitch + TikTok : overlays 9:16 et sortie du module vertical.
    #[serde(skip)]
    pub vertical: Option<VerticalPlan>,
    /// Fenêtre « Chat Twitch » d'OBS.
    #[serde(skip)]
    pub chat_dock: docks::ChatDock,
    pub preflight: Report,
    /// Ce qui reste manuel (documenté, affiché à l'utilisateur).
    pub manual_steps: Vec<String>,
}

/// Partie 9:16 d'une configuration Twitch + TikTok : ses scènes sont dans la même collection (canevas
/// d'Aitum Vertical), ses overlays dans leur propre dossier.
#[derive(Debug, Clone)]
pub struct VerticalPlan {
    pub overlay_dir: PathBuf,
    pub overlay_files: Vec<(String, String)>,
    pub media: Vec<(String, Vec<u8>)>,
    pub video_kbps: u32,
    /// Diffusion par clé : le module a besoin d'une sortie. Inutile avec TikTok LIVE Studio.
    pub needs_output: bool,
    pub plugin_config: PathBuf,
}

pub struct PlanInput<'a> {
    pub preset: &'a Preset,
    pub cfg: &'a UserConfig,
    pub det: &'a Detection,
    pub obs: &'a ObsPaths,
    pub app: &'a AppPaths,
    /// Racine des ressources (`templates/`), `None` = templates embarqués.
    pub assets: Option<&'a Path>,
}

/// Scènes 9:16 pour le canevas d'Aitum Vertical : (collection 9:16, fichiers à écrire, taille).
fn build_vertical(inp: &PlanInput, devices: &collection::ResolvedDevices, urls: &BTreeMap<String, String>, obs_version: u64) -> Result<(serde_json::Value, VerticalPlan, (u32, u32))> {
    let format = layout::Format::Vertical;
    let theme = inp.preset.overlay.as_ref().map(|o| overlay::pick_theme(&inp.cfg.branding.theme, &o.theme)).unwrap_or("");
    let mut p = layout::adapt(inp.preset, format, theme);
    if inp.cfg.branding.goal.enabled {
        layout::add_goal(&mut p, format, theme);
    }
    let overlay_dir = inp.app.overlays_dir().join(format!("{}-9x16", inp.preset.meta.id));
    let elements = p.overlay.as_ref().map(|o| o.elements.clone()).unwrap_or_default();
    let mut overlay_files = overlay::render_set(theme, &elements, &inp.cfg.branding.for_format(format), inp.assets)?;
    // Les alertes 16:9 et 9:16 s'affichent ensemble : une seule des deux sonne.
    for (_, html) in overlay_files.iter_mut().filter(|(n, _)| n == "alerts.html") {
        *html = html.replacen(r#"data-element="alerts""#, r#"data-element="alerts" data-mute="1""#, 1);
    }
    let plugin_config = vertical::plugin_config(inp.obs);
    let canvas = vertical::canvas_size(&plugin_config);
    let media = collection::cam_masks(&p, canvas, theme);
    let files = overlay::file_map(&overlay_dir, &overlay_files);
    let v = collection::build(
        &p,
        &collection::CollectionCtx { name: String::new(), canvas, obs_version, overlay_files: &files, overlay_urls: urls, devices, vod_safe: false, theme, mask_dir: &overlay_dir, transition: None },
    )?;
    let video_kbps = crate::autobitrate::effective(p.output.video_bitrate_kbps, inp.cfg.bitrate_kbps);
    Ok((v, VerticalPlan { overlay_dir, overlay_files, media, video_kbps, needs_output: !inp.cfg.tiktok_studio, plugin_config }, canvas))
}

/// Application de musique capturée par défaut quand le style n'a pas de source « Musique ».
pub const MUSIC_APP: &str = "Spotify.exe";

/// Ajoute une source « Musique » (capture de Spotify) si le style n'en a pas : la case « Exclure
/// ma musique de la rediffusion » doit fonctionner quel que soit le style. Retourne `true` si ajoutée.
fn ensure_music_input(p: &mut preset::Preset) -> bool {
    if p.audio.inputs.iter().any(|a| a.role == "music") {
        return false;
    }
    let name = if p.audio.inputs.iter().any(|a| a.name == "Musique") { "Musique (LiveSetup)" } else { "Musique" };
    p.audio.inputs.push(preset::AudioInput {
        role: "music".into(),
        name: name.into(),
        kind: "app_capture".into(),
        app: Some(MUSIC_APP.into()),
        volume_db: -20.0,
        muted: false,
        monitoring: None,
        filters: vec![],
    });
    true
}

fn action_for(p: &Path) -> &'static str {
    if p.exists() {
        "replace"
    } else {
        "create"
    }
}

pub fn build_plan(inp: &PlanInput) -> Result<Plan> {
    // Chat + alertes sur toutes les scènes, et réagencement 9:16 si le format vertical est choisi.
    let format = layout::Format::parse(&inp.cfg.format);
    let theme = inp.preset.overlay.as_ref().map(|o| overlay::pick_theme(&inp.cfg.branding.theme, &o.theme)).unwrap_or("");
    let mut adapted = layout::adapt(inp.preset, format, theme);
    if inp.cfg.branding.goal.enabled {
        layout::add_goal(&mut adapted, format, theme);
    }
    // Piste VOD Twitch sans musique : seulement si Twitch fait partie des destinations.
    let vod = inp.cfg.vod_safe && format == layout::Format::Horizontal && inp.cfg.destination() != crate::destination::Destination::Tiktok;
    let music_added = vod && ensure_music_input(&mut adapted);
    let p = &adapted;
    let det = inp.det;
    let mut r = Report::default();
    let mut manual = vec!["Saisir la clé de stream dans OBS → Paramètres → Stream (jamais écrite par LiveSetup).".to_string()];

    // ── OBS ──────────────────────────────────────────────────────────────────
    let obs_version = det.obs.as_ref().and_then(|o| o.version_tuple());
    match (&det.obs, obs_version) {
        (Some(o), Some(v)) => {
            let min = preset::parse_version(&p.meta.min_obs).unwrap_or((0, 0, 0));
            if v < min {
                r.fail("obs.version", format!("OBS {} < version minimale {} du preset", o.version.as_deref().unwrap_or("?"), p.meta.min_obs), Some("Mets OBS à jour."));
            } else if !p.meta.tested_obs.iter().any(|t| preset::parse_version(t).map(|t| t.0) == Some(v.0)) {
                r.warn("obs.version", format!("OBS {}.{}.{} : branche non testée pour ce preset (testé : {})", v.0, v.1, v.2, p.meta.tested_obs.join(", ")), Some("Vérifie la collection après relance (voir docs/TEST_PLAN.md)."));
            } else {
                r.ok("obs.version", format!("OBS {}.{}.{}", v.0, v.1, v.2));
            }
        }
        (Some(_), None) => r.warn("obs.version", "version d'OBS illisible", None),
        (None, _) => r.warn("obs.install", "OBS introuvable : les fichiers seront écrits mais OBS ne sera pas relancé", Some("Installe OBS Studio ou définis LIVESETUP_OBS_INSTALL.")),
    }
    if !det.obs_running.is_empty() {
        let pids: Vec<String> = det.obs_running.iter().map(u32::to_string).collect();
        r.info("obs.running", format!("OBS est ouvert (PID {}) : il sera fermé proprement avant l'écriture puis relancé", pids.join(", ")));
    }
    if !inp.obs.config_dir.is_dir() {
        r.fail("obs.config", format!("dossier de configuration OBS absent : {}", inp.obs.config_dir.display()), Some("Lance OBS une fois pour qu'il crée sa configuration."));
    }

    // ── Modules requis ───────────────────────────────────────────────────────
    if let Some(o) = &det.obs {
        let mut needed: BTreeSet<&str> = BTreeSet::new();
        for s in &p.sources {
            if let Some(k) = ids::source_kind(&s.kind).filter(|_| s.obs_id.is_none()) {
                needed.insert(k.plugin);
            }
            for f in &s.filters {
                if let Some(k) = ids::filter_kind(&f.kind) {
                    needed.insert(k.plugin);
                }
            }
        }
        for a in &p.audio.inputs {
            needed.insert("win-wasapi");
            for f in &a.filters {
                if let Some(k) = ids::filter_kind(&f.kind) {
                    needed.insert(k.plugin);
                }
            }
        }
        let missing: Vec<&str> = needed.iter().copied().filter(|m| !o.has_plugin(m)).collect();
        if missing.is_empty() {
            r.ok("obs.plugins", format!("modules présents : {}", needed.iter().copied().collect::<Vec<_>>().join(", ")));
        } else {
            r.fail("obs.plugins", format!("modules OBS manquants : {}", missing.join(", ")), Some("Réinstalle OBS (installation complète) ou retire ces sources du preset."));
        }
        for s in p.sources.iter().filter(|s| s.obs_id.is_some()) {
            r.warn("obs.plugins.custom", format!("source « {} » : type tiers « {} » non vérifiable", s.name, s.obs_id.as_deref().unwrap_or_default()), None);
        }
    }

    // ── Encodeur ────────────────────────────────────────────────────────────
    let encoder = match p.output.encoders.iter().find(|e| det.encoders.contains(e)) {
        Some(e) => {
            if Some(e) == p.output.encoders.first() {
                r.ok("encoder", format!("encodeur : {e}"));
            } else {
                r.warn("encoder", format!("encodeur préféré indisponible, repli sur {e}"), None);
            }
            e.clone()
        }
        None if det.encoders.is_empty() => {
            r.warn("encoder", "aucun encodeur détecté : x264 (CPU) par sécurité", Some("En jeu, x264 coûte cher en CPU : vérifie la détection GPU."));
            "x264".into()
        }
        None => {
            r.warn("encoder", format!("aucun des encodeurs du preset n'est disponible ({}) : x264", det.encoders.join(", ")), None);
            "x264".into()
        }
    };

    // ── Résolution / fréquence ──────────────────────────────────────────────
    // Écran choisi à l'étape Matériel (s'il est encore branché), sinon l'écran principal.
    let chosen = inp.cfg.devices.monitor_id.as_deref().and_then(|id| det.displays.iter().find(|d| d.monitor_id.as_deref() == Some(id)));
    let primary = chosen.or_else(|| det.primary_display());
    let canvas = match &p.video.base {
        Res::Size([w, h]) => (*w, *h),
        _ => match primary {
            Some(d) => (d.width, d.height),
            None => {
                r.warn("video.base", "écran principal non détecté : canvas 1920×1080", None);
                (1920, 1080)
            }
        },
    };
    let output = match &p.video.output {
        Res::Size([w, h]) => (*w, *h),
        _ => canvas,
    };
    // Test de connexion : il peut abaisser le débit et l'image du style (jamais les augmenter).
    let style = crate::autobitrate::style_of(p, output, encoder != "x264");
    let crate::autobitrate::Video { output, fps, kbps: video_kbps } = crate::autobitrate::video(&style, output, inp.cfg);
    if encoder == "x264" && fps >= 60 {
        r.warn("encoder.cpu", "x264 en 60 i/s peut provoquer des pertes d'images en jeu", Some("Baisse à 30 i/s ou utilise un encodeur matériel."));
    }
    if output.0 > canvas.0 || output.1 > canvas.1 {
        r.warn("video.output", format!("sortie {}×{} supérieure au canvas {}×{} (agrandissement inutile)", output.0, output.1, canvas.0, canvas.1), None);
    }
    let (expected, label) = match format {
        layout::Format::Vertical => (9.0 / 16.0, "9:16"),
        layout::Format::Horizontal => (16.0 / 9.0, "16:9"),
    };
    if (canvas.0 as f64 / canvas.1 as f64 - expected).abs() > 0.02 {
        r.warn("video.ratio", format!("canvas {}×{} non {label} : les overlays seront étirés/décalés", canvas.0, canvas.1), Some("Utilise video.base = [1920, 1080] pour un écran ultra-large."));
    } else {
        let fmt = if format == layout::Format::Vertical { " (vertical, TikTok / Shorts)" } else { "" };
        r.ok("video.canvas", format!("canvas {}×{}{fmt} → sortie {}×{} @ {} i/s", canvas.0, canvas.1, output.0, output.1, fps));
    }
    if format == layout::Format::Vertical {
        r.info("format.vertical", "format vertical : webcam en haut, jeu au centre, chat en bas — profil séparé, ta version horizontale reste installée");
        manual.push(if inp.cfg.tiktok_studio {
            "TikTok LIVE Studio : ajoute la caméra « OBS Virtual Camera », puis « Passer en LIVE ». TikTok affiche déjà ses commentaires : masque la source « Chat » (icône œil) si tu ne streames que sur TikTok.".into()
        } else {
            "TikTok : récupère l'URL du serveur et la clé dans TikTok LIVE Producer (si ton compte y a accès), puis colle-les dans OBS → Paramètres → Stream (Personnalisé). TikTok affiche déjà ses commentaires : masque la source « Chat » (icône œil) si tu ne streames que sur TikTok.".into()
        });
    }
    if let Some(d) = primary {
        if d.refresh_hz > 0 && fps > d.refresh_hz {
            r.warn("video.fps", format!("{fps} i/s > fréquence de l'écran ({} Hz)", d.refresh_hz), None);
        }
    }

    // ── Audio (avec repli) ───────────────────────────────────────────────────
    let mut devices = collection::ResolvedDevices::default();
    if !inp.cfg.calibrated {
        r.warn("audio.calibration", "calibration non faite : périphériques par défaut de Windows", Some("Lance l'assistant de calibration (60 s)."));
    }
    for a in &p.audio.inputs {
        let list = if a.kind == "global_mic" || a.kind == "device_input" { &det.audio.inputs } else { &det.audio.outputs };
        if a.kind == "app_capture" {
            continue; // capture par application : aucun périphérique à résoudre
        }
        let (id, warn) = audio::resolve(inp.cfg.audio_mapping.get(&a.role), list);
        if let Some(w) = warn {
            r.warn(&format!("audio.{}", a.role), w, None);
        }
        devices.audio.insert(a.role.clone(), id);
    }
    let monitoring = p.audio.monitoring_role.as_ref().map(|role| {
        let saved = inp.cfg.audio_mapping.get(role);
        let (id, warn) = audio::resolve(saved, &det.audio.outputs);
        if let Some(w) = warn {
            r.warn("audio.monitoring", w, None);
        }
        let name = det.audio.outputs.iter().find(|d| d.id == id).map(|d| d.name.clone()).unwrap_or_else(|| "Par défaut".into());
        (id, name)
    });

    // ── Vidéo : webcam / écran ───────────────────────────────────────────────
    if p.sources.iter().any(|s| s.kind == "webcam") {
        let (id, note) = video::choose(inp.cfg.devices.webcam_device_id.as_deref(), &det.webcams, &det.harvested.webcams);
        devices.webcam = id;
        if let Some(n) = note {
            r.warn("video.webcam.saved", n, Some("Choisis la caméra dans « Mon matériel »."));
        }
        match &devices.webcam {
            Some(id) => {
                let name = video::name_of_obs_id(id);
                if det.webcams.iter().any(|d| d.obs_id.eq_ignore_ascii_case(id) || d.name == name) {
                    r.ok("video.webcam", format!("webcam « {name} » (branchée)"));
                } else {
                    r.warn("video.webcam", format!("webcam « {name} » non détectée en ce moment"), Some("Branche-la avant de lancer OBS."));
                }
            }
            None => {
                r.warn("video.webcam", "aucune webcam connue d'OBS : la source sera créée sans périphérique", None);
                manual.push("Ouvrir la source « Webcam » dans OBS et choisir le périphérique.".into());
            }
        }
    }
    if p.sources.iter().any(|s| s.kind == "display_capture") {
        devices.monitor = inp.cfg.devices.monitor_id.clone().or_else(|| primary.and_then(|d| d.monitor_id.clone()));
        if devices.monitor.is_none() {
            r.warn("video.monitor", "identifiant d'écran introuvable : OBS choisira l'écran par défaut", None);
        }
        // La capture montre tout l'écran, bureau compris : l'utilisateur doit le savoir.
        r.info("video.screen", "capture d'écran continue (Alt+Tab compris) : tout ce qui s'affiche sur cet écran est visible en live, notifications et messages aussi");
    }

    // ── Piste VOD Twitch ─────────────────────────────────────────────────────
    if vod {
        let app = p.audio.inputs.iter().find(|a| a.role == "music").and_then(|a| a.app.clone()).unwrap_or_else(|| MUSIC_APP.into());
        let how = if music_added { "source « Musique » ajoutée" } else { "source « Musique » existante" };
        r.ok("audio.vod", format!("rediffusion Twitch (piste 2) sans {app} : {how}, entendue en direct uniquement"));
        r.warn(
            "audio.vod.desktop",
            format!("{app} est aussi capté par « Audio Bureau » s'il joue sur la même sortie que le jeu"),
            Some("Windows : Paramètres → Système → Son → Mélangeur de volume → Spotify → sortie différente de celle du jeu (ex. casque USB / sortie secondaire). Sinon la musique reste dans la VOD via le son du PC."),
        );
    }

    // ── Overlays (rendus en mémoire) ─────────────────────────────────────────
    let overlay_dir = inp.app.overlays_dir().join(&p.meta.id);
    // Le thème choisi par l'utilisateur (marque) prime sur celui proposé par le preset.
    let brand = inp.cfg.branding.for_format(format);
    let overlay_files = match &p.overlay {
        Some(o) => match overlay::render_set(overlay::pick_theme(&brand.theme, &o.theme), &o.elements, &brand, inp.assets) {
            Ok(f) => {
                let n = f.iter().filter(|(n, _)| n.ends_with(".html")).count();
                r.ok("overlays", format!("{n} overlays « {} » prêts", overlay::theme_label(overlay::pick_theme(&inp.cfg.branding.theme, &o.theme))));
                f
            }
            Err(e) => {
                r.fail("overlays", e.to_string(), Some("Corrige la marque (couleurs #RRGGBB, pseudo)."));
                vec![]
            }
        },
        None => vec![],
    };
    let overlay_map = overlay::file_map(&overlay_dir, &overlay_files);
    let theme = p.overlay.as_ref().map(|o| overlay::pick_theme(&inp.cfg.branding.theme, &o.theme)).unwrap_or_default();
    let mut media = collection::cam_masks(p, canvas, theme);
    if !media.is_empty() {
        r.ok("video.webcam.frame", "caméra recadrée et découpée à la forme exacte du cadre, quelle que soit sa résolution");
    }
    let stinger = overlay_dir.join(transition::FILE);
    let wanted = transition::wanted(&inp.cfg.branding, theme, format).filter(|_| !overlay_files.is_empty());
    let mut has_transition = false;
    if let Some(w) = &wanted {
        match transition::cached(inp.app, w) {
            Some(bytes) => {
                r.ok("transition", "transition animée du look entre toutes les scènes");
                media.push((transition::FILE.into(), bytes));
                has_transition = true;
            }
            None => r.info("transition", "transition animée fabriquée au moment de « Préparer mon OBS » ; à défaut, OBS garde son fondu"),
        }
    }
    let widget_urls = secrets::widget_urls(inp.app);
    match inp.cfg.branding.twitch_channel() {
        Some(c) => r.ok("chat", format!("chat et alertes sur toutes les scènes (chaîne Twitch « {c} »)")),
        None if widget_urls.len() == 2 => r.ok("chat", "chat et alertes sur toutes les scènes (widgets externes)"),
        None => r.warn("chat", "chat et alertes ajoutés, mais aucune chaîne Twitch renseignée : ils resteront vides", Some("Ajoute ton pseudo Twitch dans Look → Réseaux.")),
    }
    let chat_dock = match inp.cfg.branding.twitch_channel() {
        _ if inp.cfg.hide_chat_dock => docks::ChatDock::Remove,
        Some(c) if inp.cfg.destination() != crate::destination::Destination::Tiktok => {
            r.ok("chat.dock", "fenêtre « Chat Twitch » dans OBS, pour lire et répondre");
            docks::ChatDock::Show(c)
        }
        _ => docks::ChatDock::Keep,
    };
    for el in widget_urls.keys() {
        r.info("widgets", format!("{el} : widget externe enregistré (remplace l'overlay local)"));
    }

    // ── Noms / collisions ────────────────────────────────────────────────────
    // ASCII uniquement : ces noms sont passés à OBS en ligne de commande (voir util::ascii_fold).
    let profile_name = util::ascii_fold(&format!("{PROFILE_PREFIX}{}", p.meta.name));
    let dir_name = format!("LiveSetup_{}", p.meta.id);
    let profile_dir = inp.obs.profiles_dir.join(&dir_name);
    let collection_file = inp.obs.scenes_dir.join(format!("{dir_name}.json"));
    let owned = OwnedRegistry::load(inp.app);
    if profile_dir.exists() && !owned.profile_dirs.contains(&dir_name) && !profile_dir.join(MARKER_FILE).exists() {
        r.fail("names.profile", format!("le profil « {dir_name} » existe et n'a pas été créé par LiveSetup"), Some("Renomme-le dans OBS : LiveSetup ne touche jamais un profil qu'il n'a pas créé."));
    }
    let coll_file_name = collection_file.file_name().unwrap().to_string_lossy().into_owned();
    // Le marqueur du profil jumeau (même nom `LiveSetup_<id>`) prouve aussi l'origine de la
    // collection : une réinstallation de LiveSetup (registre perdu) ne bloque pas l'utilisateur.
    let marked = profile_dir.join(MARKER_FILE).exists();
    if collection_file.exists() && !owned.collection_files.contains(&coll_file_name) && !marked {
        r.fail("names.collection", format!("la collection « {coll_file_name} » existe et n'a pas été créée par LiveSetup"), Some("Renomme-la dans OBS."));
    }
    if inp.obs.list_profiles().iter().any(|(d, n)| d != &dir_name && n.as_deref() == Some(profile_name.as_str())) {
        r.fail("names.profile", format!("un autre profil porte déjà le nom « {profile_name} »"), None);
    }
    if inp.obs.list_collections().iter().any(|(f, n)| f != &coll_file_name && n.as_deref() == Some(profile_name.as_str())) {
        r.fail("names.collection", format!("une autre collection porte déjà le nom « {profile_name} »"), None);
    }

    // ── Espace disque ────────────────────────────────────────────────────────
    for (what, path) in [("config OBS", &inp.obs.config_dir), ("données LiveSetup", &inp.app.state_dir)] {
        match preflight::disk_free(path) {
            Some(f) if f < 100 * 1024 * 1024 => r.fail("disk", format!("{what} : moins de 100 Mo libres"), None),
            Some(f) if f < 500 * 1024 * 1024 => r.warn("disk", format!("{what} : {} Mo libres", f / 1024 / 1024), None),
            Some(f) => r.ok("disk", format!("{what} : {} Go libres", f / 1024 / 1024 / 1024)),
            None => r.info("disk", format!("{what} : espace libre inconnu")),
        }
    }

    // ── Auto-context / websocket ─────────────────────────────────────────────
    let ac = p.auto_context.clone().unwrap_or_default();
    if !ac.rules.is_empty() {
        match inp.obs.websocket_config() {
            Some(w) if w.enabled => r.ok("websocket", format!("obs-websocket actif (port {})", w.port)),
            _ => r.info("websocket", "serveur obs-websocket désactivé : LiveSetup l'activera pendant l'injection (option « Auto-Context »)"),
        }
    }

    // ── Contenu des fichiers ─────────────────────────────────────────────────
    let encoder_info = ids::simple_encoder(&encoder).expect("encodeur validé");
    if video_kbps < p.output.video_bitrate_kbps {
        r.ok("output.bitrate", format!("Débit vidéo adapté à ta connexion : {video_kbps} kb/s (style : {} kb/s)", p.output.video_bitrate_kbps));
    }
    let ini = profile::basic_ini(&profile::ProfileSpec {
        name: profile_name.clone(),
        base: canvas,
        output,
        fps,
        downscale: p.video.downscale.clone(),
        encoder: encoder_info,
        video_bitrate_kbps: video_kbps,
        audio_bitrate_kbps: p.output.audio_bitrate_kbps,
        nvenc_preset: p.output.nvenc_preset.clone(),
        x264_preset: p.output.x264_preset.clone(),
        recording_format: p.output.recording_format.clone(),
        recording_quality: p.output.recording_quality.clone(),
        sample_rate: p.audio.sample_rate,
        monitoring,
        vod_track: vod,
        delay_sec: inp.cfg.stream_delay_sec,
    });
    if inp.cfg.stream_delay_sec > 0 {
        r.info("output.delay", format!("délai du stream (anti stream-hack) : {} s", inp.cfg.stream_delay_sec));
    }
    let marker = serde_json::to_string_pretty(&serde_json::json!({
        "generator": "LiveSetup",
        "preset_id": p.meta.id,
        "preset_version": p.meta.version,
        "generated_utc": util::utc_iso(util::now_unix()),
    }))?;
    let coll = collection::build(
        p,
        &collection::CollectionCtx {
            name: profile_name.clone(),
            canvas,
            obs_version: ids::obs_version_int(obs_version.unwrap_or((30, 0, 0))),
            overlay_files: &overlay_map,
            overlay_urls: &widget_urls,
            devices: &devices,
            vod_safe: vod,
            theme,
            mask_dir: &overlay_dir,
            transition: has_transition.then_some(stinger.as_path()),
        },
    );
    // Twitch + TikTok : les scènes 9:16 vont dans le canevas du module vertical, sans rien à placer.
    let dock = format == layout::Format::Horizontal
        && inp.cfg.destination() == crate::destination::Destination::Both
        && obs_version.is_none_or(|v| v >= crate::destination::VERTICAL_MIN_OBS)
        && plugins::find(&plugins::detect(det.obs.as_ref().map(|o| o.install_dir.as_path()), Some(inp.obs)), plugins::PluginKind::VerticalDock).is_some();
    let mut vertical_plan = None;
    let mut collection_base = String::new();
    let coll_json = match coll {
        Ok(mut v) => {
            if dock {
                match build_vertical(inp, &devices, &widget_urls, ids::obs_version_int(obs_version.unwrap_or((30, 0, 0)))) {
                    Ok((side, plan, size)) => {
                        let n = vertical::merge(&mut v, &side, size);
                        r.ok("vertical.scenes", format!("{n} scènes 9:16 ajoutées au module vertical, reliées aux scènes 16:9"));
                        vertical_plan = Some(plan);
                    }
                    Err(e) => r.fail("vertical.scenes", e.to_string(), None),
                }
            }
            collection_base = serde_json::to_string_pretty(&v)?;
            let (json, n) = with_foreign_canvases(&collection_file, &collection_base)?;
            if n > 0 {
                r.info("collection.canvas", format!("{n} scène(s) du dock vertical conservée(s) telles quelles"));
            }
            json
        }
        Err(e) => {
            r.fail("collection", e.to_string(), None);
            String::new()
        }
    };
    let ac_file = AutoContextFile {
        preset_id: p.meta.id.clone(),
        profile: profile_name.clone(),
        collection: profile_name.clone(),
        debounce_ms: ac.debounce_ms,
        fallback_scene: ac.fallback_scene.clone(),
        rules: ac.rules.clone(),
        pause_scene: p.scenes.iter().find(|s| s.role.as_deref() == Some("brb")).map(|s| s.name.clone()),
        scenes: crate::live::scene_keys(&p.scenes),
    };
    let ac_json = serde_json::to_string_pretty(&ac_file)?;

    let profile_files = vec![("basic.ini".to_string(), ini), (MARKER_FILE.to_string(), marker)];
    let mut files: Vec<PlannedFile> = profile_files
        .iter()
        .map(|(n, c)| {
            let path = profile_dir.join(n);
            PlannedFile { action: action_for(&path), bytes: c.len(), content: c.clone(), path }
        })
        .collect();
    files.push(PlannedFile { action: action_for(&collection_file), bytes: coll_json.len(), content: coll_json, path: collection_file.clone() });
    let acp = inp.app.auto_context_file();
    files.push(PlannedFile { action: action_for(&acp), bytes: ac_json.len(), content: ac_json, path: acp });

    Ok(Plan {
        preset_id: p.meta.id.clone(),
        preset_version: p.meta.version.clone(),
        profile_name: profile_name.clone(),
        profile_dir,
        collection_name: profile_name,
        collection_file,
        overlay_names: overlay_files.iter().map(|(n, _)| n.clone()).collect(),
        scenes: p.scenes.iter().map(|s| s.name.clone()).collect(),
        theme: theme.to_string(),
        overlay_dir,
        encoder,
        canvas,
        output,
        fps,
        video_kbps,
        devices,
        files,
        overlay_files,
        media,
        profile_files,
        collection_base,
        vertical: vertical_plan,
        chat_dock,
        preflight: r,
        manual_steps: manual,
    })
}

/// Collection à écrire : `base` + scènes d'un autre canvas (dock Aitum Vertical) présentes dans le
/// fichier actuel, telles qu'OBS les a écrites. Retourne aussi leur nombre.
fn with_foreign_canvases(current: &Path, base: &str) -> Result<(String, usize)> {
    let old = std::fs::read(current).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let Some(old) = old else { return Ok((base.to_string(), 0)) };
    let mut v: serde_json::Value = serde_json::from_str(base)?;
    let n = collection::carry_foreign_canvases(&old, &mut v);
    Ok((serde_json::to_string_pretty(&v)?, n))
}

/// Contrôle « OBS fermé » : réel, ou neutralisé pour les tests sur dossier factice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ObsGuard {
    System,
    #[doc(hidden)]
    AssumeStopped,
    /// Tests : OBS considéré comme ouvert.
    #[doc(hidden)]
    AssumeRunning,
}

impl ObsGuard {
    pub fn check(self) -> Result<()> {
        match self {
            ObsGuard::AssumeStopped => Ok(()),
            ObsGuard::AssumeRunning => Err(Error::ObsRunning(vec![0])),
            ObsGuard::System => {
                let pids = process::obs_pids();
                if pids.is_empty() {
                    Ok(())
                } else {
                    Err(Error::ObsRunning(pids))
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApplyOptions {
    /// Si OBS est ouvert : demander sa fermeture propre (sinon : refus).
    pub close_obs: bool,
    pub close_timeout: Duration,
    pub relaunch: bool,
    pub guard: ObsGuard,
    pub keep_snapshots: usize,
    /// Active le serveur obs-websocket (OBS fermé) : requis par l'Auto-Context.
    pub enable_websocket: bool,
    /// Collection « compagnon » (Dual-Preview, 2e instance 9:16) : écrite **sans fermer OBS**,
    /// car ni le profil ni la collection ne sont ceux qu'OBS a ouverts (refus sinon) ; le
    /// fichier d'Auto-Context du daemon n'est pas remplacé ; pas de relance ni de WebSocket.
    pub companion: bool,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        ApplyOptions {
            close_obs: false,
            close_timeout: Duration::from_secs(20),
            relaunch: true,
            guard: ObsGuard::System,
            keep_snapshots: 20,
            enable_websocket: false,
            companion: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    pub snapshot_id: String,
    pub written: Vec<PathBuf>,
    pub obs_was_running: bool,
    pub launched_pid: Option<u32>,
    pub websocket: Option<websocket::Outcome>,
    pub profile_name: String,
    pub collection_name: String,
    pub scenes: Vec<String>,
    pub notes: Vec<String>,
}

/// Étapes de l'injection, publiées pour l'UI (barre de progression).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Closing,
    Snapshot,
    Writing,
    Websocket,
    Launching,
    Done,
}

pub fn apply(plan: &Plan, obs: &ObsPaths, app: &AppPaths, install: Option<&Path>, opts: &ApplyOptions) -> Result<ApplyReport> {
    apply_with_progress(plan, obs, app, install, opts, &|_| {})
}

pub fn apply_with_progress(
    plan: &Plan,
    obs: &ObsPaths,
    app: &AppPaths,
    install: Option<&Path>,
    opts: &ApplyOptions,
    progress: &dyn Fn(Step),
) -> Result<ApplyReport> {
    let closed_by_us = std::cell::Cell::new(false);
    let r = apply_steps(plan, obs, app, install, opts, progress, &closed_by_us);
    // Échec après avoir fermé OBS : l'utilisateur le retrouve ouvert, sur sa propre sélection.
    match (r, install) {
        (Err(e), Some(dir)) if closed_by_us.get() && opts.relaunch && process::obs_pids().is_empty() && !crate::backup::SnapshotStore::new(app).pending() => Err(match process::reopen_obs(dir) {
            Ok(_) => Error::Other(format!("{e}. OBS a été rouvert.")),
            Err(_) => e,
        }),
        (r, _) => r,
    }
}

fn apply_steps(
    plan: &Plan,
    obs: &ObsPaths,
    app: &AppPaths,
    install: Option<&Path>,
    opts: &ApplyOptions,
    progress: &dyn Fn(Step),
    closed_by_us: &std::cell::Cell<bool>,
) -> Result<ApplyReport> {
    app.ensure()?;
    let _lock = backup::OpLock::acquire(app)?;
    let store = SnapshotStore::new(app);
    let mut notes = Vec::new();
    if !plan.preflight.passed() {
        let f: Vec<String> = plan.preflight.failures().iter().map(|c| c.message.clone()).collect();
        return Err(Error::Preflight(f.join(" ; ")));
    }

    // 1. OBS doit être fermé — proprement (sauf collection compagnon, que l'OBS ouvert ignore).
    let mut was_running = false;
    progress(Step::Closing);
    if opts.companion {
        let sel = obs.active_selection();
        let dir = plan.profile_dir.file_name().map(|d| d.to_string_lossy().into_owned());
        let file = plan.collection_file.file_name().map(|d| d.to_string_lossy().into_owned());
        let in_use = sel.profile_dir.is_some() && sel.profile_dir == dir
            || sel.scene_collection_file.as_deref().map(|f| Some(format!("{f}.json")) == file || Some(f.to_string()) == file).unwrap_or(false);
        if in_use && opts.guard.check().is_err() {
            return Err(Error::Other("ce profil / cette collection 9:16 est celle qu'OBS a ouverte : ferme OBS ou repasse sur ta collection principale, puis recommence".into()));
        }
        was_running = opts.guard.check().is_err();
    } else if let Err(Error::ObsRunning(pids)) = opts.guard.check() {
        was_running = true;
        if !opts.close_obs {
            return Err(Error::ObsRunning(pids));
        }
        if !process::close_obs(obs, opts.close_timeout)? {
            return Err(Error::Other("OBS ne s'est pas fermé (stream/enregistrement en cours ou confirmation affichée ?) : rien n'a été modifié".into()));
        }
        closed_by_us.set(true);
        opts.guard.check()?;
    }

    // Restauration précédente interrompue : à terminer d'abord, et seulement OBS fermé (lui seul
    // peut avoir ces fichiers ouverts). Puis réparation / ménage des restes d'une écriture coupée.
    if store.pending() {
        opts.guard.check()?;
        notes.extend(store.recover()?);
    }
    let mut dirs = vec![obs.profiles_dir.clone(), obs.scenes_dir.clone(), obs.config_dir.clone(), app.overlays_dir(), app.data_dir.clone()];
    dirs.extend(obs.profiles_dir.parent().map(Path::to_path_buf));
    dirs.extend(obs.scenes_dir.parent().map(Path::to_path_buf));
    for d in dirs {
        notes.extend(util::sweep_leftovers(&d));
    }

    // 2. Snapshot de tout ce qui peut être touché.
    progress(Step::Snapshot);
    let version = None::<String>;
    let snap = store.create(&backup::obs_targets(obs, app), &format!("avant injection {} {}", plan.preset_id, plan.preset_version), version)?;

    // 3. Écritures. Ordre : ce que référencent les autres d'abord (overlays → collection).
    let mut written = Vec::new();
    progress(Step::Writing);
    let result = (|| -> Result<()> {
        if !plan.overlay_files.is_empty() {
            overlay::write_set_with(&plan.overlay_dir, &plan.overlay_files, &plan.media)?;
            written.push(plan.overlay_dir.clone());
        }
        if let Some(v) = &plan.vertical {
            overlay::write_set_with(&v.overlay_dir, &v.overlay_files, &v.media)?;
            written.push(v.overlay_dir.clone());
        }
        util::write_dir_atomic_keep(&plan.profile_dir, &plan.profile_files)?;
        written.push(plan.profile_dir.clone());
        let acp = app.auto_context_file();
        for f in plan.files.iter().filter(|f| !f.path.starts_with(&plan.profile_dir) && !(opts.companion && f.path == acp)) {
            if f.path == plan.collection_file {
                let (json, _) = with_foreign_canvases(&plan.collection_file, &plan.collection_base)?;
                util::write_atomic(&f.path, json.as_bytes())?;
            } else {
                util::write_atomic(&f.path, f.content.as_bytes())?;
            }
            written.push(f.path.clone());
        }
        let mut owned = OwnedRegistry::load(app);
        owned.profile_dirs.insert(plan.profile_dir.file_name().unwrap().to_string_lossy().into_owned());
        owned.collection_files.insert(plan.collection_file.file_name().unwrap().to_string_lossy().into_owned());
        util::write_atomic(&app.owned_registry(), &serde_json::to_vec_pretty(&owned)?)?;
        // Vérification post-écriture : chaque overlay référencé existe (aucun lien cassé).
        for n in plan.overlay_files.iter().map(|(n, _)| n).chain(plan.media.iter().map(|(n, _)| n)) {
            let p = plan.overlay_dir.join(n);
            if !p.exists() {
                return Err(Error::Integrity(format!("overlay manquant après écriture : {}", p.display())));
            }
        }
        if let Some(v) = &plan.vertical {
            if let Some((n, _)) = v.overlay_files.iter().find(|(n, _)| !v.overlay_dir.join(n).exists()) {
                return Err(Error::Integrity(format!("overlay 9:16 manquant après écriture : {n}")));
            }
        }
        Ok(())
    })();
    if let Err(e) = result {
        let back = if opts.companion {
            // OBS peut être ouvert sur une autre collection : seuls les fichiers du 9:16 reviennent.
            store.restore_paths(&snap.id, &[plan.overlay_dir.clone(), plan.profile_dir.clone(), plan.collection_file.clone(), app.owned_registry()])
        } else {
            let guard = opts.guard;
            store.restore_locked(&snap.id, &move || guard.check()).map(|_| ())
        };
        return Err(Error::Other(match back {
            Ok(()) => format!("injection annulée, état d'origine restauré ({e})"),
            Err(b) => format!("injection annulée ({e}), et le retour à l'état d'origine a échoué ({b}). Ferme OBS puis restaure la sauvegarde {} avec « Aide », puis « Revenir en arrière »", snap.id),
        }));
    }
    let _ = store.prune(opts.keep_snapshots);
    store.protect_legacy();

    // Fenêtre « Chat Twitch » (user.ini est dans le snapshot). Un confort : un échec n'annule rien.
    if !opts.companion {
        match opts.guard.check().and_then(|_| docks::apply(obs, &plan.chat_dock)) {
            Ok(true) => written.push(obs.user_ini.clone()),
            Ok(false) => {}
            Err(e) => notes.push(format!("fenêtre du chat non ajoutée à OBS : {e}")),
        }
    }

    // Sortie « TikTok » vide du module vertical, s'il n'en a aucune. Un échec se voit au moment d'envoyer
    // la clé : l'interface propose alors la saisie dans le panneau.
    if let Some(v) = plan.vertical.as_ref().filter(|v| v.needs_output && !opts.companion) {
        if let Err(e) = opts.guard.check().and_then(|_| vertical::ensure_output(&v.plugin_config, v.video_kbps)) {
            notes.push(format!("sortie TikTok du module vertical non préparée : {e}"));
        }
    }

    // 4. Serveur obs-websocket (hors snapshot : il contient un mot de passe, que LiveSetup ne
    //    recopie jamais ; activer le serveur est sans effet sur le reste de la config).
    let mut ws = None;
    if opts.enable_websocket && !opts.companion {
        progress(Step::Websocket);
        match websocket::enable(obs) {
            Ok(o) => ws = Some(o),
            Err(e) => notes.push(format!("serveur WebSocket non activé : {e}")),
        }
    }

    // 5. Relance (OBS sélectionne et persiste lui-même profil + collection).
    let mut launched = None;
    progress(Step::Launching);
    if opts.relaunch && !opts.companion {
        match install {
            Some(dir) => launched = Some(process::launch_obs(dir, &plan.profile_name, &plan.collection_name)?),
            None => notes.push("OBS non relancé (installation introuvable)".into()),
        }
    }
    progress(Step::Done);
    Ok(ApplyReport {
        snapshot_id: snap.id,
        written,
        obs_was_running: was_running,
        launched_pid: launched,
        websocket: ws,
        profile_name: plan.profile_name.clone(),
        collection_name: plan.collection_name.clone(),
        scenes: plan.scenes.clone(),
        notes,
    })
}

/// Utilitaire pour le daemon/UI : charge le fichier d'Auto-Context.
pub fn load_auto_context(app: &AppPaths) -> Result<Option<AutoContextFile>> {
    let p = app.auto_context_file();
    match std::fs::read(&p) {
        Ok(b) => Ok(Some(serde_json::from_slice(&b)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).ctx(p),
    }
}

impl From<&AutoContext> for AutoContextFile {
    fn from(a: &AutoContext) -> Self {
        AutoContextFile { debounce_ms: a.debounce_ms, fallback_scene: a.fallback_scene.clone(), rules: a.rules.clone(), ..Default::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::{audio::AudioDevices, Harvested};
    use std::fs;

    fn fake_detection() -> Detection {
        Detection {
            obs: None,
            obs_paths: None,
            obs_selection: Default::default(),
            obs_running: vec![],
            gpus: vec![],
            encoders: vec!["nvenc".into(), "x264".into()],
            displays: vec![],
            audio: AudioDevices::default(),
            webcams: vec![],
            harvested: Harvested::default(),
            warnings: vec![],
        }
    }

    /// OBS « vierge » factice : un profil et une collection « Sans nom », comme après 1ᵉʳ lancement.
    fn fake_obs(root: &Path) -> ObsPaths {
        let cfg = root.join("obs-studio");
        fs::create_dir_all(cfg.join("basic/profiles/Sans_nom")).unwrap();
        fs::create_dir_all(cfg.join("basic/scenes")).unwrap();
        fs::write(cfg.join("basic/profiles/Sans_nom/basic.ini"), "[General]\nName=Sans nom\n").unwrap();
        fs::write(cfg.join("basic/scenes/Sans_nom.json"), r#"{"name":"Sans nom","sources":[]}"#).unwrap();
        fs::write(cfg.join("global.ini"), "[General]\nMaxLogs=10\n").unwrap();
        fs::write(cfg.join("user.ini"), "[Basic]\nProfile=Sans nom\nProfileDir=Sans_nom\nSceneCollection=Sans nom\nSceneCollectionFile=Sans_nom.json\n").unwrap();
        ObsPaths::from_config_dir(cfg, false)
    }

    fn opts() -> ApplyOptions {
        ApplyOptions { relaunch: false, guard: ObsGuard::AssumeStopped, ..Default::default() }
    }

    #[test]
    fn dry_run_writes_nothing() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let before = util::walk_files(&root).unwrap();
        let p = preset::find("fps-competitif", None).unwrap();
        let (cfg, det) = (UserConfig::default(), fake_detection());
        let plan = build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
        assert!(plan.preflight.passed(), "{:#?}", plan.preflight.failures());
        assert_eq!(plan.encoder, "nvenc");
        assert_eq!(util::walk_files(&root).unwrap(), before, "le dry-run n'écrit rien");
        assert!(!app.data_dir.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn apply_preserves_existing_and_is_idempotent() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let untouched = ["basic/profiles/Sans_nom/basic.ini", "basic/scenes/Sans_nom.json", "global.ini", "user.ini"];
        let snapshot_of = |r: &Path| untouched.iter().map(|f| fs::read(r.join("obs-studio").join(f)).unwrap()).collect::<Vec<_>>();
        let before = snapshot_of(&root);

        let p = preset::find("fps-competitif", None).unwrap();
        let (cfg, det) = (UserConfig::default(), fake_detection());
        let inp = PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None };
        let rep = apply(&build_plan(&inp).unwrap(), &obs, &app, None, &opts()).unwrap();

        assert_eq!(snapshot_of(&root), before, "aucun fichier OBS préexistant modifié");
        let coll: serde_json::Value = serde_json::from_slice(&fs::read(obs.scenes_dir.join("LiveSetup_fps-competitif.json")).unwrap()).unwrap();
        assert_eq!(coll["name"], "LiveSetup - FPS Competitif", "nom ASCII (argv OBS)");
        // Aucun lien cassé : chaque browser_source pointe vers un fichier existant.
        for s in coll["sources"].as_array().unwrap().iter().filter(|s| s["id"] == "browser_source") {
            let f = s["settings"]["local_file"].as_str().unwrap();
            assert!(Path::new(f).exists(), "overlay manquant : {f}");
        }
        for g in coll["groups"].as_array().unwrap() {
            let f = g["filters"][1]["settings"]["image_path"].as_str().unwrap();
            assert!(Path::new(f).exists(), "masque manquant : {f}");
        }
        assert!(obs.profiles_dir.join("LiveSetup_fps-competitif").join(MARKER_FILE).exists());
        let ac = load_auto_context(&app).unwrap().unwrap();
        assert_eq!(ac.collection, "LiveSetup - FPS Competitif");
        assert!(rep.profile_name.is_ascii() && rep.scenes.len() == 5 && rep.scenes.iter().any(|s| s == "Just Chatting"));

        // 2ᵉ injection : le profil appartient à LiveSetup → remplacement autorisé.
        let plan2 = build_plan(&inp).unwrap();
        assert!(plan2.preflight.passed(), "{:#?}", plan2.preflight.failures());
        assert!(plan2.files.iter().all(|f| f.action == "replace"));
        apply(&plan2, &obs, &app, None, &opts()).unwrap();

        // Rollback vers le snapshot initial : OBS revient exactement à l'état vierge.
        SnapshotStore::new(&app).restore(&rep.snapshot_id, &|| Ok(())).unwrap();
        assert!(!obs.profiles_dir.join("LiveSetup_fps-competitif").exists());
        assert!(!obs.scenes_dir.join("LiveSetup_fps-competitif.json").exists());
        assert_eq!(snapshot_of(&root), before);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Fenêtre « Chat Twitch » : posée à l'injection, retirée si l'option est coupée, et l'Historique
    /// rend le fichier d'origine.
    #[test]
    fn chat_dock_follows_the_setting_and_rolls_back() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let p = preset::find("fps-competitif", None).unwrap();
        let det = fake_detection();
        let before = fs::read_to_string(&obs.user_ini).unwrap() + "[BasicWindow]\nDockState=AAAA\n";
        let mut cfg = UserConfig::default();
        cfg.branding.socials = vec![overlay::Social { network: "twitch".into(), handle: "Lunaa".into() }];
        let run = |cfg: &UserConfig| apply(&build_plan(&PlanInput { preset: &p, cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap(), &obs, &app, None, &opts()).unwrap();

        let early = run(&cfg);
        assert!(early.notes.iter().any(|n| n.contains("fenêtre du chat")) && !early.written.contains(&obs.user_ini), "disposition d'OBS inconnue : plus tard");
        fs::write(&obs.user_ini, &before).unwrap();
        let first = run(&cfg);
        let now = fs::read_to_string(&obs.user_ini).unwrap();
        assert!(now.starts_with(&before) && now.contains("twitch.tv/popout/lunaa/chat") && first.written.contains(&obs.user_ini));
        assert!(!run(&cfg).written.contains(&obs.user_ini), "déjà en place : fichier non réécrit");
        cfg.destination = "tiktok".into();
        run(&cfg);
        assert_eq!(fs::read_to_string(&obs.user_ini).unwrap(), now, "TikTok seul : on n'y touche pas");
        cfg.hide_chat_dock = true;
        run(&cfg);
        assert!(!fs::read_to_string(&obs.user_ini).unwrap().contains("popout"));

        SnapshotStore::new(&app).restore(&first.snapshot_id, &|| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&obs.user_ini).unwrap(), before);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Dual-Preview : la collection 9:16 « compagnon » s'écrit à côté de la principale sans
    /// toucher à l'Auto-Context ni aux fichiers d'OBS existants ; refus si OBS l'a ouverte ;
    /// rollback exact (OBS 33.0.3 : mêmes fichiers que l'injection normale).
    #[test]
    fn companion_vertical_keeps_main_setup_and_rolls_back() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let p = preset::find("fps-competitif", None).unwrap();
        let det = fake_detection();
        let cfg = UserConfig::default();
        apply(&build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap(), &obs, &app, None, &opts()).unwrap();
        let ac_before = fs::read(app.auto_context_file()).unwrap();
        let untouched = ["global.ini", "user.ini", "basic/scenes/LiveSetup_fps-competitif.json", "basic/profiles/LiveSetup_fps-competitif/basic.ini"];
        let read_all = || untouched.iter().map(|f| fs::read(obs.config_dir.join(f)).unwrap()).collect::<Vec<_>>();
        let before = read_all();

        let vcfg = UserConfig { format: "vertical".into(), ..UserConfig::default() };
        let vplan = build_plan(&PlanInput { preset: &p, cfg: &vcfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
        let companion = ApplyOptions { companion: true, ..opts() };
        let rep = apply(&vplan, &obs, &app, None, &companion).unwrap();
        assert!(rep.launched_pid.is_none() && rep.websocket.is_none());
        assert!(obs.scenes_dir.join("LiveSetup_fps-competitif-vertical.json").exists());
        assert_eq!(crate::dual::vertical_profile_name(&obs, "fps-competitif").as_deref(), Some("LiveSetup - FPS Competitif (Vertical)"));
        let vini = fs::read_to_string(obs.profiles_dir.join("LiveSetup_fps-competitif-vertical/basic.ini")).unwrap();
        assert!(vini.contains("BaseCX=1080") && vini.contains("BaseCY=1920"), "canevas 9:16");
        assert_eq!(fs::read(app.auto_context_file()).unwrap(), ac_before, "Auto-Context du 16:9 conservé");
        assert_eq!(read_all(), before, "rien de la config principale n'a bougé");

        // OBS ouvert sur la collection principale : la compagnon s'écrit quand même.
        let running = ApplyOptions { companion: true, guard: ObsGuard::AssumeRunning, ..opts() };
        let rep2 = apply(&vplan, &obs, &app, None, &running).unwrap();
        assert!(rep2.obs_was_running);
        // OBS ouvert SUR la collection 9:16 : refus (il l'écraserait en fermant), rien d'écrit.
        fs::write(&obs.user_ini, "[Basic]\nProfile=V\nProfileDir=LiveSetup_fps-competitif-vertical\nSceneCollection=V\nSceneCollectionFile=LiveSetup_fps-competitif-vertical\n").unwrap();
        let snaps = SnapshotStore::new(&app).list().len();
        assert!(apply(&vplan, &obs, &app, None, &running).is_err());
        assert_eq!(SnapshotStore::new(&app).list().len(), snaps, "refus avant tout snapshot / écriture");
        fs::write(&obs.user_ini, &before[1]).unwrap();

        // Rollback vers le snapshot pris avant l'écriture 9:16.
        SnapshotStore::new(&app).restore(&rep.snapshot_id, &|| Ok(())).unwrap();
        assert!(!obs.profiles_dir.join("LiveSetup_fps-competitif-vertical").exists());
        assert!(!obs.scenes_dir.join("LiveSetup_fps-competitif-vertical.json").exists());
        assert_eq!(read_all(), before);
        fs::remove_dir_all(&root).unwrap();
    }

    /// Twitch + TikTok avec le module vertical : scènes 9:16 dans la même collection, overlays à part,
    /// alertes 9:16 muettes, sortie TikTok préparée ; une relance ne double rien.
    #[test]
    fn both_destinations_write_the_vertical_scenes_without_any_manual_step() {
        std::thread::scope(|s| {
            for p in preset::load_all(None).0 {
                s.spawn(move || vertical_scenes_of(p));
            }
        });
    }

    fn vertical_scenes_of(p: Preset) {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let dll = obs.config_dir.join("plugins/vertical-canvas/bin/64bit");
        fs::create_dir_all(&dll).unwrap();
        fs::write(dll.join("vertical-canvas.dll"), b"MZ").unwrap();
        let det = fake_detection();
        {
            for theme in overlay::THEMES {
                let mut cfg = UserConfig { destination: "both".into(), ..UserConfig::default() };
                cfg.branding.theme = theme.id.into();
                let build = || build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
                let what = format!("{} / {}", p.meta.id, theme.id);
                let (mut canvas, mut size) = (None, 0);
                for round in 0..2 {
                    let plan = build();
                    assert!(plan.vertical.as_ref().unwrap().needs_output && plan.preflight.checks.iter().any(|c| c.id == "vertical.scenes" && c.level == crate::preflight::Level::Ok), "{what}");
                    apply(&plan, &obs, &app, None, &opts()).unwrap();
                    let v: serde_json::Value = serde_json::from_slice(&fs::read(&plan.collection_file).unwrap()).unwrap();
                    let src = v["sources"].as_array().unwrap();
                    let ours: Vec<_> = src.iter().filter(|s| vertical::is_ours(s)).collect();
                    assert_eq!(ours.len(), plan.scenes.len(), "{what} : une scène 9:16 par scène");
                    let c = vertical::canvas_uuid(&v).unwrap().to_string();
                    if round == 1 {
                        assert_eq!((canvas.as_ref(), size), (Some(&c), src.len()), "{what} : relance identique");
                    }
                    (canvas, size) = (Some(c), src.len());
                    // Chaque élément pointe vers une source qui existe, chaque page locale vers un fichier écrit.
                    let all: Vec<_> = src.iter().chain(v["groups"].as_array().unwrap()).collect();
                    let ids: BTreeSet<_> = all.iter().map(|s| s["uuid"].as_str().unwrap()).collect();
                    let names: BTreeSet<_> = all.iter().map(|s| s["name"].as_str().unwrap()).collect();
                    assert_eq!((ids.len(), names.len()), (all.len(), all.len()), "{what} : noms et identifiants uniques");
                    for it in all.iter().flat_map(|s| s["settings"]["items"].as_array().into_iter().flatten()) {
                        assert!(ids.contains(it["source_uuid"].as_str().unwrap()), "{what} : {it}");
                    }
                    for f in all.iter().filter_map(|s| s["settings"]["local_file"].as_str()) {
                        assert!(Path::new(f).is_file(), "{what} : {f}");
                    }
                    assert_eq!(all.iter().filter(|s| s["id"] == "dshow_input").count(), usize::from(p.sources.iter().any(|s| s.kind == "webcam")), "{what} : caméra ouverte une fois");
                }
                let read = |d: &str| fs::read_to_string(app.overlays_dir().join(format!("{}{d}", p.meta.id)).join("alerts.html")).unwrap();
                assert!(read("-9x16").contains(r#"data-mute="1""#) && !read("").contains("data-mute"), "{what} : une seule alerte sonne");
            }
        }
        let conf = fs::read_to_string(vertical::plugin_config(&obs)).unwrap();
        assert!(conf.contains(r#""name": "TikTok""#));
        // TikTok LIVE Studio : mêmes scènes, aucune sortie nécessaire. Twitch seul : rien de vertical.
        let plan = |cfg: &UserConfig| build_plan(&PlanInput { preset: &p, cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
        assert!(!plan(&UserConfig { destination: "both".into(), tiktok_studio: true, ..Default::default() }).vertical.unwrap().needs_output);
        assert!(plan(&UserConfig::default()).vertical.is_none());
        fs::remove_dir_all(&root).unwrap();
    }

    /// Ré-injection : la clé et les réglages d'encodeur saisis dans OBS survivent, et une écriture
    /// du 9:16 qui échoue ne touche à rien d'autre.
    #[cfg(windows)]
    #[test]
    fn reinjection_keeps_the_stream_service_and_companion_failure_is_local() {
        use std::os::windows::fs::OpenOptionsExt;
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let p = preset::find("fps-competitif", None).unwrap();
        let (cfg, det) = (UserConfig::default(), fake_detection());
        let inp = PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None };
        apply(&build_plan(&inp).unwrap(), &obs, &app, None, &opts()).unwrap();
        let prof = obs.profiles_dir.join("LiveSetup_fps-competitif");
        fs::write(prof.join("service.json"), r#"{"type":"rtmp_common","settings":{"key":"test"}}"#).unwrap();
        fs::write(prof.join("streamEncoder.json"), r#"{"bitrate":6000}"#).unwrap();
        fs::create_dir_all(obs.profiles_dir.join(".ls-staging-LiveSetup_x-1")).unwrap(); // reste d'un arrêt brutal
        apply(&build_plan(&inp).unwrap(), &obs, &app, None, &opts()).unwrap();
        assert!(fs::read_to_string(prof.join("service.json")).unwrap().contains(r#""key":"test""#));
        assert!(prof.join("streamEncoder.json").exists());
        assert_eq!(obs.list_profiles().len(), 2, "aucun profil fantôme");
        assert!(!obs.profiles_dir.join(".ls-staging-LiveSetup_x-1").exists());

        let vcfg = UserConfig { format: "vertical".into(), ..UserConfig::default() };
        let vplan = build_plan(&PlanInput { cfg: &vcfg, ..inp }).unwrap();
        let companion = ApplyOptions { companion: true, guard: ObsGuard::AssumeRunning, ..opts() };
        apply(&vplan, &obs, &app, None, &companion).unwrap();
        let vfile = obs.scenes_dir.join("LiveSetup_fps-competitif-vertical.json");
        let (vbefore, main) = (fs::read(&vfile).unwrap(), obs.scenes_dir.join("Sans_nom.json"));
        // OBS ouvert garde un fichier de la collection principale ; celui du 9:16 est verrouillé.
        let _open = fs::OpenOptions::new().read(true).share_mode(1).open(&main).unwrap();
        let lock = fs::OpenOptions::new().read(true).share_mode(1).open(&vfile).unwrap();
        let err = apply(&vplan, &obs, &app, None, &companion).unwrap_err().to_string();
        assert!(err.contains("injection annulée"), "{err}");
        drop(lock);
        assert_eq!(fs::read(&vfile).unwrap(), vbefore);
        assert!(prof.join("service.json").exists());
        assert!(!SnapshotStore::new(&app).pending());
        apply(&vplan, &obs, &app, None, &companion).unwrap();
        drop(_open);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn foreign_profile_with_same_dir_is_never_overwritten() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        fs::create_dir_all(obs.profiles_dir.join("LiveSetup_fps-competitif")).unwrap();
        fs::write(obs.profiles_dir.join("LiveSetup_fps-competitif/basic.ini"), "[General]\nName=À moi\n").unwrap();
        let p = preset::find("fps-competitif", None).unwrap();
        let (cfg, det) = (UserConfig::default(), fake_detection());
        let plan = build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
        assert!(!plan.preflight.passed());
        assert!(matches!(apply(&plan, &obs, &app, None, &opts()), Err(Error::Preflight(_))));
        assert_eq!(fs::read_to_string(obs.profiles_dir.join("LiveSetup_fps-competitif/basic.ini")).unwrap(), "[General]\nName=À moi\n");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn all_builtin_presets_plan_cleanly() {
        let root = std::env::temp_dir().join(format!("ls-inj-{}", util::short_id()));
        let obs = fake_obs(&root);
        let app = AppPaths::at(&root.join("ls"));
        let (cfg, det) = (UserConfig::default(), fake_detection());
        for p in preset::load_all(None).0 {
            let plan = build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: None }).unwrap();
            assert!(plan.preflight.passed(), "{} : {:#?}", p.meta.id, plan.preflight.failures());
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
