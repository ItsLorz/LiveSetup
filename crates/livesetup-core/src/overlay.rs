//! Générateur d'overlays locaux (HTML/CSS/SVG, 100 % hors-ligne).
//!
//! Templates : `templates/overlays/_base/` (structure HTML commune, `base.css`, `livesetup.js`)
//! et `templates/overlays/<thème>/theme.css` (apparence). Tout est **embarqué dans le binaire**
//! (un seul .exe suffit) et surchargeable sur disque. Moteur volontairement minimal :
//! - `{{var}}` : valeur **échappée HTML** ;
//! - `{{{var}}}` : fragment HTML de confiance généré par LiveSetup (ex. pastilles réseaux).
//!
//! Sécurité : toute donnée utilisateur est validée (couleurs `#RRGGBB`, police alphanumérique)
//! puis échappée — impossible d'injecter du CSS/JS dans les overlays via le pseudo.

use crate::error::{Error, IoCtx, Result};
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Éléments d'overlay. `chat` / `alerts` sont ajoutés à toutes les scènes et `backdrop` aux
/// scènes verticales par [`crate::layout::adapt`]. `just_chatting` : décor de la scène Just
/// Chatting, sous la capture d'écran et la caméra.
/// Barre d'objectif seule (scènes de jeu et Just Chatting) : ajoutée par [`crate::layout::add_goal`]
/// quel que soit le look, jamais écrite dans un style.
pub const GOAL: &str = "goal";

/// Toutes les pages d'overlay : [`ELEMENTS`], plus la barre d'objectif.
pub fn all_elements() -> Vec<String> {
    ELEMENTS.iter().copied().chain([GOAL]).map(String::from).collect()
}

pub const ELEMENTS: &[&str] = &["webcam_frame", "starting_soon", "brb", "ending", "info_bar", "chat", "alerts", "backdrop", "just_chatting"];

/// Seuls scripts autorisés à joindre Internet : le client IRC Twitch (lecture seule) et les
/// emotes de son CDN. Tout le reste des overlays est strictement local.
pub const NETWORK_SCRIPTS: &[&str] = &["twitch.js", "chat.js", "alerts.js"];

/// Structure commune à tous les thèmes.
const BASE: &[(&str, &str)] = &[
    ("base.css", include_str!("../../../templates/overlays/_base/base.css")),
    ("livesetup.js", include_str!("../../../templates/overlays/_base/livesetup.js")),
    ("webcam_frame.html", include_str!("../../../templates/overlays/_base/webcam_frame.html")),
    ("starting_soon.html", include_str!("../../../templates/overlays/_base/starting_soon.html")),
    ("brb.html", include_str!("../../../templates/overlays/_base/brb.html")),
    ("ending.html", include_str!("../../../templates/overlays/_base/ending.html")),
    ("info_bar.html", include_str!("../../../templates/overlays/_base/info_bar.html")),
    ("chat.html", include_str!("../../../templates/overlays/_base/chat.html")),
    ("alerts.html", include_str!("../../../templates/overlays/_base/alerts.html")),
    ("backdrop.html", include_str!("../../../templates/overlays/_base/backdrop.html")),
    ("just_chatting.html", include_str!("../../../templates/overlays/_base/just_chatting.html")),
    ("twitch.js", include_str!("../../../templates/overlays/_base/twitch.js")),
    ("chat.js", include_str!("../../../templates/overlays/_base/chat.js")),
    ("alerts.js", include_str!("../../../templates/overlays/_base/alerts.js")),
    ("overlay-api.js", include_str!("../../../templates/overlays/_base/overlay-api.js")),
    // Barre d'objectif : la page n'est rendue que si elle est demandée.
    ("goal.html", include_str!("../../../templates/overlays/_base/goal.html")),
    ("goal.js", include_str!("../../../templates/overlays/_base/goal.js")),
    ("theme.js", include_str!("../../../templates/overlays/_base/theme.js")),
];

/// Couleurs prêtes à l'emploi d'un look.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct Palette {
    pub name: &'static str,
    /// accent, accent2, fond
    pub colors: [&'static str; 3],
}

