//! Moteur du daemon (thread dédié) : règles Auto-Context, connexion OBS, santé.
//!
//! Budget CPU : le thread dort dans `recv_timeout`. Réveils :
//! - un événement (changement de premier plan, clic tray) ;
//! - l'échéance d'un anti-rebond en cours ;
//! - le relevé de santé : 2 s en live, 15 s connecté hors live ; micro : 3 s ;
//! - la connexion : 20 s, ou 5 s pendant qu'OBS démarre.
//!
//! La liste des processus (Toolhelp, ~1 ms) n'est prise que sur événement, ou toutes les 10 s
//! quand un contexte « process_running » est actif (pour voir le jeu se fermer).
//!
//! ## Qui décide de la scène ?
//! L'utilisateur d'abord. Lancer un jeu passe sur sa scène ; le quitter applique la règle « toujours »
//! (Pause, Discussion…) **seulement si** la scène mise par LiveSetup est encore à l'antenne. Au
//! démarrage, après un rechargement ou à la sortie du mode manuel, la règle « toujours » ne fait rien.
//! Le mode manuel est lu dans `state\scenes-manuel` à chaque réveil, avant toute action.

use livesetup_core::health::{self, Health};
use livesetup_core::hotkeys::{parse, Action};
use livesetup_core::keywatch::Watch;
use crate::rules::{self, Debouncer, Observed};
use livesetup_core::obsws::{ObsClient, WsError};
use livesetup_core::inject::{load_auto_context, AutoContextFile};
use livesetup_core::paths::{AppPaths, ObsPaths};
use livesetup_core::preset::Rule;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum Event {
    Foreground { exe: String, title: String },
    /// Le mode manuel a changé (menu de l'icône) : relire l'état tout de suite.
    Wake,
    Reload,
    /// Raccourci global pressé (thread d'écoute, voir `livesetup_core::keywatch`).
    Hotkey(Action),
    /// État de chaque raccourci, pour l'interface.
    Keys(Vec<(Action, &'static str)>),
    /// Nouveau follow Twitch (thread `follows`) : pseudo affiché.
    Follow(String),
    /// Don reçu par StreamElements ou Streamlabs (threads `tips`).
    Tip(livesetup_core::tips::Tip),
    /// Nombre total de followers Twitch (barre d'objectif des overlays).
    Followers(u64),
    /// Ligne de journal d'un autre thread.
    Note(String),
    Quit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ui {
    /// (texte d'infobulle, état)
    Status(String, State),
    /// Touches à écouter.
    Hotkeys(Watch),
    /// Renouveler les crochets clavier (Windows retire en silence celui qui a trop tardé).
    Rehook,
    /// Mode manuel : coche du menu de l'icône.
    Manual(bool),
}

/// Durée d'affichage de la confirmation d'un raccourci dans l'infobulle.
const FLASH: Duration = Duration::from_secs(4);
/// Relevé du micro (statut affiché par le cadre webcam des overlays). Les pages chargées ensuite
/// reçoivent le dernier état du bus à leur connexion.
const MIC_EVERY: Duration = Duration::from_secs(3);
/// Écoute d'une fermeture d'OBS : il attend que le daemon lâche sa connexion (`ObsClient::alive`).
const ALIVE_EVERY: Duration = Duration::from_secs(1);
const RECONNECT: Duration = Duration::from_secs(20);
/// OBS est ouvert mais ne répond pas encore : essais rapprochés, en nombre limité.
const STARTING: Duration = Duration::from_secs(5);
const STARTING_TRIES: u32 = 12;
/// Mot de passe refusé : nouvel essai lent (OBS bloque sinon), immédiat si OBS ou le réglage change.
const AUTH_RETRY: Duration = Duration::from_secs(300);
const TODO_RETRY: Duration = Duration::from_secs(5);
/// Port du bus occupé (ancienne instance en cours d'arrêt, autre programme) : nouvel essai.
const BUS_RETRY: Duration = Duration::from_secs(15);
/// Renouvellement des crochets clavier : au plus une fois par minute, sur un changement de fenêtre.
const REHOOK_EVERY: Duration = Duration::from_secs(60);
/// Délai maximum avant de voir un changement de mode fait dans l'interface.
const MODE_EVERY: Duration = Duration::from_secs(5);

/// La connexion est-elle morte ? Un refus d'OBS (`Request`) prouve au contraire qu'elle vit.
fn dead(e: &WsError) -> bool {
    !matches!(e, WsError::Request { .. })
}

/// Suite à donner à une règle.
#[derive(Debug, PartialEq)]
enum Applied {
    /// Faite, ou sans objet (autre collection ouverte dans OBS).
    Done,
    /// OBS absent ou pas encore prêt : à refaire.
    Later,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Disconnected,
    Idle,
    Live,
    Warn,
    Critical,
    Paused,
}

pub struct Engine<F: Fn(Ui)> {
    app: AppPaths,
    obs_paths: Option<ObsPaths>,
    ui: F,
    ctx: Option<AutoContextFile>,
    client: Option<ObsClient>,
    next_connect: Instant,
    connect_fails: u32,
    /// Mot de passe refusé : (empreinte OBS + réglage au moment du refus, prochain essai).
    auth_block: Option<(u64, Instant)>,
    /// Contexte détecté mais pas encore appliqué (OBS fermé ou en chargement) + prochain essai.
    todo: Option<(String, Instant)>,
    /// Dernière règle automatique appliquée (jeu…), tant que son contexte dure.
    active: Option<Rule>,
    paused: bool,
    fg: Option<(String, String)>,
    running: HashSet<String>,
    next_proc_check: Instant,
    debounce: Debouncer,
    health: Health,
    next_health: Instant,
    live: bool,
    last_health: Option<health::Report>,
    log: Box<dyn FnMut(&str)>,
    /// Bus local des overlays (toutes instances d'OBS, dont « OBS Vertical »).
    bus: Option<livesetup_core::bus::Bus>,
    next_bus: Instant,
    /// Résumé du relais multistream (infobulle), relu toutes les 5 s s'il tourne.
    ms: Option<(String, u8)>,
    next_ms: Instant,
    /// Confirmation brève d'un raccourci (« Micro coupé »), affichée 4 s dans l'infobulle.
    flash: Option<(String, Instant)>,
    /// Touches choisies, écoutées seulement quand OBS est ouvert : le reste du temps, F5 actualise
    /// toujours la page du navigateur.
    watch: Watch,
    next_rehook: Instant,
    /// Micro global (mic1) : Some(true) = ouvert. Diffusé aux overlays (setState { mic }).
    mic: Option<bool>,
    /// Dernier total de followers Twitch reçu, renvoyé à chaque connexion à OBS.
    followers: Option<u64>,
    next_mic: Instant,
}

impl<F: Fn(Ui)> Engine<F> {
    pub fn new(app: AppPaths, obs_paths: Option<ObsPaths>, ui: F, log: Box<dyn FnMut(&str)>) -> Self {
        let now = Instant::now();
        let mut e = Engine {
            ctx: None,
            app,
            obs_paths,
            ui,
            client: None,
            next_connect: now,
            connect_fails: 0,
            auth_block: None,
            todo: None,
            active: None,
            paused: false,
            fg: None,
            running: HashSet::new(),
            next_proc_check: now,
            debounce: Debouncer::default(),
            health: Health::default(),
            next_health: now,
            live: false,
            last_health: None,
            log,
            bus: None,
            next_bus: now,
            ms: None,
            next_ms: now,
            flash: None,
            watch: Watch::default(),
            next_rehook: now + REHOOK_EVERY,
            mic: None,
            followers: None,
            next_mic: now,
        };
        e.paused = livesetup_core::live::scenes_manual(&e.app);
        (e.ui)(Ui::Manual(e.paused));
        e.start_bus(now);
        e.reload();
        e
    }

    /// Relit le mode manuel ; `true` s'il vient de changer.
    fn sync_mode(&mut self) -> bool {
        let p = livesetup_core::live::scenes_manual(&self.app);
        if p == self.paused {
            return false;
        }
        self.paused = p;
        (self.log)(if p { "mode manuel activé" } else { "scènes automatiques réactivées" });
        if p {
            self.todo = None;
            self.active = None;
        } else {
            // Le contexte est réévalué de zéro : un jeu en cours reprend sa scène.
            self.debounce = Debouncer::default();
        }
        (self.ui)(Ui::Manual(p));
        true
    }

    /// Relit les raccourcis de `config.toml` et les transmet au thread d'écoute s'ils ont changé.
    fn load_hotkeys(&mut self) {
        // Fichier illisible : on garde les raccourcis en place (jamais les touches par défaut, que
        // l'utilisateur a peut-être désactivées). LiveSetup répare le fichier à son ouverture.
        let cfg = match livesetup_core::config::UserConfig::load(&self.app.config_file()) {
            Ok(c) => c,
            Err(err) => {
                (self.log)(&format!("réglages illisibles, raccourcis inchangés : {err}"));
                return;
            }
        };
        let h = &cfg.hotkeys;
        let wanted = Watch { keys: h.bindings(), consume: h.consume, armed: self.watch.armed };
        if wanted != self.watch {
            (self.log)(&if h.enabled {
                let list: Vec<String> = Action::ALL.into_iter().filter_map(|a| parse(h.get(a)).ok().map(|b| format!("{} = {}", a.label(), b.label()))).collect();
                format!("raccourcis ({}) : {}", if h.consume { "réservés à LiveSetup" } else { "aussi transmis au jeu" }, list.join(", "))
            } else {
                "raccourcis désactivés".into()
            });
            self.watch = wanted.clone();
            (self.ui)(Ui::Hotkeys(wanted));
        }
    }

    /// OBS vient de s'ouvrir ou de se fermer : l'écoute des touches suit.
    fn arm(&mut self, obs_open: bool) {
        if self.watch.armed != obs_open {
            self.watch.armed = obs_open;
            (self.ui)(Ui::Hotkeys(self.watch.clone()));
        }
    }

    /// Exécute l'action d'un raccourci. Connexion immédiate si besoin (sans attendre le cycle).
    fn hotkey(&mut self, a: Action) {
        let now = Instant::now();
        // Lecture sans effet d'abord : si la connexion est morte, on la rouvre avant d'agir. Une
        // bascule n'est donc jamais envoyée deux fois.
        let mut open = self.client.as_mut().map(|c| c.current_collection());
        if let Some(Err(e)) = open.as_ref().filter(|r| r.as_ref().is_err_and(dead)) {
            let why = e.to_string();
            self.lost(&why, now);
        }
        if self.client.is_none() {
            self.auth_block = None;
            self.next_connect = now;
            self.try_connect(now);
            open = self.client.as_mut().map(|c| c.current_collection());
        }
        let expected = self.ctx.as_ref().map(|c| c.collection.clone());
        let pause_scene = self.ctx.as_ref().and_then(|c| c.pause_scene.clone());
        let mut known = self.ctx.as_ref().map(|c| c.scenes.clone()).unwrap_or_default();
        if let Some(p) = &pause_scene {
            known.entry(Action::PauseScene.key().into()).or_insert_with(|| p.clone());
        }
        let foreign = matches!((&expected, &open), (Some(exp), Some(Ok(cur))) if exp != cur);
        let Some(c) = self.client.as_mut() else {
            (self.log)(&format!("raccourci {} : OBS non connecté", a.key()));
            self.flash = Some(("OBS n'est pas ouvert".into(), Instant::now()));
            return;
        };
        let refuse = |what: &str, why: String| WsError::Request { request_type: what.into(), code: 0, comment: why };
        let res = match a {
            Action::Camera => {
                // Même garde-fou que l'Auto-Context : scènes de la collection LiveSetup uniquement.
                match (expected, open) {
                    (Some(exp), Some(Ok(cur))) if exp != cur => Err(refuse("Caméra", format!("collection « {cur} » ≠ « {exp} » : ignorée"))),
                    (_, Some(Err(e))) => Err(e),
                    _ => livesetup_core::camera::toggle(&self.app, c).map(|on| if on { "Caméra activée" } else { "Caméra coupée" }.to_string()),
                }
            }
            Action::Starting | Action::Game | Action::JustChatting | Action::PauseScene | Action::Ending => match (expected, open) {
                (Some(exp), Some(Ok(cur))) if exp != cur => Err(refuse("Scène", format!("collection « {cur} » ≠ « {exp} » : ignorée"))),
                (_, Some(Err(e))) => Err(e),
                // SetCurrentProgramScene joue la transition active d'OBS : celle du look.
                _ => livesetup_core::live::go_to(c, a, &known).map(|s| format!("Scène « {s} »")),
            },
            Action::Mute => match c.mic_input() {
                Ok(Some(mic)) => c.toggle_mute(&mic).map(|m| {
                    self.mic = Some(!m);
                    if m { "Micro coupé".to_string() } else { "Micro activé".to_string() }
                }),
                Ok(None) => Err(refuse("Micro", "aucun micro global dans OBS".into())),
                Err(e) => Err(e),
            },
        };
        match res {
            Ok(text) => {
                (self.log)(&format!("raccourci {} : {text}", a.key()));
                self.flash = Some((text, Instant::now()));
                if a.is_scene() {
                    self.todo = None; // la scène choisie à la main passe avant un contexte en attente
                }
                if a == Action::Mute {
                    if let Some(on) = self.mic {
                        self.overlay("setState", serde_json::json!([{ "mic": on }]));
                    }
                }
            }
            Err(e) => {
                (self.log)(&format!("raccourci {} : {e}", a.key()));
                let text = match &e {
                    // Caméra encore visible quelque part, ou absente : le dire tel quel.
                    WsError::Request { comment, .. } if a == Action::Camera && !foreign && !comment.is_empty() => comment.clone(),
                    _ => "Raccourci sans effet : ouvre la collection LiveSetup dans OBS".to_string(),
                };
                self.flash = Some((text, Instant::now()));
                if dead(&e) {
                    self.lost(&e.to_string(), Instant::now());
                }
            }
        }
    }

    fn start_bus(&mut self, now: Instant) {
        if self.bus.is_some() || now < self.next_bus {
            return;
        }
        self.next_bus = now + BUS_RETRY;
        let token = match livesetup_core::bus::token(&self.app) {
            Ok(t) => t,
            Err(err) => {
                (self.log)(&format!("bus des overlays désactivé (jeton) : {err}"));
                return;
            }
        };
        match livesetup_core::bus::Bus::start(livesetup_core::bus::BUS_PORT, token) {
            Ok(b) => {
                (self.log)(&format!("bus des overlays : ws://127.0.0.1:{}/overlay", b.port));
                self.bus = Some(b);
                self.mic = None; // les pages déjà ouvertes reçoivent l'état au prochain relevé
            }
            Err(err) => (self.log)(&format!("bus des overlays indisponible (port {} occupé ?) : {err}", livesetup_core::bus::BUS_PORT)),
        }
    }

    /// Appel d'overlay vers toutes les pages : bus + obs-websocket, même id (dédoublonné).
    fn overlay(&mut self, method: &str, args: serde_json::Value) {
        let id = livesetup_core::util::short_id();
        let via_bus = self.bus.as_ref().map(|b| b.publish_id(method, args.clone(), Some(&id))).unwrap_or(false);
        let ws = self.client.as_mut().map(|c| c.overlay_call_id(method, args, Some(&id)));
        if let (false, Some(Err(e))) = (via_bus, ws) {
            (self.log)(&format!("overlays non notifiés ({method}) : {e}"));
        }
    }

    fn poll_multistream(&mut self, now: Instant) {
        if now < self.next_ms {
            return;
        }
        self.next_ms = now + Duration::from_secs(5);
        self.ms = livesetup_multistream::status::RelayStatus::load(&self.app).filter(|s| s.fresh()).map(|s| (s.summary(), s.level()));
    }

    fn reload(&mut self) {
        self.ctx = match load_auto_context(&self.app) {
            Ok(c) => c,
            Err(err) => {
                (self.log)(&format!("auto_context.json illisible : {err}"));
                None
            }
        };
        self.debounce = Debouncer::default();
        self.todo = None;
        self.active = None;
        self.load_hotkeys();
        (self.log)(&match &self.ctx {
            Some(c) => format!("contexte chargé : preset {} ({} règles)", c.preset_id, c.rules.len()),
            None => "aucun preset injecté : Auto-Context inactif".into(),
        });
    }

    fn rules(&self) -> &[Rule] {
        self.ctx.as_ref().map(|c| c.rules.as_slice()).unwrap_or(&[])
    }

    fn delay(&self) -> Duration {
        Duration::from_millis(self.ctx.as_ref().map(|c| c.debounce_ms).unwrap_or(2500))
    }

    /// Connexion perdue : plus rien de ce qu'on savait d'OBS n'est sûr.
    fn lost(&mut self, why: &str, now: Instant) {
        (self.log)(&format!("connexion OBS perdue : {why}"));
        self.client = None;
        self.live = false;
        self.last_health = None;
        self.mic = None;
        self.next_connect = now + STARTING;
        self.connect_fails = 0;
        if let Some(b) = &self.bus {
            b.forget_state();
        }
    }

    fn try_connect(&mut self, now: Instant) {
        if self.client.is_some() || now < self.next_connect {
            return;
        }
        self.next_connect = now + RECONNECT;
        // OBS fermé : pas de tentative réseau du tout.
        let pids = livesetup_core::process::obs_pids();
        self.arm(!pids.is_empty());
        if pids.is_empty() {
            self.auth_block = None;
            self.connect_fails = 0;
            return;
        }
        // OBS installé, déplacé ou lancé pour la première fois après le démarrage du daemon.
        if self.obs_paths.as_ref().and_then(|p| p.websocket_config()).is_none() {
            let install = livesetup_core::detect::obs_install::detect();
            if let Ok(p) = ObsPaths::detect(install.as_ref().map(|i| i.install_dir.as_path())) {
                self.obs_paths = Some(p);
            }
        }
        let Some(cfg) = self.obs_paths.as_ref().and_then(|p| p.websocket_config()) else { return };
        if !cfg.enabled {
            return;
        }
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&pids, cfg.port, cfg.auth_required, &cfg.password).hash(&mut h);
        let print = h.finish();
        if self.auth_block.is_some_and(|(p, until)| p == print && now < until) {
            return;
        }
        let pw = if cfg.auth_required { cfg.password.as_deref() } else { None };
        match ObsClient::connect(cfg.port, pw, Duration::from_secs(2)) {
            Ok(c) => {
                // OBS en chargement : la version n'est pas encore donnée (code 207).
                let v = if c.obs_version.is_empty() { "(en chargement)" } else { &c.obs_version };
                (self.log)(&format!("connecté à OBS {v} (obs-websocket {})", c.ws_version));
                self.client = Some(c);
                self.auth_block = None;
                self.connect_fails = 0;
                self.health.reset();
                self.next_health = now;
                self.next_mic = now;
                // OBS rouvert : le total déjà connu, sans attendre le prochain follow.
                if let Some(n) = self.followers {
                    self.overlay("setGoal", serde_json::json!([{ "followers": n }]));
                }
            }
            Err(WsError::Auth) => {
                self.auth_block = Some((print, now + AUTH_RETRY));
                (self.log)("OBS refuse le mot de passe de pilotage : nouvel essai dans 5 min, ou dès qu'OBS ou le réglage change");
            }
            Err(e) => {
                self.connect_fails += 1;
                if self.connect_fails <= STARTING_TRIES {
                    self.next_connect = now + STARTING;
                }
                (self.log)(&format!("OBS injoignable : {e}"));
            }
        }
    }

    fn poll_health(&mut self, now: Instant) {
        if now < self.next_health {
            return;
        }
        let mut notify = None;
        let Some(c) = self.client.as_mut() else { return };
        let res = c.stream_status().and_then(|st| {
            let live = st["outputActive"].as_bool().unwrap_or(false);
            let stats = if live { c.stats()? } else { serde_json::Value::Null };
            Ok((live, st, stats))
        });
        match res {
            Ok((live, st, stats)) => {
                if live != self.live {
                    self.health.reset();
                    self.live = live;
                    // Overlays : début réel du live (durée affichée exacte, même si la page a
                    // été chargée en cours de live). Un seul appel par changement d'état.
                    let state = if live {
                        let now_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
                        let start = now_ms.saturating_sub(st["outputDuration"].as_u64().unwrap_or(0));
                        serde_json::json!([{ "live": true, "streamStart": start }])
                    } else {
                        serde_json::json!([{ "live": false }])
                    };
                    notify = Some(state);
                }
                self.last_health = if live { self.health.update(health::Sample::from_json(&st, &stats)).or(self.last_health.take()) } else { None };
                self.next_health = now + if live { Duration::from_secs(2) } else { Duration::from_secs(15) };
            }
            Err(e) if dead(&e) => self.lost(&e.to_string(), now),
            // OBS charge une collection : la connexion est bonne, on relit bientôt.
            Err(_) => self.next_health = now + Duration::from_secs(2),
        }
        if let Some(state) = notify {
            self.overlay("setState", state);
        }
    }

    /// Relève l'état du micro toutes les 3 s. Changement → tous les overlays (bus + obs-websocket).
    fn poll_mic(&mut self, now: Instant) {
        if now < self.next_mic {
            return;
        }
        self.next_mic = now + MIC_EVERY;
        let Some(c) = self.client.as_mut() else { return };
        let read = c.mic_input().and_then(|m| m.map(|m| c.input_muted(&m).map(|muted| !muted)).transpose());
        match read {
            Ok(on) if on != self.mic => {
                self.mic = on;
                self.overlay("setState", serde_json::json!([{ "mic": on }]));
            }
            Err(e) if dead(&e) => self.lost(&e.to_string(), now),
            _ => {}
        }
    }

    fn evaluate(&mut self, now: Instant, events_happened: bool) {
        if self.rules().is_empty() {
            return;
        }
        if rules::needs_process_list(self.rules()) && (events_happened || now >= self.next_proc_check) {
            self.running = livesetup_core::process::running_exe_names();
            self.next_proc_check = now + Duration::from_secs(10);
        }
        let observed = Observed {
            foreground_exe: self.fg.as_ref().map(|f| f.0.as_str()),
            foreground_title: self.fg.as_ref().map(|f| f.1.as_str()),
            running: Some(&self.running),
        };
        let desired = rules::select(self.rules(), &observed).map(|r| r.name.clone());
        let delay = self.delay();
        if let Some(name) = self.debounce.update(desired.as_deref(), now, delay) {
            self.todo = None;
            if self.paused {
                (self.log)(&format!("contexte « {name} » détecté (mode manuel : aucune action)"));
                return;
            }
            let rule = self.rules().iter().find(|r| r.name == name).cloned();
            if rule.is_some_and(|r| self.enter(&r) == Applied::Later) {
                self.todo = Some((name, now + TODO_RETRY));
            }
        }
    }

    /// Applique le contexte resté en attente (jeu lancé avant OBS, OBS en chargement).
    fn retry_todo(&mut self, now: Instant) {
        if self.client.is_none() || self.paused {
            return;
        }
        let Some((name, _)) = self.todo.clone().filter(|(_, at)| now >= *at) else { return };
        let rule = self.rules().iter().find(|r| r.name == name).cloned();
        let later = rule.is_some_and(|r| self.enter(&r) == Applied::Later);
        self.todo = later.then_some((name, now + TODO_RETRY));
    }

    /// Entre dans un contexte. La règle « toujours » ne fait que **refermer** un contexte automatique :
    /// sans lui, ou si l'utilisateur a changé de scène entre-temps, OBS n'est pas touché.
    fn enter(&mut self, r: &Rule) -> Applied {
        if !r.when.always {
            let done = self.apply(r);
            if done == Applied::Done {
                self.active = Some(r.clone());
            }
            return done;
        }
        let Some(prev) = self.active.clone() else { return Applied::Done };
        let Some(c) = self.client.as_mut() else {
            self.active = None; // OBS fermé : rien à refermer, et rien à forcer à sa réouverture
            return Applied::Done;
        };
        if let Some(auto) = &prev.scene {
            match c.current_program_scene() {
                Ok(cur) if cur == *auto => {}
                Ok(cur) => {
                    (self.log)(&format!("contexte « {} » terminé : scène « {cur} » choisie à la main, conservée", prev.name));
                    self.active = None;
                    return Applied::Done;
                }
                Err(e) => {
                    if dead(&e) {
                        self.lost(&e.to_string(), Instant::now());
                    }
                    return Applied::Later;
                }
            }
        }
        let done = self.apply(r);
        if done == Applied::Done {
            self.active = None;
        }
        done
    }

    /// Exécute les actions d'une règle. Garde-fou : uniquement si la collection active dans
    /// OBS est celle injectée par LiveSetup (sinon les noms de scènes n'ont pas de sens).
    fn apply(&mut self, r: &Rule) -> Applied {
        let expected = self.ctx.as_ref().map(|c| c.collection.clone()).unwrap_or_default();
        let Some(c) = self.client.as_mut() else {
            (self.log)(&format!("contexte « {} » : OBS non connecté", r.name));
            return Applied::Later;
        };
        match c.current_collection() {
            Ok(cur) if cur == expected => {}
            Ok(cur) => {
                (self.log)(&format!("collection active « {cur} » ≠ « {expected} » : action ignorée"));
                return Applied::Done;
            }
            Err(e) => {
                (self.log)(&format!("OBS pas encore prêt : {e}"));
                if dead(&e) {
                    self.lost(&e.to_string(), Instant::now());
                }
                return Applied::Later;
            }
        }
        let mut errors = Vec::new();
        if let Some(scene) = &r.scene {
            if c.current_program_scene().ok().as_deref() != Some(scene.as_str()) {
                if let Err(e) = c.set_program_scene(scene) {
                    errors.push(e.to_string());
                }
            }
        }
        for n in &r.mute {
            if let Err(e) = c.set_input_mute(n, true) {
                errors.push(e.to_string());
            }
        }
        for n in &r.unmute {
            if let Err(e) = c.set_input_mute(n, false) {
                errors.push(e.to_string());
            }
        }
        for (n, db) in &r.volume_db {
            if let Err(e) = c.set_input_volume_db(n, *db) {
                errors.push(e.to_string());
            }
        }
        (self.log)(&if errors.is_empty() { format!("contexte « {} » appliqué", r.name) } else { format!("contexte « {} » : {}", r.name, errors.join(" ; ")) });
        Applied::Done
    }

    fn publish(&self) {
        // En live, la santé passe avant tout le reste, mode manuel compris.
        let (text, state) = if self.paused && !self.live {
            ("LiveSetup — mode manuel (scènes automatiques en pause)".to_string(), State::Paused)
        } else if self.client.is_none() {
            (
                if self.ctx.is_none() {
                    "LiveSetup — OBS pas encore préparé".into()
                } else if self.auth_block.is_some() {
                    "LiveSetup — OBS refuse la connexion : ouvre LiveSetup, « Aide », puis « Préparer mon OBS »".into()
                } else {
                    "LiveSetup — OBS non connecté".into()
                },
                State::Disconnected,
            )
        } else if let Some(h) = &self.last_health {
            let st = match h.level {
                health::Level::Ok => State::Live,
                health::Level::Warn => State::Warn,
                health::Level::Critical => State::Critical,
            };
            (format!("LiveSetup — EN LIVE · {} · {}", h.human().0, h.summary()), st)
        } else if self.live {
            ("LiveSetup — EN LIVE".into(), State::Live)
        } else {
            (format!("LiveSetup — prêt · {}", self.debounce.current.as_deref().unwrap_or("contexte en attente")), State::Idle)
        };
        // Multistream : résumé ajouté, et l'icône passe en avertissement si une cible est tombée.
        let (text, state) = match &self.ms {
            Some((sum, lvl)) => {
                let st = match (state, lvl) {
                    (State::Live | State::Idle, 1) => State::Warn,
                    (State::Live | State::Idle | State::Warn, 2) => State::Critical,
                    (s, _) => s,
                };
                (format!("{text} · {sum}"), st)
            }
            None => (text, state),
        };
        let text = match &self.flash {
            Some((f, _)) => format!("LiveSetup — {f} · {}", text.trim_start_matches("LiveSetup — ")),
            None => text,
        };
        // Les infobulles Windows sont limitées à 127 caractères.
        (self.ui)(Ui::Status(text.chars().take(127).collect(), state));
    }

    pub fn run(mut self, rx: Receiver<Event>) {
        let mut last_published = None;
        loop {
            let now = Instant::now();
            let mut wait = MODE_EVERY;
            if let Some(r) = self.debounce.remaining(now, self.delay()) {
                wait = wait.min(r + Duration::from_millis(20));
            }
            if self.ms.is_some() {
                wait = wait.min(self.next_ms.saturating_duration_since(now));
            }
            if let Some((_, at)) = &self.flash {
                wait = wait.min((*at + FLASH).saturating_duration_since(now));
            }
            if self.client.is_some() {
                wait = wait.min(self.next_health.saturating_duration_since(now));
                wait = wait.min(self.next_mic.saturating_duration_since(now)).min(ALIVE_EVERY);
                if let Some((_, at)) = self.todo.as_ref().filter(|_| !self.paused) {
                    wait = wait.min(at.saturating_duration_since(now));
                }
            } else {
                wait = wait.min(self.next_connect.saturating_duration_since(now));
            }
            let mut event = false;
            match rx.recv_timeout(wait.max(Duration::from_millis(50))) {
                Ok(Event::Quit) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Event::Foreground { exe, title }) => {
                    let now = Instant::now();
                    if self.client.is_none() && exe.eq_ignore_ascii_case(livesetup_core::process::OBS_EXE) {
                        self.next_connect = now; // OBS vient d'apparaître : raccourcis prêts tout de suite
                    }
                    if self.watch.armed && now >= self.next_rehook {
                        self.next_rehook = now + REHOOK_EVERY;
                        (self.ui)(Ui::Rehook);
                    }
                    self.fg = Some((exe, title));
                    event = true;
                }
                Ok(Event::Wake) => event = true,
                Ok(Event::Reload) => {
                    self.auth_block = None;
                    self.mic = None;
                    self.live = false;
                    self.client = None;
                    self.next_connect = Instant::now();
                    self.reload();
                    event = true;
                }
                Ok(Event::Hotkey(a)) => {
                    self.hotkey(a);
                }
                Ok(Event::Keys(list)) => {
                    if list.iter().any(|s| s.1 == "error") {
                        (self.log)("Windows refuse l'écoute du clavier : nouvel essai toutes les 30 s");
                    }
                    let st: serde_json::Map<_, _> = list.iter().map(|(a, s)| (a.key().to_string(), serde_json::json!(s))).collect();
                    let _ = livesetup_core::util::write_atomic(&self.app.state_dir.join("hotkeys.json"), serde_json::Value::Object(st).to_string().as_bytes());
                }
                Ok(Event::Follow(name)) => self.overlay("triggerAlert", livesetup_core::twitch::alert(&name)),
                Ok(Event::Tip(t)) => self.overlay("triggerAlert", livesetup_core::tips::alert(&t)),
                Ok(Event::Followers(n)) => {
                    self.followers = Some(n);
                    self.overlay("setGoal", serde_json::json!([{ "followers": n }]));
                }
                Ok(Event::Note(line)) => (self.log)(&line),
                Err(RecvTimeoutError::Timeout) => {}
            }
            // Avant toute action : le mode choisi dans l'interface ou le menu de l'icône.
            event |= self.sync_mode();
            let now = Instant::now();
            self.start_bus(now);
            if self.flash.as_ref().is_some_and(|(_, at)| now >= *at + FLASH) {
                self.flash = None;
            }
            if self.client.as_mut().is_some_and(|c| !c.alive()) {
                self.lost("OBS se ferme", now);
            }
            self.try_connect(now);
            self.poll_health(now);
            self.poll_mic(now);
            self.poll_multistream(now);
            self.evaluate(now, event);
            self.retry_todo(now);
            let snapshot = (self.paused, (self.client.is_some(), self.auth_block.is_some()), self.live, self.last_health.clone(), self.debounce.current.clone(), self.ms.clone(), self.flash.clone());
            if last_published.as_ref() != Some(&snapshot) {
                self.publish();
                last_published = Some(snapshot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livesetup_core::preset::When;
    use serde_json::{json, Value};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use tungstenite::handshake::server::{Request, Response};
    use tungstenite::Message;

    /// Faux OBS : répond 207 aux `busy` premières lectures de collection, note les scènes demandées.
    /// `last` : après cette requête, la connexion est coupée net.
    /// Une scène demandée devient la scène à l'antenne (la dernière de `seen`, sinon « Discussion »).
    fn fake_obs(mut busy: u32, last: &'static str) -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            #[allow(clippy::result_large_err)]
            let mut ws = tungstenite::accept_hdr(l.accept().unwrap().0, |_: &Request, mut r: Response| {
                r.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
                Ok(r)
            })
            .unwrap();
            let send = |ws: &mut tungstenite::WebSocket<std::net::TcpStream>, v: Value| ws.send(Message::Text(v.to_string())).is_ok();
            send(&mut ws, json!({"op":0,"d":{"obsWebSocketVersion":"5.6.0","rpcVersion":1}}));
            ws.read().unwrap();
            send(&mut ws, json!({"op":2,"d":{"negotiatedRpcVersion":1}}));
            while let Ok(Message::Text(t)) = ws.read() {
                let r: Value = serde_json::from_str(&t).unwrap();
                let ty = r["d"]["requestType"].as_str().unwrap().to_string();
                let (mut code, mut data) = (100, json!({}));
                match ty.as_str() {
                    "GetVersion" => data = json!({ "obsVersion": "33.0.3" }),
                    "GetSceneCollectionList" if busy > 0 => {
                        busy -= 1;
                        code = 207;
                    }
                    "GetSceneCollectionList" => data = json!({ "currentSceneCollectionName": "LiveSetup" }),
                    "GetSceneList" => data = json!({ "scenes": (["Fin du live", "Pause", "Just Chatting", "Jeu", "Starting Soon"].map(|s| json!({ "sceneName": s }))) }),
                    "GetCurrentProgramScene" => data = json!({ "currentProgramSceneName": log.lock().unwrap().last().cloned().unwrap_or_else(|| "Discussion".into()) }),
                    "CallVendorRequest" => {
                        let ev = &r["d"]["requestData"]["requestData"]["event_data"];
                        log.lock().unwrap().push(format!("{}:{}:{}", ev["method"], ev["args"][0]["kind"], ev["args"][0]["name"]).replace('"', ""));
                    }
                    "SetCurrentProgramScene" => log.lock().unwrap().push(r["d"]["requestData"]["sceneName"].as_str().unwrap().into()),
                    _ => {}
                }
                send(&mut ws, json!({"op":7,"d":{"requestType":ty,"requestId":r["d"]["requestId"],"requestStatus":{"result":code == 100,"code":code},"responseData":data}}));
                if ty == last {
                    return;
                }
            }
        });
        (port, seen)
    }

    fn rule(name: &str, scene: &str, when: When) -> Rule {
        Rule { name: name.into(), priority: 1, when, scene: Some(scene.into()), mute: vec![], unmute: vec![], volume_db: Default::default() }
    }

    fn engine() -> (Engine<impl Fn(Ui)>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("ls-engine-{}", livesetup_core::util::short_id()));
        let app = AppPaths::at(&dir);
        app.ensure().unwrap();
        let mut e = Engine::new(app, None, |_| {}, Box::new(|_| {}));
        let rules = vec![rule("jeu", "Jeu", When { foreground_exe: vec!["cs2.exe".into()], ..Default::default() }), rule("bureau", "Pause", When { always: true, ..Default::default() })];
        e.ctx = Some(serde_json::from_value(json!({ "preset_id": "t", "profile": "LiveSetup", "collection": "LiveSetup", "debounce_ms": 0, "rules": rules })).unwrap());
        (e, dir)
    }

    fn connect(port: u16) -> Option<ObsClient> {
        Some(ObsClient::connect(port, None, Duration::from_secs(2)).unwrap())
    }

    #[test]
    fn game_started_before_obs_is_applied_once_obs_is_ready() {
        let (mut e, dir) = engine();
        let t = Instant::now();
        // Bureau seul, OBS fermé : rien n'est forcé quand OBS s'ouvrira.
        e.evaluate(t, true);
        e.evaluate(t, true);
        assert!(e.debounce.current.as_deref() == Some("bureau") && e.todo.is_none());
        // Jeu lancé avant OBS : gardé en attente.
        e.fg = Some(("cs2.exe".into(), String::new()));
        e.evaluate(t, true);
        e.evaluate(t, true);
        assert_eq!(e.todo.as_ref().map(|x| x.0.as_str()), Some("jeu"));
        let (port, seen) = fake_obs(1, "-");
        e.client = connect(port);
        e.retry_todo(t + Duration::from_secs(6));
        assert!(e.client.is_some() && e.todo.is_some() && seen.lock().unwrap().is_empty(), "207 : OBS charge encore");
        e.retry_todo(t + Duration::from_secs(12));
        assert!(e.todo.is_none());
        assert_eq!(*seen.lock().unwrap(), vec!["Jeu".to_string()]);
        // Reconnexion simple : la scène choisie à la main n'est pas touchée.
        e.evaluate(t + Duration::from_secs(20), true);
        e.retry_todo(t + Duration::from_secs(20));
        assert_eq!(seen.lock().unwrap().len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Un follow ou un don vu par son thread devient une alerte dans OBS.
    #[test]
    fn a_follow_reaches_the_overlays() {
        let (mut e, dir) = engine();
        let (port, seen) = fake_obs(0, "-");
        e.client = connect(port);
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Event::Follow("ItsLorz".into())).unwrap();
        tx.send(Event::Tip(livesetup_core::tips::Tip { id: "1".into(), name: "Marco".into(), amount: "5,00 €".into(), message: String::new() })).unwrap();
        tx.send(Event::Quit).unwrap();
        e.run(rx);
        assert!(seen.lock().unwrap().iter().any(|x| x == "triggerAlert:follow:ItsLorz"), "{:?}", seen.lock().unwrap());
        assert!(seen.lock().unwrap().iter().any(|x| x == "triggerAlert:tip:Marco"), "{:?}", seen.lock().unwrap());
        std::fs::remove_dir_all(dir).unwrap();
    }
    /// La scène choisie à la main n'est jamais remplacée, et rien n'est forcé au démarrage.
    #[test]
    fn manual_scene_choices_are_respected() {
        let (mut e, dir) = engine();
        let (port, seen) = fake_obs(0, "-");
        e.client = connect(port);
        let t = Instant::now();
        let run = |e: &mut Engine<_>, exe: &str| {
            e.fg = Some((exe.into(), String::new()));
            e.evaluate(t, true);
            e.evaluate(t, true);
        };
        let scenes = || seen.lock().unwrap().clone();
        run(&mut e, "explorer.exe");
        assert!(scenes().is_empty(), "démarrage sur le bureau : scène en cours conservée");
        run(&mut e, "cs2.exe");
        run(&mut e, "explorer.exe");
        assert_eq!(scenes(), ["Jeu", "Pause"], "jeu quitté depuis sa scène : règle du bureau");
        run(&mut e, "cs2.exe");
        seen.lock().unwrap().push("Fin".into()); // l'utilisateur change de scène dans OBS
        run(&mut e, "explorer.exe");
        assert_eq!(scenes().last().unwrap(), "Fin", "jeu quitté : choix manuel conservé");
        // Rechargement (nouvelle préparation) : toujours rien de forcé.
        e.debounce = Debouncer::default();
        e.active = None;
        run(&mut e, "explorer.exe");
        assert_eq!(scenes().last().unwrap(), "Fin");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn manual_mode_set_elsewhere_is_seen_before_acting() {
        let (mut e, dir) = engine();
        let (port, seen) = fake_obs(0, "-");
        e.client = connect(port);
        livesetup_core::live::set_scenes_manual(&e.app, true).unwrap();
        assert!(e.sync_mode() && e.paused && !e.sync_mode());
        e.fg = Some(("cs2.exe".into(), String::new()));
        let t = Instant::now();
        e.evaluate(t, true);
        e.evaluate(t, true);
        assert!(seen.lock().unwrap().is_empty(), "mode manuel : aucune action");
        // Un daemon relancé garde le mode choisi.
        let again = Engine::new(e.app.clone(), None, |_| {}, Box::new(|_| {}));
        assert!(again.paused);
        // Réactivé pendant le jeu : sa scène est reprise.
        livesetup_core::live::set_scenes_manual(&e.app, false).unwrap();
        assert!(e.sync_mode());
        e.evaluate(t, true);
        e.evaluate(t, true);
        assert_eq!(*seen.lock().unwrap(), ["Jeu"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dead_connection_is_dropped_and_state_forgotten() {
        let (mut e, dir) = engine();
        let (port, _) = fake_obs(0, "GetSceneCollectionList");
        e.client = connect(port);
        e.mic = Some(true);
        e.live = true;
        let r = e.rules()[0].clone();
        e.apply(&r); // la connexion est coupée après la première réponse
        e.next_mic = Instant::now();
        e.poll_mic(Instant::now());
        assert!(e.client.is_none() && e.mic.is_none() && !e.live);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unreadable_settings_keep_current_hotkeys() {
        let (mut e, dir) = engine();
        assert_eq!(e.watch.keys.len(), 7, "touches par défaut au premier lancement");
        let before = e.watch.clone();
        std::fs::write(e.app.config_file(), "hotkeys = [[[").unwrap();
        e.load_hotkeys();
        assert_eq!(e.watch, before);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Chaque raccourci de scène demande la bonne scène.
    #[test]
    fn scene_keys_change_the_scene() {
        let (mut e, dir) = engine();
        let (port, seen) = fake_obs(0, "-");
        e.client = connect(port);
        e.todo = Some(("jeu".into(), Instant::now()));
        for a in [Action::Starting, Action::Game, Action::JustChatting, Action::PauseScene] {
            e.hotkey(a);
        }
        assert_eq!(*seen.lock().unwrap(), ["Starting Soon", "Jeu", "Just Chatting", "Pause"]);
        assert!(e.todo.is_none(), "un contexte en attente ne remplace pas la scène choisie");
        assert_eq!(e.flash.as_ref().unwrap().0, "Scène « Pause »");
        e.hotkey(Action::PauseScene);
        assert_eq!(seen.lock().unwrap().len(), 4, "déjà sur cette scène : rien à faire");
        e.hotkey(Action::Camera);
        assert!(e.flash.as_ref().unwrap().0.contains("aucune caméra"), "jamais « coupée » sans caméra trouvée");
        e.hotkey(Action::Ending);
        assert_eq!(seen.lock().unwrap().last().unwrap(), "Fin du live");
        // Autre collection ouverte dans OBS : les scènes de l'utilisateur ne sont pas touchées.
        e.ctx.as_mut().unwrap().collection = "Autre".into();
        e.hotkey(Action::Game);
        assert_eq!(seen.lock().unwrap().last().unwrap(), "Fin du live");
        assert!(e.flash.as_ref().unwrap().0.contains("sans effet"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Les touches ne sont écoutées que quand OBS est ouvert.
    #[test]
    fn keys_are_watched_only_while_obs_is_open() {
        let dir = std::env::temp_dir().join(format!("ls-engine-{}", livesetup_core::util::short_id()));
        let app = AppPaths::at(&dir);
        app.ensure().unwrap();
        let sent = Arc::new(Mutex::new(Vec::new()));
        let log = sent.clone();
        let ui = move |u: Ui| {
            if let Ui::Hotkeys(w) = u {
                log.lock().unwrap().push((w.keys.len(), w.armed));
            }
        };
        let mut e = Engine::new(app, None, ui, Box::new(|_| {}));
        for open in [true, true, false] {
            e.arm(open);
        }
        assert_eq!(*sent.lock().unwrap(), [(7, false), (7, true), (7, false)]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
