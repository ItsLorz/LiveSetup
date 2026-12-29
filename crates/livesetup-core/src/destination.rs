//! Parcours « Débutant Zéro-Stress » : où l'utilisateur diffuse, et ce que LiveSetup en déduit.
//!
//! L'utilisateur prend **une** décision (Twitch, TikTok, ou les deux) ; ce module la transforme en
//! un état de la machine ci-dessous, une pastille de faisabilité (vert / orange / rouge) et une
//! checklist humaine (« Prêt » / « À faire » / « Automatique »). Fonctions pures, sans E/S :
//! l'appelant fournit les faits mesurés ([`Facts`]).
//!
//! ```text
//!   choix Twitch  ─────────────────────────────▶ twitch_only      (16:9, profil principal)
//!   choix TikTok  ─────────────────────────────▶ tiktok_only      (9:16, profil vertical)
//!   choix Les deux ─┬─ faisable (vert/orange) ─▶ simulcast_guided (16:9 Twitch + 9:16 TikTok,
//!                   │                                              dock Aitum Vertical)
//!                   └─ trop juste (rouge) ─────▶ fallback_safe    (propose Twitch seul ou
//!                                                                  TikTok seul, en 1 clic)
//!   fallback_safe ── « Passer en mode sûr » ───▶ twitch_only | tiktok_only
//!   simulcast_guided ── upload/VRAM mesurés trop justes ──▶ fallback_safe
//! ```
//!
//! Le simulcast passe par le plugin **Aitum Vertical** (un seul OBS, deux canvas) : la 2e instance
//! d'OBS laisse les overlays noirs (CEF, constaté sur OBS 33.0.3, voir `dual.rs`) et n'est donc
//! jamais proposée aux débutants (elle reste dans le Mode Avancé).
//!
//! [`humanize`] traduit chaque contrôle de pré-vol technique (`preflight::Check`) en phrase courte
//! + action de réparation. La table complète est documentée dans `docs/BEGINNER_FLOW.md`.

use crate::preflight::{Check, Level};
use serde::{Deserialize, Serialize};

/// Choix de l'utilisateur à l'étape « Plateforme ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Destination {
    #[default]
    Twitch,
    Tiktok,
    Both,
}

impl Destination {
    pub fn parse(s: &str) -> Destination {
        match s {
            "tiktok" => Destination::Tiktok,
            "both" => Destination::Both,
            _ => Destination::Twitch,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Destination::Twitch => "twitch",
            Destination::Tiktok => "tiktok",
            Destination::Both => "both",
        }
    }
    /// Format du profil OBS principal à injecter.
    pub fn main_format(self) -> &'static str {
        match self {
            Destination::Tiktok => "vertical",
            _ => "horizontal",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Destination::Twitch => "Twitch",
            Destination::Tiktok => "TikTok",
            Destination::Both => "Twitch + TikTok",
        }
    }
}

/// États de la machine (voir le schéma du module).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowState {
    TwitchOnly,
    TiktokOnly,
    SimulcastGuided,
    FallbackSafe,
}

/// Pastille de faisabilité affichée sur la carte « Twitch + TikTok ».
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Light {
    Green,
    Orange,
    Red,
}

/// Faits mesurés par l'appelant (détection matérielle, réglages, plugins, clés).
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// Encodeur matériel disponible (NVENC / AMF / QSV).
    pub hw_encoder: bool,
    /// NVIDIA NVENC (2 sessions simultanées sans souci sur les GeForce récentes).
    pub nvenc: bool,
    /// VRAM dédiée de la carte principale (Mo).
    pub vram_total_mb: Option<u64>,
    /// VRAM libre mesurée maintenant (Mo).
    pub vram_free_mb: Option<u64>,
    /// Upload mesuré ou saisi (kb/s).
    pub upload_kbps: Option<u32>,
    /// Débit du 16:9 (vidéo + audio, kb/s).
    pub horizontal_kbps: u32,
    /// Débit du 9:16 (vidéo + audio, kb/s).
    pub vertical_kbps: u32,
    /// Plugin Aitum Vertical installé et chargeable.
    pub vertical_plugin: bool,
    /// Version d'OBS (le plugin exige OBS ≥ 31).
    pub obs_version: Option<(u32, u32, u32)>,
    /// Clés enregistrées (chiffrées) : Twitch, TikTok (serveur + clé).
    pub twitch_key: bool,
    pub tiktok_key: bool,
    /// TikTok sans clé, par TikTok LIVE Studio (choix de l'étape « Plateforme ») ; application installée ?
    pub tiktok_studio: bool,
    pub studio_installed: bool,
}

