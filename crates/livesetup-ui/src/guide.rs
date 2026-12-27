//! « Guide de lancement » : progression enregistrée et bouton « Tester ma config ».
//!
//! - Progression (`state\guide.json`) : étape ouverte et points cochés par l'utilisateur ou par un test
//!   réussi. Les points déduits des faits (clé enregistrée, OBS préparé…) ne sont **pas** enregistrés :
//!   l'interface les recalcule, une coche ne peut donc pas survivre à ce qu'elle décrit.
//! - Test : lecture seule. Rien n'est écrit dans OBS, rien n'est diffusé, aucune clé n'est renvoyée
//!   (elles sont comparées ici, la page ne reçoit que des phrases).

use crate::{blocking, e, easy, R};
use livesetup_core::config::UserConfig;
use livesetup_core::destination::{mbps as mb, Destination};
use livesetup_core::inject::{load_auto_context, AutoContextFile};
use livesetup_core::obs::plugins::{self, PluginKind};
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::{detect, process, secrets, tiktok_studio, util};
use livesetup_multistream::target::{Config as MsConfig, Mode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Duration;

// ── Progression ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// Étape ouverte (`a` à `e`).
    step: String,
    done: BTreeSet<String>,
}

impl Progress {
    /// Ne garde que ce que l'interface peut écrire (petits identifiants, nombre borné).
    fn clean(mut self) -> Self {
        let id = |s: &str| !s.is_empty() && s.len() <= 32 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !matches!(self.step.as_str(), "a" | "b" | "c" | "d" | "e") {
            self.step = "a".into();
        }
        self.done = self.done.into_iter().filter(|s| id(s)).take(64).collect();
        self
    }

    fn file(app: &AppPaths) -> PathBuf {
        app.state_dir.join("guide.json")
    }

    /// Absent ou illisible : guide neuf (rien d'important ne s'y trouve).
    fn load(app: &AppPaths) -> Self {
        std::fs::read(Self::file(app)).ok().and_then(|b| serde_json::from_slice::<Self>(&b).ok()).unwrap_or_default().clean()
    }

    fn save(&self, app: &AppPaths) -> R<()> {
        util::write_atomic(&Self::file(app), &serde_json::to_vec(self).map_err(e)?).map_err(e)
    }
}

fn app() -> R<AppPaths> {
    let a = AppPaths::detect().map_err(e)?;
    a.ensure().map_err(e)?;
    Ok(a)
}

#[tauri::command]
pub async fn guide_load() -> R<Progress> {
    blocking(|| Ok(Progress::load(&app()?))).await
}

#[tauri::command]
pub async fn guide_save(progress: Progress) -> R<()> {
    blocking(move || progress.clean().save(&app()?)).await
}

/// « Réinitialiser le guide » : oublie la progression, ne touche à aucun autre réglage.
#[tauri::command]
pub async fn guide_reset() -> R<Progress> {
    blocking(|| {
        let p = Progress::default().clean();
        p.save(&app()?)?;
        Ok(p)
    })
    .await
}

// ── « Tester ma config » ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Info,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    id: &'static str,
    level: Level,
    title: String,
    /// Quoi faire, en une phrase (vide si tout va bien).
    detail: String,
    /// Bouton de réparation (identifiant connu de l'interface).
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'static str>,
}

#[derive(Serialize)]
pub struct GuideReport {
    checks: Vec<Check>,
    /// Aucun point bloquant et OBS a pu être vérifié : prêt à lancer.
    ready: bool,
}

fn check(id: &'static str, level: Level, title: impl Into<String>, detail: impl Into<String>, action: Option<&'static str>) -> Check {
    Check { id, level, title: title.into(), detail: detail.into(), action }
}