const fn palette(name: &'static str, accent: &'static str, accent2: &'static str, bg: &'static str) -> Palette {
    Palette { name, colors: [accent, accent2, bg] }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ThemeInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Couleurs suggérées ; la première est celle de l'aperçu. Au moins une.
    pub palettes: &'static [Palette],
    /// Textes suggérés : titre puis texte sous le titre des écrans Starting Soon, Pause et Fin.
    pub texts: [&'static str; 6],
    /// Titres coupés en lignes par « / ».
    pub deluxe: bool,
    /// Alertes en blocs avec effets au choix ([`ALERT_FX`]).
    pub alert_fx: bool,
    /// Transition du look : identifiant du dessin ([`crate::transition::KINDS`]).
    pub transition: &'static str,
    /// Nom affiché dans l'interface.
    pub transition_name: &'static str,
    /// Placement anti-occlusion des scènes de jeu en 16:9 ([`crate::layout::HUD_ZONES`]).
    pub hud_safe: bool,
}

const TEXTS_FR: [&str; 6] = [
    "Le live commence bientôt",
    "Installe-toi, prends à boire : on démarre très vite",
    "Petite pause, je reviens",
    "Reste dans le coin, le live reprend dans un instant",
    "Merci d'avoir regardé !",
    "À très vite pour le prochain live",
];

pub const THEMES: &[ThemeInfo] = &[
    ThemeInfo {
        id: "relax-deluxe",
        name: "Relax Deluxe",
        description: "Nuit bleutée et grande courbe lumineuse, titres en deux lignes, barre d'objectif, alertes en blocs façon CRT et transition de rubans néon entre les scènes. Créé par Lorzkr.",
        palettes: &[
            palette("Electric Cyan", "#1FC8FF", "#FFB545", "#080C14"),
            palette("Sunset Amber", "#FFB020", "#FF6B4A", "#0E0B10"),
            palette("Neon Berry", "#F0379B", "#8F7BFF", "#0F0915"),
            palette("Mint Pulse", "#2BE8A0", "#B8F34A", "#07110F"),
        ],
        // « / » : coupure entre les deux lignes du titre.
        texts: ["Le live / commence bientôt.", "", "Petite pause. / Je reviens vite.", "", "Merci d'avoir regardé. / C'était top !", ""],
        deluxe: true,
        alert_fx: true,
        transition: "ribbon",
        transition_name: "Neon Ribbon",
        hud_safe: false,
    },
    ThemeInfo {
        id: "holo-topo",
        name: "HOLO VIP",
        description: "Relief topographique balayé par une lumière iridescente, anneau de chrome liquide en 3D temps réel, grands titres contour et plein, blocs blancs biseautés et transition en vague de chrome entre les scènes. Créé par Lorzkr.",
        palettes: &[palette("Holo", "#8B5CFF", "#22D3FF", "#070709")],
        texts: TEXTS_FR,
        deluxe: false,
        alert_fx: false,
        transition: "holo",
        transition_name: "Holo Wave",
        hud_safe: false,
    },
    ThemeInfo {
        id: "black-white",
        name: "Black and White",
        description: "Noir et blanc radical : encre arrachée au pinceau, titres larges à découpes, contours biseautés, alertes peintes et transition d'encre tranchée par une lame. En FPS, minimap, killfeed et munitions restent visibles. Créé par Lorzkr.",
        palettes: &[
            palette("Monochrome", "#FFFFFF", "#FFFFFF", "#050507"),
            palette("Rouge vif", "#FF2E43", "#FFFFFF", "#050507"),
            palette("Bleu glacé", "#4CC3FF", "#FFFFFF", "#050507"),
            palette("Jaune acide", "#E4FF2E", "#FFFFFF", "#050507"),
        ],
        // « / » : petite ligne, puis les deux grandes lignes du titre.
        texts: ["Le live / Commence / Bientôt", "", "Je reviens vite / Petite / Pause", "", "Merci à tous / Fin du / Live", ""],
        deluxe: true,
        alert_fx: false,
        transition: "ink",
        transition_name: "Ink Slash",
        hud_safe: true,
    },
    ThemeInfo {
        id: "team-ngp",
        name: "Team NGP",
        description: "Look esport officiel de la team NGP : coups de pinceau en diagonale, dégradé bleu, violet et rose toujours en mouvement, logo en relief, mascotte animée, alertes percutantes et transition où le logo s'écrase au centre. En FPS, minimap, killfeed et munitions restent visibles. Créé par Lorzkr.",
        palettes: &[
            palette("NGP", "#3B82F6", "#FF4FD8", "#0A0B12"),
            palette("Sparte", "#FF2E3E", "#FF9F1C", "#0E090B"),
            palette("Glace", "#22D3FF", "#5B6CFF", "#080C14"),
            palette("Venin", "#14D98B", "#B6F03C", "#070F0D"),
        ],
        // « / » : lignes du titre ; sur l'écran de fin, le texte après « / » annonce le prochain live.
        texts: ["Lancement / du live", "Bientôt en direct", "Petite / pause", "Je reviens vite", "Fin / du live", "Merci d'être passé / Active les notifications"],
        deluxe: true,
        alert_fx: false,
        transition: "ngp",
        transition_name: "NGP Brush Slash",
        hud_safe: true,
    },
    ThemeInfo {
        id: "girly",
        name: "Girly",
        description: "Overlay Officiel de agnesss28",
        palettes: &[
            palette("Bonbon", "#F06292", "#C084FC", "#231922"),
            palette("Lavande", "#A855F7", "#F472B6", "#1E1928"),
            palette("Pêche", "#FF8A65", "#F472B6", "#261A1A"),
            palette("Menthe", "#34C79A", "#F9A8D4", "#17221F"),
        ],
        // Pause : un titre « Je reviens » remplace le chaton endormi par le chaton dans son carton.
        texts: ["Lancement / du live", "Bientôt en direct", "Petite / pause", "Je reviens vite", "Fin / du live", "Merci d'être passé"],
        deluxe: true,
        alert_fx: false,
        transition: "paw",
        transition_name: "Paw Stamp & Bloom",
        hud_safe: true,
    },
];

/// Fichiers propres à chaque thème (embarqués). `theme.css` est obligatoire ; `theme.js`
/// remplace le point d'entrée vide de la base.
fn embedded_theme_files(id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match id {
        "relax-deluxe" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/relax-deluxe/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/relax-deluxe/theme.js")),
            // Alertes en blocs (Canvas 2D).
            ("alert-fx.js", include_str!("../../../templates/overlays/relax-deluxe/alert-fx.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/relax-deluxe/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/relax-deluxe/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/relax-deluxe/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/relax-deluxe/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/relax-deluxe/webcam_frame.html")),
            ("alerts.html", include_str!("../../../templates/overlays/relax-deluxe/alerts.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/relax-deluxe/backdrop.html")),
        ]),
        "holo-topo" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/holo-topo/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/holo-topo/theme.js")),
            // Relief en courbes de niveau (Canvas), anneau de chrome liquide (WebGL 2 sans bibliothèque).
            ("holo-topo.js", include_str!("../../../templates/overlays/holo-topo/holo-topo.js")),
            ("holo-form.js", include_str!("../../../templates/overlays/holo-topo/holo-form.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/holo-topo/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/holo-topo/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/holo-topo/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/holo-topo/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/holo-topo/webcam_frame.html")),
            ("info_bar.html", include_str!("../../../templates/overlays/holo-topo/info_bar.html")),
            ("alerts.html", include_str!("../../../templates/overlays/holo-topo/alerts.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/holo-topo/backdrop.html")),
        ]),
        "black-white" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/black-white/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/black-white/theme.js")),
            // Police dessinée pour LiveSetup (scripts/make-wide-font.mjs), encre calculée, alertes peintes.
            ("font.css", include_str!("../../../templates/overlays/black-white/font.css")),
            ("ink.js", include_str!("../../../templates/overlays/black-white/ink.js")),
            ("alert-brush.js", include_str!("../../../templates/overlays/black-white/alert-brush.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/black-white/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/black-white/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/black-white/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/black-white/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/black-white/webcam_frame.html")),
            ("info_bar.html", include_str!("../../../templates/overlays/black-white/info_bar.html")),
            ("alerts.html", include_str!("../../../templates/overlays/black-white/alerts.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/black-white/backdrop.html")),
        ]),
        "team-ngp" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/team-ngp/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/team-ngp/theme.js")),
            // Pinceaux calculés ; logo et mascotte intégrés au code, aucun fichier image à charger.
            ("ink.js", include_str!("../../../templates/overlays/team-ngp/ink.js")),
            ("ngp-art.js", include_str!("../../../templates/overlays/team-ngp/ngp-art.js")),
            ("mascot.js", include_str!("../../../templates/overlays/team-ngp/mascot.js")),
            ("neon.js", include_str!("../../../templates/overlays/team-ngp/neon.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/team-ngp/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/team-ngp/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/team-ngp/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/team-ngp/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/team-ngp/webcam_frame.html")),
            ("info_bar.html", include_str!("../../../templates/overlays/team-ngp/info_bar.html")),
            ("chat.html", include_str!("../../../templates/overlays/team-ngp/chat.html")),
            ("alerts.html", include_str!("../../../templates/overlays/team-ngp/alerts.html")),
            ("goal.html", include_str!("../../../templates/overlays/team-ngp/goal.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/team-ngp/backdrop.html")),
        ]),
        "girly" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/girly/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/girly/theme.js")),
            // Police ronde dessinée pour LiveSetup (scripts/make-bubble-font.mjs), formes en relief, chatons intégrés au code.
            ("font.css", include_str!("../../../templates/overlays/girly/font.css")),
            ("girly-art.js", include_str!("../../../templates/overlays/girly/girly-art.js")),
            ("cat-main.js", include_str!("../../../templates/overlays/girly/cat-main.js")),
            ("cat-live.js", include_str!("../../../templates/overlays/girly/cat-live.js")),
            ("cat-sleep.js", include_str!("../../../templates/overlays/girly/cat-sleep.js")),
            ("cat-cocoa.js", include_str!("../../../templates/overlays/girly/cat-cocoa.js")),
            ("cat-box.js", include_str!("../../../templates/overlays/girly/cat-box.js")),
            ("cat-star.js", include_str!("../../../templates/overlays/girly/cat-star.js")),
            ("cat-follow.js", include_str!("../../../templates/overlays/girly/cat-follow.js")),
            ("cat-sub.js", include_str!("../../../templates/overlays/girly/cat-sub.js")),
            ("cat-tip.js", include_str!("../../../templates/overlays/girly/cat-tip.js")),
            ("cat-bits.js", include_str!("../../../templates/overlays/girly/cat-bits.js")),
            ("cat-raid.js", include_str!("../../../templates/overlays/girly/cat-raid.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/girly/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/girly/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/girly/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/girly/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/girly/webcam_frame.html")),
            ("info_bar.html", include_str!("../../../templates/overlays/girly/info_bar.html")),
            ("chat.html", include_str!("../../../templates/overlays/girly/chat.html")),
            ("alerts.html", include_str!("../../../templates/overlays/girly/alerts.html")),
            ("goal.html", include_str!("../../../templates/overlays/girly/goal.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/girly/backdrop.html")),
        ]),
        _ => None,
    }
}

