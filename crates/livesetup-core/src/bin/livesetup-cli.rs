//! livesetup-cli — interface ligne de commande du cœur (tests réels, scripts, support).
//!
//! Exemples :
//!   livesetup-cli detect
//!   livesetup-cli plan fps-competitif            # dry-run + rapport de pré-vol, n'écrit rien
//!   livesetup-cli inject fps-competitif --close-obs
//!   livesetup-cli snapshots
//!   livesetup-cli rollback <id> --close-obs
//!   livesetup-cli overlays fps-competitif --out C:\temp\apercu
//!   livesetup-cli inject fps-competitif --format horizontal   # format imposé (sinon : config)
//!   livesetup-cli obs GetStreamStatus                          # diagnostic obs-websocket (lecture seule)
//!   livesetup-cli obs-shot "Chat" --out chat.png               # image d'une source telle qu'OBS la rend
//!   livesetup-cli obs-overlay triggerAlert @alerte.json        # contrat des overlays dans OBS
//!   livesetup-cli obs-scene "Starting Soon"                    # scène du programme
//!   livesetup-cli report                                       # rapport de support, sans secret
//!
//! Variables utiles : LIVESETUP_OBS_CONFIG (dossier obs-studio factice), LIVESETUP_HOME.

use livesetup_core::backup::{self, SnapshotStore};
use livesetup_core::config::UserConfig;
use livesetup_core::inject::{self, ApplyOptions, ObsGuard, PlanInput};
use livesetup_core::paths::{self, AppPaths, ObsPaths};
use livesetup_core::preflight::Level;
use livesetup_core::obsws::ObsClient;
use livesetup_core::{detect, overlay, preset, process, report, Error, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

struct Args {
    cmd: String,
    pos: Vec<String>,
    flags: Vec<String>,
    out: Option<PathBuf>,
    format: Option<String>,
    theme: Option<String>,
}

/// Requêtes obs-websocket de diagnostic autorisées : lecture seule.
const OBS_READ: &[&str] = &[
    "GetVersion", "GetStats", "GetStreamStatus", "GetRecordStatus", "GetSceneList", "GetCurrentProgramScene",
    "GetSceneCollectionList", "GetProfileList", "GetInputList", "GetInputSettings", "GetInputDefaultSettings",
    "GetSceneItemList", "GetOutputList",
];

/// Masque les valeurs sensibles (URL de widget avec jeton, clés…) avant affichage.
fn redact(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                let k = k.to_ascii_lowercase();
                if ["url", "key", "password", "token", "secret", "server", "auth"].iter().any(|s| k == *s || k.contains("password") || k.contains("token")) && x.is_string() {
                    *x = json!("•••");
                } else {
                    redact(x);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(redact),
        _ => {}
    }
}

/// JSON en argument : littéral ou `@fichier` (pratique sous PowerShell).
fn json_arg(s: Option<&String>) -> Result<Value> {
    let Some(s) = s else { return Ok(json!({})) };
    let raw = match s.strip_prefix('@') {
        Some(p) => std::fs::read_to_string(p).map_err(|e| Error::Other(format!("{p} : {e}")))?,
        None => s.clone(),
    };
    Ok(serde_json::from_str(raw.trim_start_matches('\u{feff}'))?)
}

fn obs_paths() -> Result<ObsPaths> {
    ObsPaths::detect(detect::obs_install::detect().as_ref().map(|o| o.install_dir.as_path()))
}

/// Connexion obs-websocket avec la configuration d'OBS (le mot de passe n'est jamais affiché).
fn obs_client() -> Result<ObsClient> {
    let obs = obs_paths()?;
    let ws = obs.websocket_config().filter(|w| w.enabled).ok_or_else(|| Error::Other("serveur WebSocket d'OBS désactivé".into()))?;
    let pw = if ws.auth_required { ws.password.as_deref() } else { None };
    ObsClient::connect(ws.port, pw, Duration::from_secs(3)).map_err(|e| Error::Other(e.to_string()))
}

/// Presse-papiers, par `clip.exe` de Windows. UTF-16 : le tube de PowerShell abîmerait les accents.
fn copy(text: &str) -> Result<()> {
    use std::io::Write;
    let err = |e: std::io::Error| Error::Other(format!("presse-papiers : {e}"));
    let clip = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\clip.exe");
    let mut p = std::process::Command::new(clip).stdin(std::process::Stdio::piped()).spawn().map_err(err)?;
    let bytes: Vec<u8> = "\u{feff}".encode_utf16().chain(text.replace('\n', "\r\n").encode_utf16()).flat_map(u16::to_le_bytes).collect();
    p.stdin.take().map(|mut i| i.write_all(&bytes)).transpose().map_err(err)?;
    p.wait().map_err(err)?;
    Ok(())
}

fn parse() -> Args {
    let mut it = std::env::args().skip(1);
    let cmd = it.next().unwrap_or_else(|| "help".into());
    let (mut pos, mut flags, mut out, mut format, mut theme) = (vec![], vec![], None, None, None);
    while let Some(a) = it.next() {
        if a == "--out" {
            out = it.next().map(PathBuf::from);
        } else if a == "--format" {
            format = it.next();
        } else if a == "--theme" {
            theme = it.next();
        } else if a.starts_with("--") {
            flags.push(a);
        } else {
            pos.push(a);
        }
    }
    Args { cmd, pos, flags, out, format, theme }
}

fn has(a: &Args, f: &str) -> bool {
    a.flags.iter().any(|x| x == f)
}

fn icon(l: Level) -> &'static str {
    match l {
        Level::Ok => "  OK ",
        Level::Info => " INFO",
        Level::Warn => " WARN",
        Level::Fail => " FAIL",
    }
}