/// Le service de diffusion réglé dans OBS correspond-il à la destination et à la clé enregistrée ?
/// `v` : réponse de `GetStreamServiceSettings`. La clé n'entre dans aucune phrase.
fn service_check(dest: Destination, v: &Value, twitch: Option<&str>, tiktok: Option<(&str, &str)>) -> Check {
    let s = &v["streamServiceSettings"];
    let kind = v["streamServiceType"].as_str().unwrap_or_default();
    let key = s["key"].as_str().unwrap_or_default().trim();
    let name = if dest == Destination::Tiktok { "TikTok" } else { "Twitch" };
    let connect = if dest == Destination::Tiktok { "connect_tiktok" } else { "connect_twitch" };
    if key.is_empty() {
        return check("service", Level::Fail, format!("OBS n'a pas encore de clé {name}"), "Enregistre ta clé à l'étape 4 : LiveSetup l'envoie à OBS.", Some(connect));
    }
    let right_service = match dest {
        Destination::Tiktok => kind == "rtmp_custom",
        _ => kind == "rtmp_common" && s["service"].as_str().is_some_and(|x| x.starts_with("Twitch")),
    };
    if !right_service {
        return check("service", Level::Warn, format!("OBS n'est pas réglé sur {name}"), "Une autre plateforme est choisie dans OBS → Paramètres → Stream.", Some("send_keys"));
    }
    let same = match (dest, twitch, tiktok) {
        (Destination::Tiktok, _, Some((server, k))) => k == key && s["server"].as_str().unwrap_or_default().trim() == server,
        (Destination::Tiktok, _, None) => true,
        (_, Some(k), _) => k == key,
        _ => true, // clé collée directement dans OBS
    };
    if !same {
        return check("service", Level::Warn, format!("OBS utilise une autre clé {name} que celle enregistrée ici"), "Si tu viens de la changer, envoie la nouvelle à OBS.", Some("send_keys"));
    }
    check("service", Level::Ok, format!("OBS est branché sur {name}"), "", None)
}

/// Le profil préparé par LiveSetup convient-il à la destination choisie ?
fn prepared_check(dest: Destination, ac: Option<&AutoContextFile>) -> Check {
    match ac {
        None => check("prepared", Level::Fail, "OBS n'est pas encore préparé", "Clique sur « Préparer et lancer mon OBS » (étape 4).", Some("goto_launch")),
        Some(a) if a.preset_id.ends_with("-vertical") != (dest == Destination::Tiktok) => {
            check("prepared", Level::Fail, "OBS est préparé pour une autre plateforme", "Tu as changé de cible depuis : relance « Préparer et lancer mon OBS » (étape 4).", Some("goto_launch"))
        }
        Some(_) => check("prepared", Level::Ok, "Scènes, qualité et overlays préparés", "", None),
    }
}

fn upload_check(up: Option<u32>, need: u32) -> Check {
    match up {
        None => check("upload", Level::Warn, "Débit d'envoi jamais testé", "Le test dure 5 secondes et ne diffuse rien.", Some("test_upload")),
        Some(u) if need as f64 > u as f64 * livesetup_core::destination::UPLOAD_FAIL => {
            check("upload", Level::Fail, format!("Connexion trop juste : {} Mb/s pour {} nécessaires", mb(u), mb(need)), "Refais le test pour adapter la qualité, ou choisis une seule plateforme.", Some("test_upload"))
        }
        Some(u) => check("upload", Level::Ok, format!("Connexion suffisante ({} Mb/s)", mb(u)), "", None),
    }
}