/// Marges réseau (identiques au pré-vol du multistream).
pub const UPLOAD_WARN: f64 = 0.75;
pub const UPLOAD_FAIL: f64 = 0.90;
/// Surcoût protocolaire RTMP/TCP.
pub const OVERHEAD: f64 = 1.05;
/// En dessous : 2e encodage risqué (images perdues).
pub const VRAM_FREE_RED_MB: u64 = 500;
pub const VRAM_FREE_ORANGE_MB: u64 = 1200;
pub const VRAM_TOTAL_ORANGE_MB: u64 = 4096;
/// Version minimale d'OBS pour Aitum Vertical 1.6.x (constaté : l'installeur refuse OBS < 31).
pub const VERTICAL_MIN_OBS: (u32, u32, u32) = (31, 0, 0);

/// Action proposée par un bouton (l'UI la mappe sur une commande).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    ConnectTwitch,
    ConnectTiktok,
    TestUpload,
    InstallVertical,
    InstallStudio,
    SwitchTwitchOnly,
    SwitchTiktokOnly,
    UpdateObs,
    InstallObs,
    OpenObsOnce,
    PickDevices,
    EditLook,
    RenameInObs,
    FreeDisk,
    CloseObs,
    Retry,
}

/// Ligne de la checklist (étape « Vérification », accueil).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Todo {
    pub id: &'static str,
    pub label: String,
    /// `ready` | `todo` | `auto`
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolution {
    pub requested: Destination,
    pub state: FlowState,
    /// Destination effectivement préparée (différente de `requested` en `fallback_safe` une fois
    /// le mode sûr accepté ; en attendant, la plus sûre des deux).
    pub effective: Destination,
    pub light: Light,
    /// Raisons humaines de la pastille (vide si vert sans réserve).
    pub reasons: Vec<String>,
    /// Upload nécessaire pour le choix demandé (kb/s, surcoût compris).
    pub upload_needed_kbps: u32,
    pub checklist: Vec<Todo>,
    /// Bascules proposées en un clic.
    pub safe_switches: Vec<Action>,
}

fn upload_needed(dest: Destination, f: &Facts) -> u32 {
    let raw = match dest {
        Destination::Twitch => f.horizontal_kbps,
        Destination::Tiktok => f.vertical_kbps,
        Destination::Both => f.horizontal_kbps + f.vertical_kbps,
    };
    (raw as f64 * OVERHEAD).round() as u32
}

/// kb/s → Mb/s à la française (« 12,9 »).
pub fn mbps(kbps: u32) -> String {
    format!("{:.1}", kbps as f64 / 1000.0).replace('.', ",")
}

/// Pastille + raisons pour une destination donnée.
pub fn feasibility(dest: Destination, f: &Facts) -> (Light, Vec<String>) {
    let mut light = Light::Green;
    let mut why = Vec::new();
    let mut bump = |l: Light, msg: String, light: &mut Light| {
        if l > *light {
            *light = l;
        }
        why.push(msg);
    };
    let need = upload_needed(dest, f);
    match f.upload_kbps.filter(|u| *u > 0) {
        Some(up) => {
            let ratio = need as f64 / up as f64;
            let txt = format!("Il faut {} Mb/s d'envoi, ta connexion en a {}", mbps(need), mbps(up));
            if ratio > UPLOAD_FAIL {
                bump(Light::Red, format!("{txt} : trop juste"), &mut light);
            } else if ratio > UPLOAD_WARN {
                bump(Light::Orange, format!("{txt} : ça passe, sans grande marge"), &mut light);
            }
        }
        None if dest == Destination::Both => bump(Light::Orange, format!("Débit d'envoi pas encore testé ({} Mb/s nécessaires)", mbps(need)), &mut light),
        None => {}
    }
    if dest == Destination::Both {
        if !f.hw_encoder {
            bump(Light::Red, "Pas d'encodeur vidéo sur ta carte graphique : deux vidéos à la fois ralentiraient tes jeux".into(), &mut light);
        } else if !f.nvenc {
            bump(Light::Orange, "Deux vidéos encodées par ta carte graphique : surveille la fluidité en jeu".into(), &mut light);
        }
        match f.vram_free_mb {
            Some(v) if v < VRAM_FREE_RED_MB => bump(Light::Red, format!("Mémoire de la carte graphique presque pleine ({v} Mo libres)"), &mut light),
            Some(v) if v < VRAM_FREE_ORANGE_MB => bump(Light::Orange, format!("Mémoire de la carte graphique un peu juste ({v} Mo libres)"), &mut light),
            _ => {}
        }
        if f.vram_total_mb.is_some_and(|t| t < VRAM_TOTAL_ORANGE_MB) {
            bump(Light::Orange, "Carte graphique d'entrée de gamme (moins de 4 Go)".into(), &mut light);
        }
        if f.obs_version.is_some_and(|v| v < VERTICAL_MIN_OBS) {
            bump(Light::Red, "Ton OBS est trop ancien pour le format vertical synchronisé (OBS 31 minimum)".into(), &mut light);
        }
    } else if !f.hw_encoder {
        bump(Light::Orange, "Pas d'encodeur sur la carte graphique : la vidéo sera encodée par le processeur".into(), &mut light);
    }
    (light, why)
}