fn context() -> Result<(detect::Detection, ObsPaths, AppPaths)> {
    let det = detect::run();
    let obs = match &det.obs_paths {
        Some(p) => p.clone(),
        None => ObsPaths::detect(det.obs.as_ref().map(|o| o.install_dir.as_path()))?,
    };
    Ok((det, obs, AppPaths::detect()?))
}

fn run(a: &Args) -> Result<()> {
    match a.cmd.as_str() {
        "detect" => {
            let det = detect::run();
            if has(a, "--json") {
                println!("{}", serde_json::to_string_pretty(&det)?);
                return Ok(());
            }
            match &det.obs {
                Some(o) => println!("OBS {} — {}\n  modules : {}", o.version.as_deref().unwrap_or("?"), o.install_dir.display(), o.plugins.join(", ")),
                None => println!("OBS : introuvable"),
            }
            if let Some(p) = &det.obs_paths {
                println!("Config : {}\n  profils : {}\n  scènes  : {}", p.config_dir.display(), p.profiles_dir.display(), p.scenes_dir.display());
                let s = &det.obs_selection;
                println!("  actif : profil « {} » / collection « {} » (lu dans {})", s.profile.as_deref().unwrap_or("?"), s.scene_collection.as_deref().unwrap_or("?"), s.source_file.as_ref().map(|f| f.display().to_string()).unwrap_or_default());
            }
            println!("OBS en cours d'exécution : {}", if det.obs_running.is_empty() { "non".to_string() } else { format!("oui {:?}", det.obs_running) });
            for g in &det.gpus {
                println!("GPU : {} ({:?}, {} Mo)", g.name, g.vendor, g.dedicated_vram_mb);
            }
            println!("Encodeurs utilisables : {}", det.encoders.join(", "));
            for d in &det.displays {
                println!("Écran : {}×{} @{} Hz, {} % {}{} — {}", d.width, d.height, d.refresh_hz, d.scale_percent, if d.primary { "[principal] " } else { "" }, d.device_name, d.friendly_name);
            }
            for d in &det.audio.inputs {
                println!("Entrée audio : {}{}", d.name, if d.is_default { " [défaut]" } else { "" });
            }
            for d in &det.audio.outputs {
                println!("Sortie audio : {}{}", d.name, if d.is_default { " [défaut]" } else { "" });
            }
            println!("Webcams connues d'OBS : {}", det.harvested.webcams.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", "));
            for w in &det.warnings {
                println!("⚠ {w}");
            }
        }
        "presets" => {
            let (all, errors) = preset::load_all(paths::assets_dir().map(|d| d.join("presets")).as_deref());
            for p in all {
                let s = p.summary();
                println!("{:<16} {} v{} — {} ({} i/s, {} kb/s) scènes : {}", s.id, s.name, s.version, s.description, s.fps, s.bitrate_kbps, s.scenes.join(" | "));
            }
            for e in errors {
                println!("⚠ {e}");
            }
        }
        "plan" | "inject" => {
            let id = a.pos.first().ok_or_else(|| Error::Other("usage : plan|inject <preset-id>".into()))?;
            let (det, obs, app) = context()?;
            let assets = paths::assets_dir();
            let p = preset::find(id, assets.as_ref().map(|d| d.join("presets")).as_deref())?;
            let mut cfg = UserConfig::load(&app.config_file())?;
            if let Some(f) = &a.format {
                cfg.format = f.clone();
            }
            if let Some(th) = &a.theme {
                cfg.branding.theme = th.clone();
            }
            let plan = inject::build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: assets.as_deref() })?;
            if has(a, "--json") {
                println!("{}", serde_json::to_string_pretty(&plan)?);
            } else {
                println!("Preset « {} » → profil/collection « {} » (encodeur {}, canvas {}×{})", p.meta.name, plan.profile_name, plan.encoder, plan.canvas.0, plan.canvas.1);
                println!("\nPré-vol :");
                for c in &plan.preflight.checks {
                    println!("[{}] {:<18} {}{}", icon(c.level), c.id, c.message, c.hint.as_ref().map(|h| format!("\n                          → {h}")).unwrap_or_default());
                }
                println!("\nFichiers :");
                for f in &plan.files {
                    println!("  {:<7} {:>7} o  {}", f.action, f.bytes, f.path.display());
                }
                println!("  overlays → {} ({})", plan.overlay_dir.display(), plan.overlay_names.join(", "));
                println!("\nÉtapes manuelles :");
                for m in &plan.manual_steps {
                    println!("  • {m}");
                }
            }
            if a.cmd == "plan" {
                println!("\n(dry-run : rien n'a été écrit)");
                return Ok(());
            }
            let opts = ApplyOptions { close_obs: has(a, "--close-obs"), relaunch: !has(a, "--no-launch"), close_timeout: Duration::from_secs(20), guard: ObsGuard::System, ..Default::default() };
            let rep = inject::apply(&plan, &obs, &app, det.obs.as_ref().map(|o| o.install_dir.as_path()), &opts)?;
            println!("\n✔ Injection terminée. Snapshot de retour : {}", rep.snapshot_id);
            for n in rep.notes {
                println!("  {n}");
            }
            if let Some(pid) = rep.launched_pid {
                println!("  OBS relancé (PID {pid})");
            }
        }
        "dual-status" => {
            let id = a.pos.first().map(String::as_str).unwrap_or("fps-competitif");
            let (det, obs, app) = context()?;
            let vram = livesetup_core::detect::gpu::vram_usage();
            let st = livesetup_core::dual::status(&app, &obs, det.obs.as_ref().map(|o| o.install_dir.as_path()), id, &det.gpus, vram.as_ref(), false);
            println!("{}", serde_json::to_string_pretty(&st)?);
        }
        "dual-prepare" => {
            // Profil + collection + overlays 9:16 « compagnon » : OBS peut rester ouvert.
            let id = a.pos.first().ok_or_else(|| Error::Other("usage : dual-prepare <preset-id>".into()))?;
            let (det, obs, app) = context()?;
            let assets = paths::assets_dir();
            let p = preset::find(id, assets.as_ref().map(|d| d.join("presets")).as_deref())?;
            let mut cfg = UserConfig::load(&app.config_file())?;
            cfg.format = "vertical".into();
            let plan = inject::build_plan(&PlanInput { preset: &p, cfg: &cfg, det: &det, obs: &obs, app: &app, assets: assets.as_deref() })?;
            let opts = ApplyOptions { companion: true, relaunch: false, guard: ObsGuard::System, ..Default::default() };
            let rep = inject::apply(&plan, &obs, &app, None, &opts)?;
            println!("✔ 9:16 prêt : « {} » (thème {}). Snapshot de retour : {}", rep.profile_name, plan.theme, rep.snapshot_id);
            let found = livesetup_core::obs::plugins::detect(det.obs.as_ref().map(|o| o.install_dir.as_path()), Some(&obs));
            if livesetup_core::obs::plugins::find(&found, livesetup_core::obs::plugins::PluginKind::VerticalDock).is_some() {
                let items = livesetup_core::dual::dock_sources(&obs, id)?;
                let (n, m) = livesetup_core::dual::publish_dock_sources(&mut obs_client()?, &items)?;
                println!("  dock Vertical : {n} source(s) créée(s), {m} mise(s) à jour dans « {} »", livesetup_core::dual::DOCK_SCENE);
                return Ok(());
            }
            let exe = std::env::current_exe().map_err(|e| Error::Other(e.to_string()))?.with_file_name("LiveSetup.exe");
            if exe.exists() {
                println!("  lanceur : {}", livesetup_core::dual::write_launcher(&app, &exe, id)?.display());
            }
        }
        "overlays" => {
            let id = a.pos.first().ok_or_else(|| Error::Other("usage : overlays <preset-id> [--out DIR]".into()))?;
            let app = AppPaths::detect()?;
            let assets = paths::assets_dir();
            let mut cfg = UserConfig::load(&app.config_file())?;
            if let Some(f) = &a.format {
                cfg.format = f.clone();
            }
            if let Some(th) = &a.theme {
                cfg.branding.theme = th.clone();
            }
            let base = preset::find(id, assets.as_ref().map(|d| d.join("presets")).as_deref())?;
            // Même adaptation que l'injection : chat + alertes, et fond vertical en 9:16.
            let theme = base.overlay.as_ref().map(|o| overlay::pick_theme(&cfg.branding.theme, &o.theme)).unwrap_or("");
            let format = livesetup_core::layout::Format::parse(&cfg.format);
            let mut p = livesetup_core::layout::adapt(&base, format, theme);
            if cfg.branding.goal.enabled {
                livesetup_core::layout::add_goal(&mut p, format, theme);
            }
            let o = p.overlay.as_ref().ok_or_else(|| Error::Other("ce preset n'a pas d'overlays".into()))?;
            let theme = overlay::pick_theme(&cfg.branding.theme, &o.theme);
            let files = overlay::render_set(theme, &o.elements, &cfg.branding.for_format(format), assets.as_deref())?;
            let out = a.out.clone().unwrap_or_else(|| app.overlays_dir().join(format!("{id}-apercu")));
            let map = overlay::write_set(&out, &files)?;
            for (el, f) in map {
                println!("{el:<14} {}", f.display());
            }
        }
        "snapshot" => {
            let (det, obs, app) = context()?;
            let label = a.pos.first().cloned().unwrap_or_else(|| "manuel".into());
            let m = SnapshotStore::new(&app).create(&backup::obs_targets(&obs, &app), &label, det.obs.and_then(|o| o.version))?;
            println!("Snapshot {} ({} octets)", m.id, m.total_bytes);
        }
        "snapshots" => {
            let app = AppPaths::detect()?;
            for m in SnapshotStore::new(&app).list() {
                println!("{}  {}  {:>9} o  {}", m.id, m.created_utc, m.total_bytes, m.label);
            }
        }
        "rollback" => {
            let id = a.pos.first().ok_or_else(|| Error::Other("usage : rollback <snapshot-id> [--close-obs]".into()))?;
            let app = AppPaths::detect()?;
            if has(a, "--close-obs") && !process::close_obs(&obs_paths()?, Duration::from_secs(20))? {
                return Err(Error::Other("OBS ne s'est pas fermé : rollback annulé".into()));
            }
            let known = backup::obs_targets(&obs_paths()?, &app);
            let pre = SnapshotStore::new(&app).with_targets(known).restore(id, &|| ObsGuard::System.check())?;
            println!("✔ Restauré depuis {id}. (État précédent conservé dans {pre})");
        }
        "obs" => {
            let req = a.pos.first().ok_or_else(|| Error::Other("usage : obs <Requête> [json|@fichier]".into()))?;
            if !OBS_READ.contains(&req.as_str()) {
                return Err(Error::Other(format!("requête non autorisée (lecture seule) : {}", OBS_READ.join(", "))));
            }
            let mut v = obs_client()?.request(req, json_arg(a.pos.get(1))?).map_err(|e| Error::Other(e.to_string()))?;
            redact(&mut v);
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        "obs-shot" => {
            use base64::Engine;
            let src = a.pos.first().ok_or_else(|| Error::Other("usage : obs-shot <source> --out fichier.png [largeur]".into()))?;
            let out = a.out.clone().ok_or_else(|| Error::Other("--out requis".into()))?;
            let mut q = json!({ "sourceName": src, "imageFormat": "png" });
            if let Some(w) = a.pos.get(1).and_then(|w| w.parse::<u32>().ok()) {
                q["imageWidth"] = json!(w);
            }
            let v = obs_client()?.request("GetSourceScreenshot", q).map_err(|e| Error::Other(e.to_string()))?;
            let data = v["imageData"].as_str().unwrap_or_default();
            let b64 = data.split_once("base64,").map(|(_, b)| b).unwrap_or(data);
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| Error::Other(e.to_string()))?;
            std::fs::write(&out, &bytes).map_err(|e| Error::Other(e.to_string()))?;
            println!("{} ({} octets)", out.display(), bytes.len());
        }
        "obs-overlay" => {
            let m = a.pos.first().ok_or_else(|| Error::Other("usage : obs-overlay <méthode> [args json|@fichier]".into()))?;
            let mut args = json_arg(a.pos.get(1))?;
            if !args.is_array() {
                args = json!([args]);
            }
            // Bus du daemon (toutes les instances) + obs-websocket (instance principale), même id.
            let app = AppPaths::detect()?;
            let mut c = obs_client().ok();
            let via = livesetup_core::bus::dispatch(&app, c.as_mut(), m, args).map_err(Error::Other)?;
            println!("✔ {m} envoyé ({})", via.join(" + "));
        }
        "obs-scene" => {
            let s = a.pos.first().ok_or_else(|| Error::Other("usage : obs-scene <nom>".into()))?;
            obs_client()?.set_program_scene(s).map_err(|e| Error::Other(e.to_string()))?;
            println!("✔ scène « {s} »");
        }
        "report" => {
            // Sans `context` : le rapport doit sortir même si OBS est absent ou introuvable.
            let (det, app) = (detect::run(), AppPaths::detect()?);
            let ctx = inject::load_auto_context(&app).ok().flatten();
            let text = report::build(&det, &app, ctx.as_ref().map(|c| c.preset_id.as_str()));
            print!("{text}");
            if has(a, "--copier") {
                copy(&text)?;
                eprintln!("\n✔ Copié : colle-le avec Ctrl+V. Relis-le avant de l'envoyer.");
            }
        }
        "recover" => {
            let app = AppPaths::detect()?;
            println!("{}", SnapshotStore::new(&app).recover_at_startup(&|| ObsGuard::System.check())?.unwrap_or_else(|| "rien à récupérer".into()));
        }
        _ => {
            println!(
                "livesetup-cli <commande>\n\n  detect [--json]                  détection matérielle / OBS (lecture seule)\n  presets                          liste des presets\n  plan <preset> [--json]           dry-run + pré-vol (n'écrit rien)\n  inject <preset> [--close-obs] [--no-launch]\n  report [--copier]                rapport de support à coller dans une issue (sans secret)\n  overlays <preset> [--out DIR]    génère les overlays (aperçu)\n  snapshot [libellé]               snapshot manuel\n  snapshots                        historique\n  rollback <id> [--close-obs]      restauration atomique\n  recover                          reprise après interruption\n\n  --format horizontal|vertical     (plan, inject, overlays) format imposé\n  --theme relax-deluxe|holo-topo|black-white   (plan, inject, overlays) thème imposé\n  obs <Requête> [json|@f]          diagnostic obs-websocket, lecture seule\n  obs-shot <source> --out f.png    image d'une source rendue par OBS\n  obs-overlay <méthode> [args]     contrat des overlays (setState, setTheme, setCountdown, triggerAlert, setGoal)\n  obs-scene <nom>                  change la scène du programme\n  dual-status [preset]             état du Dual-Preview 16:9 + 9:16\n  dual-prepare <preset>            prépare le 9:16 sans fermer OBS (snapshot avant)"
            );
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args = parse();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("✖ {e}");
            ExitCode::FAILURE
        }
    }
}