/// Contrôles qui demandent OBS ouvert.
fn obs_checks(app: &AppPaths, c: &mut ObsClient, ac: &AutoContextFile, dest: Destination, ms_mode: Mode, studio: bool, out: &mut Vec<Check>) -> Result<(), WsError> {
    let deadline = std::time::Instant::now() + Duration::from_secs(8);
    let (profile, collection) = (c.current_profile(deadline)?, c.current_collection()?);
    if profile != ac.profile || collection != ac.collection {
        out.push(check("selection", Level::Fail, "OBS n'est pas ouvert sur la configuration LiveSetup", format!("Dans OBS : menus « Profil » et « Collection de scènes » → « {} ».", ac.profile), None));
        return Ok(()); // la suite décrirait tes réglages personnels
    }
    let scenes = c.scene_names()?;
    out.push(if scenes.is_empty() {
        check("selection", Level::Fail, "Aucune scène dans OBS", "Relance « Préparer et lancer mon OBS ».", Some("goto_launch"))
    } else {
        check("selection", Level::Ok, format!("OBS est sur ta configuration ({} scènes)", scenes.len()), "", None)
    });

    if ms_mode == Mode::Off {
        let dir = secrets::dir(app);
        let load = |n: &str| secrets::load(&dir, n).ok().flatten();
        let (tw, srv, tk) = (load(easy::TWITCH_KEY), load(easy::TIKTOK_SERVER), load(easy::TIKTOK_KEY));
        // TikTok LIVE Studio seul : OBS ne diffuse rien lui-même, il n'a pas de clé à recevoir.
        if dest != Destination::Tiktok || !studio {
            let service = c.stream_service()?;
            out.push(service_check(dest, &service, tw.as_deref(), srv.as_deref().zip(tk.as_deref())));
        }
        // Le module vertical ne dit pas quelle clé il utilise : on signale au moins son absence ici.
        if dest == Destination::Both && !studio && (srv.is_none() || tk.is_none()) {
            out.push(check("tiktok", Level::Warn, "Pas de clé TikTok enregistrée", "TikTok ne diffusera pas, sauf si tu l'as déjà collée dans le panneau « Vertical » d'OBS.", Some("connect_tiktok")));
        }
    } else {
        out.push(check("service", Level::Info, "Diffusion gérée par le Mode Avancé (multistream)", "Ses contrôles sont dans « Multistream & Dual-Preview ».", None));
    }

    match c.mic_input()? {
        None => out.push(check("mic", Level::Warn, "OBS n'a pas de micro", "Choisis ton micro à l'étape 3, puis relance « Préparer et lancer ».", Some("pick_devices"))),
        Some(m) if c.input_muted(&m)? => out.push(check("mic", Level::Warn, "Ton micro est coupé dans OBS", "Tes viewers ne t'entendront pas.", Some("unmute"))),
        Some(_) => out.push(check("mic", Level::Ok, "Micro branché et ouvert", "", None)),
    }

    if dest == Destination::Both {
        out.push(match crate::tiktok::scenes(c)? {
            Some(l) if crate::tiktok::missing(&ac.scenes, &l) == 0 => check("vertical", Level::Ok, "Scènes verticales chargées et reliées", "", None),
            Some(_) => check("vertical", Level::Fail, "Il manque des scènes verticales dans OBS", "Relance « Préparer et lancer mon OBS » : LiveSetup les recrée.", Some("goto_launch")),
            None => check("vertical", Level::Fail, "OBS n'a pas chargé le module vertical", "Ferme puis rouvre OBS. Si ça continue, réinstalle le module, ou passe en Twitch seul.", Some("install_vertical")),
        });
    }
    if c.is_streaming()? {
        out.push(check("live", Level::Info, "Tu es déjà en direct", "Ouvre le Streamdeck pour suivre la santé du stream.", Some("open_live")));
    }
    Ok(())
}