/// Résout l'état de la machine pour le choix de l'utilisateur.
pub fn resolve(requested: Destination, f: &Facts) -> Resolution {
    let (light, reasons) = feasibility(requested, f);
    let (state, effective) = match requested {
        Destination::Twitch => (FlowState::TwitchOnly, Destination::Twitch),
        Destination::Tiktok => (FlowState::TiktokOnly, Destination::Tiktok),
        Destination::Both if light == Light::Red => (FlowState::FallbackSafe, Destination::Twitch),
        Destination::Both => (FlowState::SimulcastGuided, Destination::Both),
    };
    let safe_switches = match state {
        FlowState::FallbackSafe => vec![Action::SwitchTwitchOnly, Action::SwitchTiktokOnly],
        FlowState::SimulcastGuided if light == Light::Orange => vec![Action::SwitchTwitchOnly, Action::SwitchTiktokOnly],
        _ => vec![],
    };
    let mut checklist = Vec::new();
    let twitch = matches!(effective, Destination::Twitch | Destination::Both);
    let tiktok = matches!(effective, Destination::Tiktok | Destination::Both);
    if twitch {
        checklist.push(if f.twitch_key {
            Todo { id: "twitch", label: "Twitch : clé enregistrée".into(), status: "ready", action: None }
        } else {
            Todo { id: "twitch", label: "Twitch : clé à ajouter".into(), status: "todo", action: Some(Action::ConnectTwitch) }
        });
    }
    if tiktok {
        checklist.push(if f.tiktok_studio && f.studio_installed {
            Todo { id: "tiktok", label: "TikTok LIVE Studio : installé".into(), status: "ready", action: None }
        } else if f.tiktok_studio {
            Todo { id: "tiktok", label: "TikTok LIVE Studio : à installer".into(), status: "todo", action: Some(Action::InstallStudio) }
        } else if f.tiktok_key {
            Todo { id: "tiktok", label: "TikTok : clé enregistrée".into(), status: "ready", action: None }
        } else {
            Todo { id: "tiktok", label: "TikTok : clé à ajouter".into(), status: "todo", action: Some(Action::ConnectTiktok) }
        });
    }
    if state == FlowState::SimulcastGuided {
        checklist.push(if f.vertical_plugin {
            Todo { id: "vertical", label: "Format vertical synchronisé : prêt".into(), status: "ready", action: None }
        } else {
            Todo { id: "vertical", label: "Module vertical à installer (guidé, 1 clic)".into(), status: "todo", action: Some(Action::InstallVertical) }
        });
        if f.upload_kbps.is_none() {
            checklist.push(Todo { id: "upload", label: "Débit d'envoi : à tester (5 s)".into(), status: "todo", action: Some(Action::TestUpload) });
        }
    }
    checklist.push(Todo { id: "obs", label: "Configuration d'OBS : automatique".into(), status: "auto", action: None });
    Resolution { requested, state, effective, light, reasons, upload_needed_kbps: upload_needed(requested, f), checklist, safe_switches }
}

/// Contrôle de pré-vol traduit pour un débutant.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Human {
    pub id: String,
    pub level: Level,
    /// Phrase courte, sans jargon.
    pub title: String,
    /// Détail technique d'origine (« Que s'est-il passé ? »), jamais affiché d'office.
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    /// Bouton : libellé humain de l'action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_label: Option<&'static str>,
}

/// Libellé du bouton d'une action.
pub fn action_label(a: Action) -> &'static str {
    match a {
        Action::ConnectTwitch => "Connecter Twitch",
        Action::ConnectTiktok => "Connecter TikTok",
        Action::TestUpload => "Tester ma connexion",
        Action::InstallVertical => "Installer (guidé)",
        Action::InstallStudio => "Télécharger",
        Action::SwitchTwitchOnly => "Passer en Twitch seul",
        Action::SwitchTiktokOnly => "Passer en TikTok seul",
        Action::UpdateObs => "Mettre OBS à jour",
        Action::InstallObs => "Installer OBS",
        Action::OpenObsOnce => "Ouvrir OBS une fois",
        Action::PickDevices => "Choisir mon matériel",
        Action::EditLook => "Corriger mon look",
        Action::RenameInObs => "Comment faire ?",
        Action::FreeDisk => "Libérer de l'espace",
        Action::CloseObs => "Fermer OBS proprement",
        Action::Retry => "Réessayer",
    }
}