/// Anciens identifiants de thème → thème qui les remplace.
const RENAMED: &[(&str, &str)] = &[
    ("neon", "relax-deluxe"),
    ("studio", "relax-deluxe"),
    ("glass", "holo-topo"),
    ("liquid", "holo-topo"),
    ("eclipse", "holo-topo"),
    ("arena", "black-white"),
    ("tryhard", "black-white"),
];

/// Identifiant actuel d'un thème (alias des anciens noms compris), `None` si inconnu.
pub fn canonical_theme(id: &str) -> Option<&'static str> {
    let id = RENAMED.iter().find(|(old, _)| *old == id).map(|(_, new)| *new).unwrap_or(id);
    THEMES.iter().find(|t| t.id == id).map(|t| t.id)
}

/// Le look coupe-t-il ses titres par « / » ?
pub fn is_deluxe(id: &str) -> bool {
    THEMES.iter().any(|t| t.id == id && t.deluxe)
}

pub fn is_theme(id: &str) -> bool {
    canonical_theme(id).is_some()
}

/// Thème effectif : celui choisi par l'utilisateur s'il est valide, sinon celui du preset.
pub fn pick_theme(user: &str, preset: &str) -> &'static str {
    canonical_theme(user).or_else(|| canonical_theme(preset)).unwrap_or(THEMES[0].id)
}

pub fn theme_label(id: &str) -> &str {
    THEMES.iter().find(|t| t.id == id).map(|t| t.name).unwrap_or(id)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Social {
    /// twitch | youtube | kick | tiktok | x | instagram | discord | web
    pub network: String,
    pub handle: String,
}

/// Effets des alertes en blocs (looks `alert_fx`) : halo, franges rouge/bleue, écran cathodique, tranches VHS,
/// double fantôme. Combinables, dessinés par `alert-fx.js`.
pub const ALERT_FX: &[&str] = &["bloom", "split", "crt", "vhs", "ghost"];

/// Objectifs proposés dans l'interface.
pub const GOAL_CHOICES: &[&str] = &["followers", "subs"];
/// Objectif des pages 9:16 ([`Branding::for_format`]) : jamais choisi à la main ni enregistré.
const GOAL_TIKTOK: &str = "tiktok";

/// Barre d'objectif. Un seul réglage pour les deux plateformes, mais jamais le même nombre : les pages
/// 16:9 suivent Twitch, les pages 9:16 suivent TikTok (`tiktok_*`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Goal {
    pub enabled: bool,
    /// `followers` (vrai total Twitch une fois le compte lié) ou `subs` (comptés par les alertes, en
    /// plus de `current`).
    pub kind: String,
    pub label: String,
    /// Followers : dernier total lu chez Twitch, affiché en attendant le suivi en direct.
    pub current: u32,
    pub target: u32,
    /// Followers TikTok, saisis à la main : TikTok ne les donne pas sans application validée par lui.
    pub tiktok_current: u32,
    pub tiktok_target: u32,
}

impl Goal {
    /// Réglages d'une version précédente : l'objectif « Libre » n'existe plus, « abonnés » s'écrit « subs ».
    pub fn upgrade(&mut self) {
        if !GOAL_CHOICES.contains(&self.kind.as_str()) {
            self.kind = "followers".into();
            self.label = Goal::default().label;
        }
        if self.label.trim() == "Objectif abonnés" {
            self.label = "Objectif subs".into();
        }
    }
}