fn run_checks(app: &AppPaths, dest: Destination, need_kbps: u32) -> R<GuideReport> {
    let mut out = Vec::new();
    let install = detect::obs_install::detect();
    let Some(inst) = install.as_ref() else {
        out.push(check("install", Level::Fail, "OBS Studio n'est pas installé", "Installe-le (gratuit), ouvre-le une fois, puis reviens.", Some("install_obs")));
        return Ok(GuideReport { checks: out, ready: false });
    };
    out.push(check("install", Level::Ok, format!("OBS Studio {} installé", inst.version.as_deref().unwrap_or("?")), "", None));
    let obs = ObsPaths::detect(Some(&inst.install_dir)).map_err(e)?;
    let ac = load_auto_context(app).ok().flatten();
    let ms = MsConfig::load(app).unwrap_or_default();
    out.push(prepared_check(dest, ac.as_ref()));

    if dest == Destination::Both {
        let found = plugins::detect(Some(&inst.install_dir), Some(&obs));
        if plugins::find(&found, PluginKind::VerticalDock).is_none() {
            out.push(check("vertical", Level::Fail, "Module vertical absent", "Il faut l'installer (1 clic guidé) pour diffuser aussi sur TikTok.", Some("install_vertical")));
        }
    }
    let studio = dest != Destination::Twitch && UserConfig::load(&app.config_file()).unwrap_or_default().tiktok_studio;
    if studio {
        out.push(match (tiktok_studio::detect(), tiktok_studio::virtual_camera_installed()) {
            (None, _) => check("studio", Level::Fail, "TikTok LIVE Studio n'est pas installé", "Télécharge-le sur le site officiel de TikTok, puis reteste.", Some("install_studio")),
            (_, false) => check("studio", Level::Fail, "La caméra virtuelle d'OBS n'est pas installée", "Réinstalle OBS en laissant toutes les cases cochées.", Some("install_obs")),
            _ => check("studio", Level::Ok, "TikTok LIVE Studio et caméra virtuelle prêts", "", None),
        });
    }
    out.push(upload_check(ms.upload_kbps, need_kbps));

    let ws = obs.websocket_config().filter(|w| w.enabled);
    let mut verified = false;
    match (&ac, &ws) {
        _ if process::obs_pids().is_empty() => {
            let act = ac.is_some().then_some("open_obs");
            // Sans OBS, seule la présence des clés enregistrées ici peut être vérifiée.
            let dir = secrets::dir(app);
            let has = |n: &str| dir.join(format!("{n}.dpapi")).exists();
            if ms.mode == Mode::Off && dest != Destination::Tiktok && !has(easy::TWITCH_KEY) {
                out.push(check("service", Level::Warn, "Pas de clé Twitch enregistrée", "Colle-la à l'étape 4, sauf si elle est déjà dans OBS.", Some("connect_twitch")));
            }
            if ms.mode == Mode::Off && dest != Destination::Twitch && !studio && !(has(easy::TIKTOK_KEY) && has(easy::TIKTOK_SERVER)) {
                out.push(check("service", Level::Warn, "Pas de clé TikTok enregistrée", "Colle l'URL et la clé de TikTok LIVE Producer à l'étape 4.", Some("connect_tiktok")));
            }
            out.push(check("running", Level::Warn, "OBS est fermé", "Ouvre-le pour vérifier la clé, les scènes et le micro.", act));
        }
        (None, _) => {}
        (_, None) => out.push(check("running", Level::Fail, "OBS n'est pas pilotable", "Relance « Préparer et lancer mon OBS » : LiveSetup active le pilotage.", Some("goto_launch"))),
        (Some(ac), Some(w)) => {
            let pw = if w.auth_required { w.password.as_deref() } else { None };
            let res = ObsClient::connect(w.port, pw, Duration::from_secs(3)).and_then(|mut c| obs_checks(app, &mut c, ac, dest, ms.mode, studio, &mut out));
            verified = res.is_ok();
            match res {
                Ok(()) => {}
                Err(WsError::Auth) => out.push(check("running", Level::Fail, "OBS a refusé la connexion", "Ferme OBS, puis relance « Préparer et lancer mon OBS ».", Some("goto_launch"))),
                Err(_) => out.push(check("running", Level::Warn, "OBS ne répond pas encore", "Attends qu'il soit complètement ouvert (une fenêtre y attend peut-être une réponse), puis reteste.", None)),
            }
        }
    }
    if ws.is_some_and(|w| !w.auth_required) {
        out.push(check("ws_open", Level::Warn, "Le pilotage d'OBS n'a pas de mot de passe", "Un autre appareil de ton réseau pourrait commander OBS. Dans OBS : Outils → Paramètres du serveur WebSocket → coche « Activer l'authentification ».", None));
    }
    let cfg = UserConfig::load(&app.config_file()).unwrap_or_default();
    if let Some(id) = &cfg.devices.webcam_device_id {
        let name = id.split(':').next().unwrap_or_default();
        let here = detect::run().webcams.iter().any(|c| c.obs_id.eq_ignore_ascii_case(id) || c.name == name.replace("#3A", ":").replace("#22", "#"));
        out.push(if here { check("webcam", Level::Ok, "Webcam branchée", "", None) } else { check("webcam", Level::Warn, "Ta webcam n'est pas branchée", "Branche-la, ou choisis-en une autre à l'étape 3.", Some("pick_devices")) });
    }
    out.push(if process::daemon_pids().is_empty() {
        check("background", Level::Warn, "Scènes automatiques et raccourcis arrêtés", "Ils marchent quand LiveSetup tourne en arrière-plan.", Some("start_background"))
    } else if livesetup_core::util::port_free(livesetup_core::bus::BUS_PORT) {
        check("background", Level::Warn, "La liaison avec les overlays n'est pas prête", "Attends quelques secondes, puis reteste.", None)
    } else {
        check("background", Level::Ok, "Scènes automatiques, raccourcis et overlays reliés", "", None)
    });
    let ready = verified && out.iter().all(|c| c.level != Level::Fail);
    Ok(GuideReport { checks: out, ready })
}

#[tauri::command]
pub async fn guide_check(destination: String, need_kbps: u32) -> R<GuideReport> {
    blocking(move || run_checks(&app()?, Destination::parse(&destination), need_kbps.min(1_000_000))).await
}