/// Table de traduction pré-vol → message humain. Ordre : préfixe d'id le plus précis d'abord.
/// (id ou préfixe, niveau visé ou `None` = tous, phrase, action)
const TABLE: &[(&str, Option<Level>, &str, Option<Action>)] = &[
    // OBS
    ("obs.version", Some(Level::Fail), "Ton OBS est trop ancien pour ce style", Some(Action::UpdateObs)),
    ("obs.version", Some(Level::Warn), "Version d'OBS récente : tout devrait marcher, vérifie juste tes scènes après le lancement", None),
    ("obs.version", Some(Level::Ok), "OBS est à jour", None),
    ("obs.install", None, "OBS n'est pas installé sur ce PC", Some(Action::InstallObs)),
    ("obs.running", None, "OBS est ouvert : il sera fermé proprement puis rouvert, tout seul", None),
    ("obs.config", None, "OBS n'a encore jamais été ouvert sur ce PC", Some(Action::OpenObsOnce)),
    ("obs.plugins.custom", None, "Une source vient d'un module ajouté à OBS : vérifie-la après le lancement", None),
    ("obs.plugins", Some(Level::Fail), "Ton OBS est incomplet (des modules manquent)", Some(Action::UpdateObs)),
    ("obs.plugins", Some(Level::Ok), "Tous les modules d'OBS nécessaires sont là", None),
    // Vidéo / encodeur
    ("encoder.cpu", None, "Sans encodeur sur la carte graphique, le 60 images/s peut saccader", None),
    ("encoder", Some(Level::Ok), "Ta carte graphique encode la vidéo : zéro impact sur tes FPS", None),
    ("encoder", None, "Ta carte graphique n'encode pas la vidéo : le processeur s'en charge", None),
    ("video.canvas", Some(Level::Ok), "Image réglée sur ton écran", None),
    ("video.ratio", None, "Ton écran n'a pas un format standard : l'image sera adaptée", None),
    ("video.output", None, "Résolution d'envoi ajustée automatiquement", None),
    ("video.base", None, "Écran non détecté : image en 1920×1080", None),
    ("video.fps", None, "Ton écran affiche moins d'images que le stream : rien de grave", None),
    ("video.webcam.saved", None, "Ta webcam habituelle n'est pas détectée", Some(Action::PickDevices)),
    ("video.webcam", Some(Level::Ok), "Webcam détectée", None),
    ("video.webcam", None, "Webcam pas encore choisie : tu pourras la choisir dans OBS", Some(Action::PickDevices)),
    ("video.monitor", None, "Écran à capturer : OBS prendra l'écran principal", None),
    ("format.vertical", None, "Format vertical : webcam en haut, jeu au centre, chat en bas", None),
    // Audio
    ("audio.vod.desktop", None, "Pour une rediffusion 100 % sans musique, Spotify doit jouer sur une autre sortie que le jeu", None),
    ("audio.vod", Some(Level::Ok), "Ta musique est entendue en direct mais retirée de la rediffusion Twitch", None),
    ("output.bitrate", Some(Level::Ok), "Qualité adaptée à ta connexion pour éviter les coupures", None),
    ("audio.calibration", None, "Micro et son pas encore vérifiés", Some(Action::PickDevices)),
    ("audio.monitoring", None, "Casque introuvable : le son par défaut de Windows sera utilisé", Some(Action::PickDevices)),
    ("audio.", None, "Un périphérique audio a changé : le son par défaut de Windows sera utilisé", Some(Action::PickDevices)),
    // Look / overlays
    ("overlays", Some(Level::Fail), "Ton look contient une valeur invalide (couleur ou pseudo)", Some(Action::EditLook)),
    ("overlays", Some(Level::Ok), "Overlays prêts", None),
    ("chat", Some(Level::Warn), "Ajoute ton pseudo Twitch pour afficher ton chat et tes alertes", Some(Action::EditLook)),
    ("chat", Some(Level::Ok), "Chat et alertes branchés sur ta chaîne", None),
    ("widgets", None, "Ton widget personnel remplace l'overlay correspondant", None),
    // Noms / disque / collection
    ("names.", None, "Un profil OBS porte déjà ce nom et n'a pas été créé par LiveSetup", Some(Action::RenameInObs)),
    ("disk", Some(Level::Fail), "Disque presque plein", Some(Action::FreeDisk)),
    ("disk", Some(Level::Warn), "Peu d'espace disque libre", Some(Action::FreeDisk)),
    ("disk", Some(Level::Ok), "Espace disque suffisant", None),
    ("collection.canvas", None, "Les scènes verticales que tu as faites toi-même sont conservées", None),
    ("vertical.scenes", Some(Level::Ok), "Tes scènes verticales pour TikTok sont créées toutes seules", None),
    ("vertical.scenes", None, "Impossible de préparer tes scènes verticales", Some(Action::Retry)),
    ("collection", None, "Impossible de préparer tes scènes", Some(Action::Retry)),
    ("websocket", None, "Pilotage automatique d'OBS : activé pendant la configuration", None),
    // Multistream / double diffusion (Mode Avancé → messages débutant)
    ("ms.upload", Some(Level::Fail), "Ta connexion est trop juste pour diffuser sur les deux plateformes", Some(Action::SwitchTwitchOnly)),
    ("ms.upload", Some(Level::Warn), "Débit d'envoi à vérifier", Some(Action::TestUpload)),
    ("ms.upload", Some(Level::Ok), "Ta connexion suit", None),
    ("ms.bin.", None, "Module de double-diffusion requis", Some(Action::InstallVertical)),
    ("ms.port.", Some(Level::Fail), "Un autre programme bloque la double-diffusion", Some(Action::Retry)),
    ("ms.port.", Some(Level::Ok), "Connexions locales disponibles", None),
    ("ms.vram", Some(Level::Warn), "Mémoire de la carte graphique un peu juste pour deux vidéos", Some(Action::SwitchTwitchOnly)),
    ("ms.vram", Some(Level::Ok), "Mémoire de la carte graphique suffisante", None),
    ("ms.dual", Some(Level::Fail), "Le format vertical reste à préparer", Some(Action::InstallVertical)),
    ("ms.dual", None, "Deux vidéos en même temps : surveille la fluidité en jeu", None),
    ("ms.targets", None, "Aucune plateforme connectée", Some(Action::ConnectTwitch)),
    ("ms.multirtmp", Some(Level::Fail), "Module de diffusion multiple absent ou incompatible", Some(Action::InstallVertical)),
    ("ms.", None, "Diffusion : réglage avancé", None),
    // Dual-Preview
    ("dual.cef", None, "Dans un 2e OBS, les overlays restent noirs : utilise le format vertical synchronisé", Some(Action::InstallVertical)),
    ("dual.vram", Some(Level::Fail), "Mémoire de la carte graphique insuffisante pour deux vidéos", Some(Action::SwitchTwitchOnly)),
    ("dual.vram", Some(Level::Warn), "Mémoire de la carte graphique un peu juste pour deux vidéos", None),
    ("dual.vram", Some(Level::Ok), "Mémoire de la carte graphique suffisante", None),
    ("dual.encoder", Some(Level::Warn), "Pas d'encodeur sur la carte graphique pour la 2e vidéo", Some(Action::SwitchTwitchOnly)),
    ("dual.", None, "Format vertical : vérification", None),
];