impl Default for Goal {
    fn default() -> Self {
        Goal { enabled: true, kind: "followers".into(), label: "Objectif followers".into(), current: 0, target: 100, tiktok_current: 0, tiktok_target: 100 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Branding {
    pub pseudo: String,
    pub accent: String,
    pub accent2: String,
    pub background: String,
    pub text: String,
    pub font: String,
    pub socials: Vec<Social>,
    pub starting_title: String,
    pub brb_title: String,
    pub ending_title: String,
    /// Textes affichés sous les titres des écrans plein cadre.
    pub starting_subtitle: String,
    pub brb_subtitle: String,
    pub ending_subtitle: String,
    /// Thème des overlays (`relax-deluxe`, `holo-topo`, `black-white`, `team-ngp`, `girly` ; anciens noms : [`RENAMED`]).
    pub theme: String,
    /// Compte à rebours de l'écran « Starting Soon » en minutes (0 = masqué).
    pub countdown_minutes: u32,
    /// Barre d'objectif.
    pub goal: Goal,
    /// Effets des alertes, parmi [`ALERT_FX`] (looks `alert_fx`).
    pub alert_fx: Vec<String>,
    /// Transition animée entre les scènes ([`crate::transition`]).
    pub transition: bool,
    /// Look Girly : chaton gamer « En direct » dans un coin du cadre webcam.
    pub cam_mascot: bool,
}

impl Default for Branding {
    fn default() -> Self {
        let t = &THEMES[0];
        let [accent, accent2, background] = t.palettes[0].colors.map(String::from);
        let [starting_title, starting_subtitle, brb_title, brb_subtitle, ending_title, ending_subtitle] = t.texts.map(String::from);
        Branding {
            pseudo: "MonPseudo".into(),
            accent,
            accent2,
            background,
            text: "#FFFFFF".into(),
            font: "Segoe UI".into(),
            socials: vec![],
            starting_title,
            brb_title,
            ending_title,
            starting_subtitle,
            brb_subtitle,
            ending_subtitle,
            theme: t.id.into(),
            countdown_minutes: 5,
            goal: Goal::default(),
            alert_fx: vec!["bloom".into(), "split".into()],
            transition: true,
            cam_mascot: true,
        }
    }
}

pub const NETWORKS: &[&str] = &["twitch", "youtube", "kick", "tiktok", "x", "instagram", "discord", "web"];

fn is_hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn rgb_triplet(hex: &str) -> String {
    let p = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0);
    format!("{}, {}, {}", p(1), p(3), p(5))
}

impl Branding {
    pub fn validate(&self) -> Vec<String> {
        let mut e = Vec::new();
        for (n, c) in [("accent", &self.accent), ("accent2", &self.accent2), ("background", &self.background), ("text", &self.text)] {
            if !is_hex_color(c) {
                e.push(format!("couleur {n} « {c} » : format #RRGGBB attendu"));
            }
        }
        if self.pseudo.trim().is_empty() || self.pseudo.chars().count() > 40 {
            e.push("pseudo : 1 à 40 caractères".into());
        }
        if self.font.is_empty() || self.font.len() > 48 || !self.font.chars().all(|c| c.is_ascii_alphanumeric() || c == ' ' || c == '-') {
            e.push("police : lettres, chiffres, espaces et tirets uniquement".into());
        }
        for s in &self.socials {
            if !NETWORKS.contains(&s.network.as_str()) {
                e.push(format!("réseau « {} » inconnu", s.network));
            }
            if s.handle.trim().is_empty() || s.handle.chars().count() > 60 {
                e.push(format!("identifiant {} : 1 à 60 caractères", s.network));
            }
        }
        for t in [&self.starting_title, &self.brb_title, &self.ending_title] {
            if t.chars().count() > 80 {
                e.push("titre trop long (80 max)".into());
            }
        }
        for t in [&self.starting_subtitle, &self.brb_subtitle, &self.ending_subtitle] {
            if t.chars().count() > 140 {
                e.push("texte sous le titre trop long (140 max)".into());
            }
        }
        if !is_theme(&self.theme) {
            e.push(format!("thème « {} » inconnu", self.theme));
        }
        if self.countdown_minutes > 120 {
            e.push("compte à rebours : 120 minutes maximum".into());
        }
        let g = &self.goal;
        if !GOAL_CHOICES.contains(&g.kind.as_str()) && g.kind != GOAL_TIKTOK {
            e.push(format!("objectif « {} » inconnu", g.kind));
        }
        if g.label.chars().count() > 40 {
            e.push("nom de l'objectif trop long (40 max)".into());
        }
        if [g.target, g.tiktok_target].iter().any(|t| !(1..=10_000_000).contains(t)) || g.current.max(g.tiktok_current) > 10_000_000 {
            e.push("objectif : un nombre entre 1 et 10 000 000".into());
        }
        if let Some(f) = self.alert_fx.iter().find(|f| !ALERT_FX.contains(&f.as_str())) {
            e.push(format!("effet d'alerte « {f} » inconnu"));
        }
        e
    }
}

impl Branding {
    /// Marque telle qu'elle doit être rendue pour ce format. 9:16 = TikTok : l'objectif y suit les
    /// followers TikTok, jamais ceux de Twitch.
    pub fn for_format(&self, format: crate::layout::Format) -> Branding {
        let mut b = self.clone();
        if format == crate::layout::Format::Vertical {
            let g = &mut b.goal;
            if g.kind != "followers" {
                g.label = Goal::default().label; // « Objectif subs » n'a pas de sens sur TikTok
            }
            (g.kind, g.current, g.target) = (GOAL_TIKTOK.into(), g.tiktok_current, g.tiktok_target);
        }
        b
    }

    /// Chaîne Twitch lue par le chat et les alertes : réseau « twitch » des réseaux renseignés,
    /// normalisé (`https://twitch.tv/Moi` ou `@Moi` → `moi`). `None` si absent ou invalide.
    pub fn twitch_channel(&self) -> Option<String> {
        let raw = self.socials.iter().find(|s| s.network == "twitch")?.handle.trim().to_ascii_lowercase();
        let h = raw.trim_end_matches('/').rsplit('/').next().unwrap_or_default().trim_start_matches('@');
        let valid = (2..=25).contains(&h.len()) && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        valid.then(|| h.to_string())
    }
}

pub fn escape_html(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// Logos des réseaux, en une couleur : celle du look. Ils ne servent qu'à désigner la page de
/// l'utilisateur ; les marques appartiennent à leurs propriétaires.
fn icon(network: &str) -> &'static str {
    match network {
        "twitch" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M5.36 1.5H22v13l-5 5h-4l-3 3H7v-3H2V6.14zM6 3.5v12h3v3l3-3h5l3-3v-9zM11 6.5h2v5h-2zM16 6.5h2v5h-2z"/></svg>"#,
        "youtube" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z"/></svg>"#,
        "kick" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M2 1h7.4v4.9H12V3.4h2.5V1H22v7.4h-2.5v2.4H17v2.4h2.5v2.4H22V23h-7.5v-2.4H12v-2.5H9.4V23H2z"/></svg>"#,
        "tiktok" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M12.525.02c1.31-.02 2.61-.01 3.91-.02.08 1.53.63 3.09 1.75 4.17 1.12 1.11 2.7 1.62 4.24 1.79v4.03c-1.44-.05-2.89-.35-4.2-.97-.57-.26-1.1-.59-1.62-.93-.01 2.92.01 5.84-.02 8.75-.08 1.4-.54 2.79-1.35 3.94-1.31 1.92-3.58 3.17-5.91 3.21-1.43.08-2.86-.31-4.08-1.03-2.02-1.19-3.44-3.37-3.65-5.71-.02-.5-.03-1-.01-1.49.18-1.9 1.12-3.72 2.58-4.96 1.66-1.44 3.98-2.13 6.15-1.72.02 1.48-.04 2.96-.04 4.44-.99-.32-2.15-.23-3.02.37-.63.41-1.11 1.04-1.36 1.75-.21.51-.15 1.07-.14 1.61.24 1.64 1.82 3.02 3.5 2.87 1.12-.01 2.19-.66 2.77-1.61.19-.33.4-.67.41-1.06.1-1.79.06-3.57.07-5.36.01-4.03-.01-8.05.02-12.07z"/></svg>"#,
        "x" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M18.901 1.153h3.68l-8.04 9.19L24 22.846h-7.406l-5.8-7.584-6.638 7.584H.474l8.6-9.83L0 1.154h7.594l5.243 6.932zM17.61 20.644h2.039L6.486 3.24H4.298z"/></svg>"#,
        "instagram" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M7 1h10a6 6 0 0 1 6 6v10a6 6 0 0 1-6 6H7a6 6 0 0 1-6-6V7a6 6 0 0 1 6-6zm0 2.2A3.8 3.8 0 0 0 3.2 7v10A3.8 3.8 0 0 0 7 20.8h10a3.8 3.8 0 0 0 3.8-3.8V7A3.8 3.8 0 0 0 17 3.2zM12 6.3a5.7 5.7 0 1 1 0 11.4 5.7 5.7 0 0 1 0-11.4zm0 2.2a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7zM18 4.6a1.4 1.4 0 1 1 0 2.8 1.4 1.4 0 0 1 0-2.8z"/></svg>"#,
        "discord" => r#"<svg viewBox="0 0 24 24"><path fill-rule="evenodd" d="M20.317 4.37a19.791 19.791 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.865-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028 14.09 14.09 0 0 0 1.226-1.994.076.076 0 0 0-.041-.106 13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128 10.2 10.2 0 0 0 .372-.292.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.03zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z"/></svg>"#,
        // globe : site web
        _ => r#"<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 0 0 20 10 10 0 0 0 0-20zm7.9 9h-3.5a15 15 0 0 0-1.6-6.4A8 8 0 0 1 19.9 11zM12 4.2c.9 1.3 2.1 3.7 2.4 6.8H9.6c.3-3.1 1.5-5.5 2.4-6.8zM9.2 4.6A15 15 0 0 0 7.6 11H4.1a8 8 0 0 1 5.1-6.4zM4.1 13h3.5a15 15 0 0 0 1.6 6.4A8 8 0 0 1 4.1 13zm7.9 6.8c-.9-1.3-2.1-3.7-2.4-6.8h4.8c-.3 3.1-1.5 5.5-2.4 6.8zm2.8-.4a15 15 0 0 0 1.6-6.4h3.5a8 8 0 0 1-5.1 6.4z"/></svg>"#,
    }
}

/// `https://www.twitch.tv/moi/?x=1` → `moi`. Une adresse collée devient l'identifiant attendu ;
/// site web et Discord gardent leur adresse, sans `https://`.
fn clean_handle(network: &str, raw: &str) -> String {
    let h = raw.trim();
    let bare = h.strip_prefix("https://").or_else(|| h.strip_prefix("http://")).unwrap_or(h).trim_end_matches('/');
    let hosts: &[&str] = match network {
        "twitch" => &["twitch.tv"],
        "youtube" => &["youtube.com"],
        "kick" => &["kick.com"],
        "tiktok" => &["tiktok.com"],
        "x" => &["x.com", "twitter.com"],
        "instagram" => &["instagram.com"],
        _ => return bare.to_string(),
    };
    let Some((host, path)) = bare.split_once('/') else { return h.trim_start_matches('@').to_string() };
    let host = host.to_ascii_lowercase();
    if !hosts.iter().any(|x| host == *x || host.ends_with(&format!(".{x}"))) {
        return h.trim_start_matches('@').to_string();
    }
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let first = parts.next().unwrap_or_default();
    // youtube.com/c/Nom, youtube.com/user/Nom
    let id = if network == "youtube" && matches!(first, "c" | "user") { parts.next().unwrap_or(first) } else { first };
    id.trim_start_matches('@').to_string()
}

fn socials_html(b: &Branding) -> String {
    b.socials
        .iter()
        .map(|s| {
            let h = clean_handle(&s.network, &s.handle);
            let label = match s.network.as_str() {
                "twitch" => format!("twitch.tv/{h}"),
                "youtube" => format!("youtube.com/@{h}"),
                "kick" => format!("kick.com/{h}"),
                "tiktok" => format!("@{h} (TikTok)"),
                "x" => format!("@{h} (X)"),
                "instagram" => format!("@{h} (Instagram)"),
                "discord" => format!("Discord : {h}"),
                _ => h.clone(),
            };
            // data-* : lus par overlay-api.js (LiveSetupOverlay.config.socials).
            format!(
                r#"<span class="social" data-network="{}" data-handle="{}">{}<span>{}</span></span>"#,
                escape_html(&s.network),
                escape_html(&h),
                icon(&s.network),
                escape_html(&label)
            )
        })
        .collect()
}

/// Compteur propre à cet objectif, subs ou TikTok (clé du stockage local d'OBS, complétée par le dossier
/// de la page) : changer l'objectif repart de la nouvelle valeur saisie.
fn goal_key(b: &Branding) -> String {
    let g = &b.goal;
    if g.enabled && g.kind != "followers" {
        format!("livesetup.{}.{}.{}:", g.kind, g.current, g.target)
    } else {
        String::new()
    }
}

/// Barre d'objectif (lue et mise à jour par `goal.js`), vide si elle est désactivée.
fn goal_html(b: &Branding) -> String {
    if !b.goal.enabled {
        return String::new();
    }
    let g = &b.goal;
    let label = escape_html(if g.label.trim().is_empty() { "Objectif" } else { g.label.trim() });
    format!(
        r#"<div class="goal" data-goal="{}" data-kind="{}" data-title="{label}" data-now="{now}" data-max="{max}"><span class="goal-t">{label}</span><span class="goal-n"><span class="goal-now">{now}</span> / <b class="goal-max">{max}</b></span><div class="goal-b"><i></i></div></div>"#,
        escape_html(&goal_key(b)),
        escape_html(&g.kind),
        now = g.current,
        max = g.target
    )
}

/// Remplace `{{{var}}}` (brut) puis `{{var}}` (échappé). Erreur si une variable est inconnue :
/// un template cassé ne doit jamais produire un overlay silencieusement faux.
pub fn render(template: &str, vars: &BTreeMap<&str, String>, raw: &BTreeMap<&str, String>) -> Result<String> {
    let mut out = String::with_capacity(template.len() + 256);
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let (open, close, is_raw) = if after.starts_with("{{{") { ("{{{", "}}}", true) } else { ("{{", "}}", false) };
        let body = &after[open.len()..];
        let end = body.find(close).ok_or_else(|| Error::Other("template : accolades non fermées".into()))?;
        let key = body[..end].trim();
        let val = if is_raw { raw.get(key) } else { vars.get(key).map(|v| v as &String) };
        match (val, is_raw) {
            (Some(v), true) => out.push_str(v),
            (Some(v), false) => out.push_str(&escape_html(v)),
            (None, _) => return Err(Error::Other(format!("template : variable inconnue « {key} »"))),
        }
        rest = &body[end + close.len()..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Politique de sécurité des pages d'overlay : elles ne joignent que leurs propres fichiers, le chat
/// Twitch (lecture seule) avec ses emotes, et le bus local de LiveSetup. Même si une page était
/// modifiée ou trompée, elle ne pourrait rien envoyer ailleurs.
/// `http://absolute` : origine qu'obs-browser donne aux fichiers locaux ; `http://overlay.localhost` :
/// aperçu dans LiveSetup (iframe isolée, où `'self'` ne correspond à rien).
pub const PAGE_CSP: &str = "default-src 'none'; \
script-src 'self' 'unsafe-inline' file: http://absolute http://overlay.localhost; \
style-src 'self' 'unsafe-inline' file: http://absolute http://overlay.localhost; \
font-src 'self' data: file: http://absolute http://overlay.localhost; \
img-src 'self' data: blob: file: http://absolute http://overlay.localhost https://static-cdn.jtvnw.net; \
media-src 'self' file: http://absolute http://overlay.localhost; \
connect-src 'self' data: blob: file: http://absolute http://overlay.localhost ws://127.0.0.1:4466 wss://irc-ws.chat.twitch.tv; \
base-uri 'none'; form-action 'none'";

fn with_csp(page: String) -> String {
    const CHARSET: &str = "<meta charset=\"utf-8\">";
    page.replacen(CHARSET, &format!("{CHARSET}\n<meta http-equiv=\"Content-Security-Policy\" content=\"{PAGE_CSP}\">"), 1)
}

fn read_dir_files(dir: &Path) -> Result<Vec<(String, String)>> {
    let mut files = Vec::new();
    for e in fs::read_dir(dir).ctx(dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if [".html", ".css", ".js", ".svg"].iter().any(|x| name.ends_with(x)) {
            files.push((name, fs::read_to_string(e.path()).ctx(e.path())?));
        }
    }
    Ok(files)
}

/// Fichiers du thème = base commune + fichiers du thème (qui peuvent surcharger la base).
/// Source : disque (`<assets>/templates/overlays/…`) si présent, sinon version embarquée.
pub fn theme_files(theme: &str, assets: Option<&Path>) -> Result<Vec<(String, String)>> {
    let root = assets.map(|a| a.join("templates").join("overlays"));
    let mut files: BTreeMap<String, String> = match root.as_ref().map(|r| r.join("_base")).filter(|d| d.is_dir()) {
        Some(d) => read_dir_files(&d)?.into_iter().collect(),
        None => BASE.iter().map(|(n, s)| (n.to_string(), s.to_string())).collect(),
    };
    let theme = canonical_theme(theme).ok_or_else(|| Error::NotFound(format!("thème d'overlay « {theme} »")))?;
    match root.as_ref().map(|r| r.join(theme)).filter(|d| d.is_dir()) {
        Some(d) => files.extend(read_dir_files(&d)?),
        None => files.extend(embedded_theme_files(theme).unwrap_or_default().iter().map(|(n, s)| (n.to_string(), s.to_string()))),
    }
    if !files.contains_key("theme.css") {
        return Err(Error::NotFound(format!("{theme}/theme.css")));
    }
    Ok(files.into_iter().collect())
}

/// Le chat ou les alertes générés dans `dir` viennent-ils d'une autre version de LiveSetup ?
/// Dossier absent : `false` (rien d'installé).
pub fn scripts_outdated(dir: &Path) -> bool {
    dir.is_dir()
        && BASE.iter().filter(|(n, _)| NETWORK_SCRIPTS.contains(n) || *n == "overlay-api.js").any(|(n, s)| fs::read_to_string(dir.join(n)).map(|t| t != *s).unwrap_or(true))
}

/// Rend en mémoire le thème pour les `elements` demandés → (nom de fichier, contenu).
pub fn render_set(theme: &str, elements: &[String], b: &Branding, assets: Option<&Path>) -> Result<Vec<(String, String)>> {
    let theme = canonical_theme(theme).unwrap_or(theme);
    let errs = b.validate();
    if !errs.is_empty() {
        return Err(Error::Config(errs.join(" ; ")));
    }
    let files = theme_files(theme, assets)?;
    let socials = socials_html(b);
    let mut out = Vec::new();
    for (name, tpl) in &files {
        let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
        let is_element = ELEMENTS.contains(&stem) || name == "goal.html";
        if is_element && !elements.iter().any(|e| e == stem) {
            continue;
        }
        // Le JS n'est pas un template (ses accolades sont du code) : copié tel quel.
        if name.ends_with(".js") {
            out.push((name.clone(), tpl.clone()));
            continue;
        }
        let (kicker, title, subtitle) = match stem {
            "starting_soon" => ("Avant le live", b.starting_title.as_str(), b.starting_subtitle.as_str()),
            "brb" => ("Pause", b.brb_title.as_str(), b.brb_subtitle.as_str()),
            "ending" => ("Fin du live", b.ending_title.as_str(), b.ending_subtitle.as_str()),
            _ => ("", "", ""),
        };
        // « / » coupe un titre en deux lignes (looks `deluxe`) ; ailleurs, une simple espace.
        let title = if is_deluxe(theme) { title.to_string() } else { title.replace(" / ", " ") };
        let vars: BTreeMap<&str, String> = [
            ("pseudo", b.pseudo.clone()),
            ("accent", b.accent.clone()),
            ("accent2", b.accent2.clone()),
            ("bg", b.background.clone()),
            ("text", b.text.clone()),
            ("font", b.font.clone()),
            ("accent_rgb", rgb_triplet(&b.accent)),
            ("accent2_rgb", rgb_triplet(&b.accent2)),
            ("bg_rgb", rgb_triplet(&b.background)),
            ("kicker", kicker.to_string()),
            ("title", title),
            ("subtitle", subtitle.to_string()),
            ("countdown", b.countdown_minutes.to_string()),
            ("theme", theme_label(theme).to_string()),
            ("twitch", b.twitch_channel().unwrap_or_default()),
            ("alert_fx", b.alert_fx.join(" ")),
            ("mascot", if b.cam_mascot { "1" } else { "" }.to_string()),
            ("goal_key", if b.goal.kind == "subs" { goal_key(b) } else { String::new() }),
        ]
        .into_iter()
        .collect();
        let raw: BTreeMap<&str, String> = [("socials", socials.clone()), ("goal", goal_html(b))].into_iter().collect();
        let page = render(tpl, &vars, &raw).map_err(|e| Error::Other(format!("{theme}/{name} : {e}")))?;
        out.push((name.clone(), if name.ends_with(".html") { with_csp(page) } else { page }));
    }
    for el in elements {
        if !out.iter().any(|(n, _)| n == &format!("{el}.html")) {
            return Err(Error::NotFound(format!("template {theme}/{el}.html")));
        }
    }
    Ok(out)
}

/// Boucles vidéo de l'utilisateur, posées dans le dossier des overlays : elles remplacent l'anneau
/// 3D du look HOLO VIP (`holo-topo/theme.js`) et survivent à chaque nouvelle génération.
pub const LOOP_FILES: &[&str] = &["holo-loop.webm", "holo-loop.mp4"];

/// Écrit un jeu d'overlays rendu dans `dest` de façon atomique : dossier de staging voisin,
/// puis échange (l'ancien dossier est supprimé seulement après le renommage réussi).
/// Retourne élément → chemin absolu du HTML.
pub fn write_set(dest: &Path, files: &[(String, String)]) -> Result<BTreeMap<String, PathBuf>> {
    write_set_with(dest, files, &[])
}

/// Comme [`write_set`], avec les images de masque de la caméra ([`crate::camframe`]).
pub fn write_set_with(dest: &Path, files: &[(String, String)], masks: &[(String, Vec<u8>)]) -> Result<BTreeMap<String, PathBuf>> {
    util::write_dir_atomic_with(dest, files, masks, LOOP_FILES)?;
    Ok(file_map(dest, files))
}

pub fn file_map(dest: &Path, files: &[(String, String)]) -> BTreeMap<String, PathBuf> {
    files
        .iter()
        .filter_map(|(n, _)| n.strip_suffix(".html").map(|stem| (stem.to_string(), dest.join(n))))
        .collect()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn all() -> Vec<String> {
        ELEMENTS.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn renders_all_elements_without_leftover_placeholders() {
        let mut b = Branding::default();
        b.socials = vec![Social { network: "twitch".into(), handle: "moi".into() }, Social { network: "x".into(), handle: "@moi".into() }];
        for t in THEMES {
            b.theme = t.id.into();
            let files = render_set(t.id, &all(), &b, None).unwrap();
            // base.css + theme.css + 7 scripts communs + 9 éléments HTML (+ alertes de Relax Deluxe,
            // relief et anneau de HOLO VIP, police, encre et alertes de Black and White,
            // encre, logo, mascotte et néons de Team NGP, ou police, formes et onze chatons de Girly)
            let expected = 18 + match t.id { "relax-deluxe" => 1, "holo-topo" => 2, "team-ngp" => 4, "girly" => 13, _ => 3 };
            assert_eq!(files.len(), expected, "{}", t.id);
            for (n, c) in &files {
                assert!(!c.contains("{{"), "{}/{n} contient un placeholder", t.id);
                if n.ends_with(".html") {
                    let csp = c.find(PAGE_CSP).unwrap_or_else(|| panic!("{}/{n} : politique de sécurité absente", t.id));
                    assert!(c.find("<script").is_none_or(|s| csp < s) && c.find("<link").is_none_or(|s| csp < s), "{}/{n} : politique après une ressource", t.id);
                }
                let c = c.replace(PAGE_CSP, "");
                if !NETWORK_SCRIPTS.contains(&n.as_str()) {
                    assert!(!c.contains("http://") && !c.contains("https://") && !c.contains("wss://"), "{}/{n} : aucune ressource distante", t.id);
                }
            }
            let chat = &files.iter().find(|(n, _)| n == "chat.html").unwrap().1;
            assert!(chat.contains(r#"data-twitch="moi""#), "chaîne Twitch transmise au chat");
            let subs = &files.iter().find(|(n, _)| n == "brb.html").unwrap().1;
            assert!(subs.contains(if t.deluxe { "Petite pause. / Je reviens vite." } else { "Petite pause. Je reviens vite." }));
            let start = &files.iter().find(|(n, _)| n == "starting_soon.html").unwrap().1;
            assert!(start.contains("twitch.tv/moi") && start.contains("MonPseudo"));
            assert!(start.contains(r#"data-countdown="5""#));
            let css = &files.iter().find(|(n, _)| n == "base.css").unwrap().1;
            assert!(css.contains("--accent-rgb: 31, 200, 255;"));
            let js = &files.iter().find(|(n, _)| n == "livesetup.js").unwrap().1;
            assert!(js.contains("setInterval"), "JS copié sans templating");
        }
    }

    #[test]
    fn unknown_theme_is_rejected_and_pick_falls_back() {
        assert!(render_set("inexistant", &all(), &Branding::default(), None).is_err());
        assert_eq!(pick_theme("black-white", "relax-deluxe"), "black-white");
        for old in ["arena", "tryhard"] {
            assert_eq!(pick_theme(old, "relax-deluxe"), "black-white");
        }
        assert_eq!(pick_theme("", "relax-deluxe"), "relax-deluxe");
        // ancien nom → thème qui le remplace
        assert_eq!(pick_theme("neon", "black-white"), "relax-deluxe");
        assert_eq!(pick_theme("studio", "black-white"), "relax-deluxe", "3D Studio → Relax Deluxe");
        for old in ["glass", "liquid", "eclipse"] {
            assert_eq!(pick_theme(old, "black-white"), "holo-topo", "look retiré → son remplaçant");
        }
        assert!(render_set("neon", &["brb".into()], &Branding::default(), None).is_ok());
        // Un thème peut remplacer une page de base : HOLO VIP a son propre bandeau.
        let set = render_set("holo-topo", &["info_bar".into()], &Branding::default(), None).unwrap();
        let bar = &set.iter().find(|(n, _)| n == "info_bar.html").unwrap().1;
        assert!(bar.contains("ib-main") && bar.contains("overlay-api.js") && bar.contains("data-rotate"));
        assert_eq!(pick_theme("nope", "holo-topo"), "holo-topo");
    }

    #[test]
    fn user_input_is_escaped() {
        let mut b = Branding::default();
        b.pseudo = "<script>alert(1)</script>".into();
        let files = render_set("relax-deluxe", &["brb".into()], &b, None).unwrap();
        let brb = &files.iter().find(|(n, _)| n == "brb.html").unwrap().1;
        assert!(!brb.contains("<script>alert"));
        assert!(brb.contains("&lt;script&gt;"));
    }

    /// Après une mise à jour de LiveSetup, les overlays déjà dans OBS sont signalés comme anciens.
    #[test]
    fn old_overlays_are_detected_after_an_update() {
        let d = std::env::temp_dir().join(format!("ls-old-{}", util::short_id()));
        assert!(!scripts_outdated(&d), "rien d'installé");
        let el: Vec<String> = ["chat", "alerts"].iter().map(|s| s.to_string()).collect();
        write_set(&d, &render_set("black-white", &el, &Branding::default(), None).unwrap()).unwrap();
        assert!(!scripts_outdated(&d), "à jour");
        fs::write(d.join("chat.js"), "// v1.0.0").unwrap();
        assert!(scripts_outdated(&d));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn subtitles_are_editable_and_twitch_channel_normalized() {
        let mut b = Branding::default();
        b.brb_subtitle = "Je reviens après le café <3".into();
        let files = render_set("holo-topo", &["brb".into()], &b, None).unwrap();
        let brb = &files.iter().find(|(n, _)| n == "brb.html").unwrap().1;
        assert!(brb.contains("Je reviens après le café &lt;3"));
        b.brb_subtitle = "x".repeat(141);
        assert!(!b.validate().is_empty());

        let chan = |h: &str| Branding { socials: vec![Social { network: "twitch".into(), handle: h.into() }], ..Default::default() }.twitch_channel();
        assert_eq!(chan("https://www.twitch.tv/Lorzkr/").as_deref(), Some("lorzkr"));
        assert_eq!(chan("@Mon_Pseudo").as_deref(), Some("mon_pseudo"));
        assert_eq!(chan("pas valide!"), None);
        assert_eq!(Branding::default().twitch_channel(), None);
    }

    #[test]
    fn pasted_profile_urls_become_handles() {
        for (n, raw, want) in [
            ("twitch", "https://www.twitch.tv/Lorzkr/", "Lorzkr"),
            ("twitch", "@Lorzkr", "Lorzkr"),
            ("youtube", "https://youtube.com/@Lorzkr?si=abc", "Lorzkr"),
            ("youtube", "youtube.com/c/Lorzkr", "Lorzkr"),
            ("tiktok", "https://www.tiktok.com/@lorzkr", "lorzkr"),
            ("x", "https://twitter.com/lorzkr", "lorzkr"),
            ("web", "https://lorzkr.fr/", "lorzkr.fr"),
            ("discord", "https://discord.gg/abc", "discord.gg/abc"),
            ("x", " a\"<b ", "a\"<b"),
        ] {
            assert_eq!(clean_handle(n, raw), want, "{n} {raw}");
        }
    }

    #[test]
    fn invalid_colors_are_rejected() {
        let mut b = Branding::default();
        b.accent = "red;} body{display:none".into();
        assert!(render_set("relax-deluxe", &all(), &b, None).is_err());
    }

    #[test]
    fn write_set_swaps_atomically() {
        let root = std::env::temp_dir().join(format!("ls-ov-{}", util::short_id()));
        let dest = root.join("fps");
        let files = render_set("relax-deluxe", &all(), &Branding::default(), None).unwrap();
        let map = write_set(&dest, &files).unwrap();
        assert!(map["starting_soon"].exists());
        let map2 = write_set(&dest, &files[..2]).unwrap(); // regénération partielle
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 2);
        assert_eq!(map2.len(), 1);
        // La boucle vidéo posée par l'utilisateur reste ; tout autre fichier étranger est remplacé.
        fs::write(dest.join("holo-loop.webm"), b"video").unwrap();
        fs::write(dest.join("autre.txt"), b"x").unwrap();
        write_set(&dest, &files[..2]).unwrap();
        assert_eq!(fs::read(dest.join("holo-loop.webm")).unwrap(), b"video");
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 3);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1, "pas de staging/old résiduel");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn socials_carry_escaped_data_attributes_for_the_overlay_contract() {
        let mut b = Branding::default();
        b.socials = vec![Social { network: "x".into(), handle: " a\"<b ".into() }];
        let h = socials_html(&b);
        assert!(h.contains(r#"data-network="x""#), "{h}");
        assert!(h.contains(r#"data-handle="a&quot;&lt;b""#), "{h}");
        // HOLO VIP : écrans plein cadre propres au thème, mêmes crochets que la base.
        let files = render_set("holo-topo", &all(), &b, None).unwrap();
        let get = |n: &str| files.iter().find(|(f, _)| f == n).map(|(_, c)| c.clone()).unwrap();
        assert!(get("starting_soon.html").contains("data-holo") && get("starting_soon.html").contains("data-countdown=\"5\""));
        assert!(get("brb.html").contains("data-countup"));
        assert!(get("ending.html").contains("class=\"signature\""));
    }

    /// Barre d'objectif dans tous les looks ; effets d'alerte avec Relax Deluxe seulement.
    /// Girly : tout en français, et le chaton du cadre webcam suit son réglage.
    #[test]
    fn girly_is_french_and_its_webcam_kitten_is_optional() {
        let mut b = Branding::default();
        let page = |b: &Branding, n: &str| render_set("girly", &all_elements(), b, None).unwrap().into_iter().find(|(f, _)| f == n).unwrap().1;
        for (n, text) in [("chat.html", "Chat en direct"), ("just_chatting.html", "On papote"), ("info_bar.html", "En direct"), ("theme.js", "Derniers événements"), ("theme.js", "Nouveau don"), ("theme.js", "Raid en approche")] {
            assert!(page(&b, n).contains(text), "{n} : « {text} » absent");
        }
        for n in ["starting_soon.html", "brb.html", "ending.html", "just_chatting.html", "chat.html", "alerts.html"] {
            let p = page(&b, n).to_lowercase();
            assert!(!["starting soon", "be right back", "just chatting", "thanks", "live chat"].iter().any(|w| p.contains(w)), "{n} : texte anglais");
        }
        assert!(page(&b, "webcam_frame.html").contains(r#"data-mascot="1""#));
        b.cam_mascot = false;
        assert!(page(&b, "webcam_frame.html").contains(r#"data-mascot="""#));
    }

    #[test]
    fn goal_and_alert_effects_follow_the_look() {
        let mut b = Branding::default();
        b.goal = Goal { enabled: true, kind: "subs".into(), label: "Objectif <subs>".into(), current: 12, target: 50, ..Goal::default() };
        b.alert_fx = vec!["crt".into(), "vhs".into()];
        let page = |b: &Branding, t: &str, n: &str| render_set(t, &all_elements(), b, None).unwrap().into_iter().find(|(f, _)| f == n).map(|(_, c)| c);
        for t in THEMES {
            for n in ["goal.html", "starting_soon.html", "brb.html", "ending.html"] {
                let p = page(&b, t.id, n).unwrap();
                assert!(p.contains(r#"data-now="12" data-max="50""#) && p.contains("Objectif &lt;subs&gt;"), "{} {n}", t.id);
            }
            assert!(page(&b, t.id, "alerts.html").unwrap().contains(r#"data-goal-key="livesetup.subs.12.50:""#));
        }
        let al = page(&b, "relax-deluxe", "alerts.html").unwrap();
        assert!(al.contains(r#"data-fx="crt vhs""#) && al.contains(r#"data-goal-key="livesetup.subs.12.50:""#));
        // 9:16 : les followers TikTok, jamais le nombre ni l'objectif de Twitch.
        (b.goal.tiktok_current, b.goal.tiktok_target) = (340, 500);
        let v = b.for_format(crate::layout::Format::Vertical);
        assert_eq!(b.for_format(crate::layout::Format::Horizontal), b);
        for t in THEMES {
            let p = page(&v, t.id, "goal.html").unwrap();
            assert!(p.contains(r#"data-kind="tiktok""#) && p.contains(r#"data-now="340" data-max="500""#) && p.contains("Objectif followers") && !p.contains("subs"), "{}", t.id);
            assert!(page(&v, t.id, "alerts.html").unwrap().contains(r#"data-goal-key="""#), "{} : un sub Twitch ne compte pas sur TikTok", t.id);
        }
        // Réglages d'avant : « Libre » disparaît, « abonnés » s'écrit « subs ».
        let mut old = Goal { kind: "custom".into(), label: "Objectif du live".into(), current: 3, ..Goal::default() };
        old.upgrade();
        assert_eq!((old.kind.as_str(), old.label.as_str()), ("followers", "Objectif followers"));
        let mut old = Goal { kind: "subs".into(), label: "Objectif abonnés".into(), ..Goal::default() };
        old.upgrade();
        assert_eq!((old.kind.as_str(), old.label.as_str()), ("subs", "Objectif subs"));
        b.goal.enabled = false;
        assert!(!page(&b, "relax-deluxe", "brb.html").unwrap().contains("data-goal="));
        assert!(page(&b, "relax-deluxe", "alerts.html").unwrap().contains(r#"data-goal-key="""#));
        b.goal.target = 0;
        b.goal.kind = "likes".into();
        b.alert_fx.push("feu".into());
        assert_eq!(b.validate().len(), 3);
    }

    /// Configuration d'une version précédente (sans ces champs) : lue, avec les valeurs par défaut.
    #[test]
    fn older_branding_still_loads() {
        let b: Branding = toml::from_str("pseudo = \"Moi\"\ntheme = \"studio\"").unwrap();
        assert!(b.validate().is_empty() && b.goal == Goal::default() && b.transition);
        assert_eq!(canonical_theme(&b.theme), Some("relax-deluxe"));
    }
}