/// Ouvre OBS (s'il est fermé) sur la configuration préparée par LiveSetup.
#[tauri::command]
pub async fn guide_open_obs() -> R<()> {
    blocking(|| open_obs(&app()?)).await
}

pub(crate) fn open_obs(app: &AppPaths) -> R<()> {
    if !process::obs_pids().is_empty() {
        return Ok(());
    }
    let ac = load_auto_context(app).map_err(e)?.ok_or("Lance d'abord « Préparer et lancer mon OBS ».")?;
    let install = detect::obs_install::detect().ok_or("OBS Studio est introuvable sur ce PC.")?;
    process::launch_obs(&install.install_dir, &ac.profile, &ac.collection).map_err(e).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn progress_is_bounded_and_survives_a_damaged_file() {
        let app = AppPaths::at(&std::env::temp_dir().join(format!("ls-guide-{}", util::short_id())));
        app.ensure().unwrap();
        assert_eq!(Progress::load(&app), Progress { step: "a".into(), ..Default::default() });
        let mut p = Progress { step: "d".into(), done: ["b-alert".to_string(), "<img>".into(), "x".repeat(99)].into() }.clean();
        assert_eq!(p.done, ["b-alert".to_string()].into());
        p.save(&app).unwrap();
        assert_eq!(Progress::load(&app), p);
        std::fs::write(Progress::file(&app), "{ coupé").unwrap();
        assert_eq!(Progress::load(&app).step, "a");
        p.step = "../x".into();
        assert_eq!(p.clean().step, "a");
        std::fs::remove_dir_all(app.data_dir.parent().unwrap()).unwrap();
    }

    fn service(kind: &str, s: Value) -> Value {
        json!({ "streamServiceType": kind, "streamServiceSettings": s })
    }

    #[test]
    fn service_is_compared_without_ever_showing_the_key() {
        const K: &str = "live_factice_1234567890";
        let tw = |s: Value| service_check(Destination::Twitch, &service("rtmp_common", s), Some(K), None);
        assert_eq!(tw(json!({ "service": "Twitch", "key": K })).level, Level::Ok);
        let other = tw(json!({ "service": "Twitch", "key": "live_autre_0987654321" }));
        assert_eq!((other.level, other.action), (Level::Warn, Some("send_keys")));
        assert_eq!(tw(json!({ "service": "Twitch" })).action, Some("connect_twitch"));
        assert_eq!(tw(json!({ "service": "YouTube - RTMPS", "key": K })).level, Level::Warn);
        let tk = ("rtmp://x.example/live", "cle-factice");
        let ok = service_check(Destination::Tiktok, &service("rtmp_custom", json!({ "server": tk.0, "key": tk.1 })), None, Some(tk));
        assert_eq!(ok.level, Level::Ok);
        // Nouvelle clé TikTok enregistrée, OBS garde l'ancienne.
        let old = service_check(Destination::Tiktok, &service("rtmp_custom", json!({ "server": tk.0, "key": "ancienne-cle" })), None, Some(tk));
        assert_eq!(old.action, Some("send_keys"));
        for c in [&other, &old] {
            let text = serde_json::to_string(c).unwrap();
            assert!(![K, "live_autre_0987654321", tk.1, "ancienne-cle"].iter().any(|k| text.contains(k)));
        }
    }

    #[test]
    fn changing_target_after_setup_is_detected() {
        let ac = |id: &str| AutoContextFile { preset_id: id.into(), ..Default::default() };
        assert_eq!(prepared_check(Destination::Twitch, None).level, Level::Fail);
        assert_eq!(prepared_check(Destination::Both, Some(&ac("lets-play"))).level, Level::Ok);
        assert_eq!(prepared_check(Destination::Tiktok, Some(&ac("lets-play"))).level, Level::Fail);
        assert_eq!(prepared_check(Destination::Tiktok, Some(&ac("lets-play-vertical"))).level, Level::Ok);
        assert_eq!(prepared_check(Destination::Twitch, Some(&ac("lets-play-vertical"))).level, Level::Fail);
        assert_eq!(upload_check(None, 6000).level, Level::Warn);
        assert_eq!(upload_check(Some(6000), 6000).level, Level::Fail);
        assert_eq!(upload_check(Some(20_000), 6000).level, Level::Ok);
    }
}