/// Traduit un contrôle de pré-vol. Un id inconnu garde un message générique (jamais le jargon).
pub fn humanize(c: &Check) -> Human {
    let hit = TABLE.iter().find(|(id, lvl, _, _)| {
        let matches_id = if id.ends_with('.') { c.id.starts_with(id) } else { c.id == *id };
        matches_id && lvl.is_none_or(|l| l == c.level || (l == Level::Ok && c.level == Level::Info))
    });
    let (title, action) = match hit {
        Some((_, _, t, a)) => (t.to_string(), *a),
        None => (
            match c.level {
                Level::Fail => "Un point bloque la configuration".to_string(),
                Level::Warn => "Un point mérite ton attention".to_string(),
                _ => "Vérification faite".to_string(),
            },
            if c.level == Level::Fail { Some(Action::Retry) } else { None },
        ),
    };
    let detail = match &c.hint {
        Some(h) => format!("{} — {h}", c.message),
        None => c.message.clone(),
    };
    Human { id: c.id.clone(), level: c.level, title, detail, action, action_label: action.map(action_label) }
}

/// Erreur technique (texte d'une commande échouée) → phrase courte + action.
pub fn humanize_error(err: &str) -> (String, Option<Action>) {
    let e = err.to_lowercase();
    let table: &[(&[&str], &str, Option<Action>)] = &[
        (&["retour à l'état d'avant incomplet", "restauration interrompue"], "La remise en état n'est pas terminée : ferme OBS et rouvre LiveSetup, il la finit tout seul", None),
        (&["dans une autre fenêtre"], "LiveSetup travaille déjà dans une autre fenêtre : attends qu'elle ait fini", Some(Action::Retry)),
        (&["si obs est en direct"], "LiveSetup ne peut pas vérifier que tu n'es pas en direct : ferme OBS toi-même, puis réessaie", Some(Action::CloseObs)),
        (&["obs enregistre"], "OBS enregistre en ce moment : arrête l'enregistrement, puis réessaie", Some(Action::CloseObs)),
        (&["ne s'est pas fermé", "stream/enregistrement en cours"], "OBS n'a pas pu se fermer : un live ou un enregistrement est peut-être en cours", Some(Action::CloseObs)),
        (&["obs est en direct", "tu es en direct"], "Tu es en direct : arrête le live dans OBS avant de changer la configuration", None),
        (&["profil créé par livesetup"], "OBS n'est pas ouvert sur la configuration LiveSetup : rien n'a été envoyé, pour ne pas toucher à tes propres réglages", Some(Action::Retry)),
        (&["injoignable", "websocket", "connexion refusée", "connection refused"], "OBS ne répond pas encore : ouvre-le puis réessaie", Some(Action::Retry)),
        (&["clé de stream", "clé twitch", "clé tiktok", "clé invalide"], "La clé de stream semble incorrecte", None),
        // 112 = ERROR_DISK_FULL.
        (&["espace disque", "espace insuffisant", "disk full", "not enough space", "os error 112"], "Plus assez de place sur le disque", Some(Action::FreeDisk)),
        (&["verrouillé", "utilisé par un autre processus", "used by another process", "os error 32", "os error 33"], "Un fichier d'OBS est utilisé par un autre programme (antivirus, sauvegarde…) : attends un instant, puis réessaie", Some(Action::Retry)),
        (&["accès refusé", "access is denied", "permission", "os error 5)"], "Windows a refusé l'accès à un fichier d'OBS", Some(Action::Retry)),
        (&["introuvable", "not found"], "Un élément nécessaire est introuvable sur ce PC", Some(Action::Retry)),
    ];
    for (needles, msg, act) in table {
        if needles.iter().any(|n| e.contains(n)) {
            return (msg.to_string(), *act);
        }
    }
    ("Quelque chose s'est mal passé. Ta configuration d'avant est sauvegardée : tu peux la remettre avec « Aide », puis « Revenir en arrière ».".into(), Some(Action::Retry))
}

/// Contrôle rapide du format des clés saisies (aucun appel réseau, jamais journalisé).
pub fn check_twitch_key(key: &str) -> Result<(), &'static str> {
    let k = key.trim();
    if k.is_empty() {
        return Err("Colle ta clé de stream Twitch.");
    }
    if k.chars().any(char::is_whitespace) || k.len() < 20 || k.len() > 120 {
        return Err("Cette clé ne ressemble pas à une clé Twitch (elle commence en général par « live_ »).");
    }
    Ok(())
}

/// TikTok LIVE Producer fournit une URL de serveur (rtmp/rtmps) **et** une clé, toutes deux
/// propres à la session de live (VERIFY(TikTok) : durée de validité selon le compte).
pub fn check_tiktok(server: &str, key: &str) -> Result<(), &'static str> {
    let s = server.trim();
    if !(s.starts_with("rtmp://") || s.starts_with("rtmps://")) || s.len() < 12 || s.chars().any(char::is_whitespace) {
        return Err("Colle l'« URL du serveur » donnée par TikTok (elle commence par rtmp:// ou rtmps://).");
    }
    let k = key.trim();
    if k.len() < 8 || k.len() > 512 || k.chars().any(char::is_whitespace) {
        return Err("Colle la « clé de stream » donnée par TikTok.");
    }
    Ok(())
}

/// Ce que l'utilisateur vient de copier dans TikTok LIVE Producer.
#[derive(Debug, Clone, PartialEq)]
pub enum TiktokCopy {
    Server(String),
    Key(String),
    Both(String, String),
}

/// Reconnaît une copie faite sur la page de TikTok. Volontairement strict : pendant l'attente,
/// l'utilisateur peut copier tout autre chose (un mot de passe, un message), qui doit être ignoré.
/// VERIFY(TikTok) : clés vues sous la forme « stream-… », souvent suivies de « ?expire=…&sign=… ».
pub fn recognize_tiktok(text: &str) -> Option<TiktokCopy> {
    let t = text.trim();
    if t.is_empty() || t.len() > 1024 || t.chars().any(char::is_whitespace) {
        return None;
    }
    let is_key = |k: &str| {
        let shape = k.strip_prefix("stream-").is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric())) || (k.contains("expire=") && k.contains("sign="));
        shape && !k.contains("://") && k.is_ascii() && (8..=512).contains(&k.len())
    };
    if t.starts_with("rtmp://") || t.starts_with("rtmps://") {
        // Adresse complète : la clé suit le dernier « / » du chemin (jamais ceux de ses paramètres).
        let path = t.split('?').next().unwrap_or(t);
        let cut = path.rfind('/').map_or(0, |i| i + 1);
        let (server, key) = t.split_at(cut);
        if is_key(key) && check_tiktok(server, key).is_ok() {
            return Some(TiktokCopy::Both(server.into(), key.into()));
        }
        return (t.len() >= 12).then(|| TiktokCopy::Server(t.into()));
    }
    is_key(t).then(|| TiktokCopy::Key(t.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tiktok_copy_is_recognised_and_everything_else_ignored() {
        let (s, k) = ("rtmps://push.example.invalid/game/", "stream-1234567890?expire=1799999999&sign=abc/def");
        assert_eq!(recognize_tiktok(&format!(" {s}\n")), Some(TiktokCopy::Server(s.into())));
        assert_eq!(recognize_tiktok(k), Some(TiktokCopy::Key(k.into())));
        assert_eq!(recognize_tiktok(&format!("{s}{k}")), Some(TiktokCopy::Both(s.into(), k.into())));
        assert_eq!(recognize_tiktok("rtmp://push.example.invalid/live"), Some(TiktokCopy::Server("rtmp://push.example.invalid/live".into())));
        for other in ["", "MotDePasse!2026", "live_123456_abcdefghijklmnop", "stream- hier soir", "stream-", "https://www.tiktok.com/live", "moi@exemple.fr", "https://x.invalid/?expire=1&sign=2"] {
            assert_eq!(recognize_tiktok(other), None, "{other}");
        }
    }

    fn good() -> Facts {
        Facts { hw_encoder: true, nvenc: true, vram_total_mb: Some(8192), vram_free_mb: Some(4000), upload_kbps: Some(40_000), horizontal_kbps: 6160, vertical_kbps: 6160, vertical_plugin: true, obs_version: Some((33, 0, 3)), ..Default::default() }
    }

    #[test]
    fn single_destinations_map_to_their_state() {
        let r = resolve(Destination::Twitch, &good());
        assert_eq!((r.state, r.effective, r.light), (FlowState::TwitchOnly, Destination::Twitch, Light::Green));
        assert_eq!(r.checklist.iter().map(|t| t.id).collect::<Vec<_>>(), ["twitch", "obs"]);
        assert_eq!(r.checklist[0].status, "todo");
        let r = resolve(Destination::Tiktok, &Facts { tiktok_key: true, ..good() });
        assert_eq!(r.state, FlowState::TiktokOnly);
        assert_eq!(r.checklist[0].label, "TikTok : clé enregistrée");
        assert_eq!(Destination::Tiktok.main_format(), "vertical");
    }

    #[test]
    fn simulcast_green_orange_red() {
        let r = resolve(Destination::Both, &good());
        assert_eq!((r.state, r.light), (FlowState::SimulcastGuided, Light::Green));
        assert!(r.safe_switches.is_empty());
        assert_eq!(r.upload_needed_kbps, 12_936);

        // Upload inconnu → orange, test proposé, mode sûr disponible.
        // Sans clé : TikTok LIVE Studio la remplace, installée ou à installer.
        for (studio_installed, status) in [(true, "ready"), (false, "todo")] {
            let r = resolve(Destination::Tiktok, &Facts { tiktok_studio: true, studio_installed, ..good() });
            let t = r.checklist.iter().find(|t| t.id == "tiktok").unwrap();
            assert!(t.status == status && t.label.contains("LIVE Studio") && t.action != Some(Action::ConnectTiktok));
        }
        let r = resolve(Destination::Both, &Facts { upload_kbps: None, ..good() });
        assert_eq!((r.state, r.light), (FlowState::SimulcastGuided, Light::Orange));
        assert!(r.checklist.iter().any(|t| t.id == "upload" && t.action == Some(Action::TestUpload)));
        assert_eq!(r.safe_switches, [Action::SwitchTwitchOnly, Action::SwitchTiktokOnly]);

        // Upload saturé → rouge → fallback_safe (Twitch seul préparé en attendant).
        let r = resolve(Destination::Both, &Facts { upload_kbps: Some(12_000), ..good() });
        assert_eq!((r.state, r.light, r.effective), (FlowState::FallbackSafe, Light::Red, Destination::Twitch));
        assert!(r.reasons[0].contains("trop juste"));

        // Pas d'encodeur matériel → rouge.
        assert_eq!(resolve(Destination::Both, &Facts { hw_encoder: false, nvenc: false, ..good() }).state, FlowState::FallbackSafe);
        // VRAM juste → orange ; quasi pleine → rouge.
        assert_eq!(resolve(Destination::Both, &Facts { vram_free_mb: Some(900), ..good() }).light, Light::Orange);
        assert_eq!(resolve(Destination::Both, &Facts { vram_free_mb: Some(300), ..good() }).light, Light::Red);
        // OBS trop ancien pour le plugin → rouge.
        assert_eq!(resolve(Destination::Both, &Facts { obs_version: Some((30, 2, 0)), ..good() }).light, Light::Red);
        // AMF/QSV : orange.
        assert_eq!(resolve(Destination::Both, &Facts { nvenc: false, ..good() }).light, Light::Orange);
    }

    #[test]
    fn simulcast_without_plugin_asks_guided_install() {
        let r = resolve(Destination::Both, &Facts { vertical_plugin: false, ..good() });
        let v = r.checklist.iter().find(|t| t.id == "vertical").unwrap();
        assert_eq!((v.status, v.action), ("todo", Some(Action::InstallVertical)));
    }

    #[test]
    fn humanize_never_leaks_jargon_in_title() {
        let jargon = ["mediamtx", "ffmpeg", "dpapi", "websocket", "1935", "9997", "4466", "cef", "pdh", "dxgi", "obs-browser"];
        let ids = ["obs.version", "obs.install", "obs.running", "obs.config", "obs.plugins", "obs.plugins.custom", "encoder", "encoder.cpu", "video.base", "video.output", "video.ratio", "video.canvas", "format.vertical", "video.fps", "audio.calibration", "audio.mic", "audio.monitoring", "video.webcam.saved", "video.webcam", "video.monitor", "overlays", "chat", "widgets", "names.profile", "names.collection", "disk", "websocket", "collection", "collection.canvas", "ms.upload", "ms.relay.local", "ms.dual", "ms.dual.feed", "ms.mode", "ms.targets", "ms.bin.mediamtx", "ms.bin.ffmpeg", "ms.restream", "ms.multirtmp", "ms.port.1935", "ms.port.9997", "ms.port.4466", "ms.vram", "dual.vram", "dual.nvenc", "dual.encoder", "dual.obs", "dual.cef", "totally.unknown"];
        for id in ids {
            for level in [Level::Ok, Level::Info, Level::Warn, Level::Fail] {
                let h = humanize(&Check { id: id.into(), level, message: "mediamtx.exe introuvable port 1935 DPAPI".into(), hint: Some("x".into()) });
                let t = h.title.to_lowercase();
                assert!(!jargon.iter().any(|j| t.contains(j)), "{id}/{level:?} → {}", h.title);
                assert!(h.detail.contains("mediamtx"), "le détail technique reste disponible");
                if level >= Level::Warn {
                    for good in [" suffisant", "prêt", "branché", "à jour", "ta connexion suit", "disponibles", "sont là"] {
                        assert!(!t.contains(good), "{id}/{level:?} présenté comme positif : {}", h.title);
                    }
                }
            }
        }
        let h = humanize(&Check { id: "ms.bin.mediamtx".into(), level: Level::Fail, message: "mediamtx.exe introuvable".into(), hint: None });
        assert_eq!(h.title, "Module de double-diffusion requis");
        assert_eq!(h.action_label, Some("Installer (guidé)"));
    }

    #[test]
    fn errors_and_keys() {
        assert_eq!(humanize_error("OBS ne s'est pas fermé (stream/enregistrement en cours ?)").1, Some(Action::CloseObs));
        assert!(humanize_error("bizarre").0.contains("Revenir en arrière"), "aucune promesse invérifiable");
        assert!(humanize_error("OBS enregistre : arrête l'enregistrement").0.contains("enregistre"));
        assert!(humanize_error("impossible de savoir si OBS est en direct").0.contains("ferme OBS toi-même"));
        assert!(humanize_error("E/S « C:\\x\\scenes » : (os error 32)").0.contains("autre programme"));
        assert!(!humanize_error("registre : HKEY_CURRENT_USER").0.contains("clé"), "« key » dans un chemin n'est pas une clé de stream");
        assert!(check_twitch_key("live_123456789_abcdefghijklmnopqrstu").is_ok());
        assert!(check_twitch_key("live 12").is_err());
        assert!(check_tiktok("rtmp://push.example.invalid/live/", "stream-abcdef123").is_ok());
        assert!(check_tiktok("https://x", "k").is_err());
    }
}
