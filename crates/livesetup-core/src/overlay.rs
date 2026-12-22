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
    ("theme.js", include_str!("../../../templates/overlays/_base/theme.js")),
];

/// Three.js r188 (MIT, templates/overlays/_vendor/THREE-LICENSE.txt), modules ES aplatis,
/// copiés uniquement pour les thèmes WebGL. Résolution de `three` : import map des pages.
const VENDOR_THREE: &[(&str, &str)] = &[
    ("three.module.js", include_str!("../../../templates/overlays/_vendor/three.module.js")),
    ("three.core.js", include_str!("../../../templates/overlays/_vendor/three.core.js")),
    ("three-room-environment.js", include_str!("../../../templates/overlays/_vendor/three-room-environment.js")),
    ("three-gltf-loader.js", include_str!("../../../templates/overlays/_vendor/three-gltf-loader.js")),
    ("three-buffer-geometry-utils.js", include_str!("../../../templates/overlays/_vendor/three-buffer-geometry-utils.js")),
    ("three-skeleton-utils.js", include_str!("../../../templates/overlays/_vendor/three-skeleton-utils.js")),
];

/// Fichiers tiers (bibliothèques) : non templatés, exemptés du contrôle « aucune URL » des tests.
pub fn is_vendor_file(name: &str) -> bool {
    VENDOR_THREE.iter().any(|(n, _)| *n == name)
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ThemeInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    /// Couleurs suggérées (accent, accent2, fond) pour un rendu fidèle à l'aperçu.
    pub palette: [&'static str; 3],
    /// Rendu Three.js (bibliothèque copiée avec le look), avec repli CSS sans WebGL.
    pub webgl: bool,
    /// Placement anti-occlusion des scènes de jeu en 16:9 ([`crate::layout::HUD_ZONES`]).
    pub hud_safe: bool,
    /// Toutes les sources Navigateur à 60 i/s (sinon 30 i/s pour ce qui reste affiché en jeu).
    pub smooth: bool,
}

pub const THEMES: &[ThemeInfo] = &[
    ThemeInfo {
        id: "studio",
        name: "3D Studio",
        description: "Plateau de rendu 3D temps réel : emblème en métal sculpté sur grille éditoriale, éclairage studio, cadre webcam biseauté.",
        palette: ["#4F7CFF", "#FF9F43", "#0A0C12"],
        webgl: true,
        hud_safe: false,
        smooth: false,
    },
    ThemeInfo {
        id: "eclipse",
        name: "Éclipse",
        description: "Une éclipse solaire en temps réel : la lune glisse vers le soleil pendant le compte à rebours et la totalité tombe pile à zéro. Couronne à ta couleur.",
        palette: ["#FF9A4D", "#7FA8FF", "#05060B"],
        webgl: false,
        hud_safe: false,
        smooth: true,
    },
    ThemeInfo {
        id: "tryhard",
        name: "FPS Tryhard",
        description: "Habillage e-sport : briefing, pause technique et récap, repères de calibrage, télémétrie réelle ; minimap, killfeed et munitions toujours visibles.",
        palette: ["#FF3B5C", "#38F2C4", "#07090D"],
        webgl: false,
        hud_safe: true,
        smooth: false,
    },
];

/// Fichiers propres à chaque thème (embarqués). `theme.css` est obligatoire ; `theme.js`
/// remplace le point d'entrée vide de la base.
fn embedded_theme_files(id: &str) -> Option<&'static [(&'static str, &'static str)]> {
    match id {
        "studio" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/studio/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/studio/theme.js")),
            ("studio-scene.js", include_str!("../../../templates/overlays/studio/studio-scene.js")),
            ("studio-assets.js", include_str!("../../../templates/overlays/studio/studio-assets.js")),
            // Écrans éditoriaux (plateau 3D), cadre webcam avec plaque d'angle et statut micro.
            ("starting_soon.html", include_str!("../../../templates/overlays/studio/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/studio/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/studio/ending.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/studio/webcam_frame.html")),
        ]),
        "eclipse" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/eclipse/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/eclipse/theme.js")),
            // Ciel WebGL 2 en un seul shader, sans bibliothèque.
            ("eclipse-sky.js", include_str!("../../../templates/overlays/eclipse/eclipse-sky.js")),
            ("starting_soon.html", include_str!("../../../templates/overlays/eclipse/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/eclipse/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/eclipse/ending.html")),
            ("just_chatting.html", include_str!("../../../templates/overlays/eclipse/just_chatting.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/eclipse/webcam_frame.html")),
            ("info_bar.html", include_str!("../../../templates/overlays/eclipse/info_bar.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/eclipse/backdrop.html")),
        ]),
        "tryhard" => Some(&[
            ("theme.css", include_str!("../../../templates/overlays/tryhard/theme.css")),
            ("theme.js", include_str!("../../../templates/overlays/tryhard/theme.js")),
            ("info_bar.html", include_str!("../../../templates/overlays/tryhard/info_bar.html")),
            // Match Briefing / Tech Pause / Post-Match, webcam compacte (statut micro), fond vertical.
            ("starting_soon.html", include_str!("../../../templates/overlays/tryhard/starting_soon.html")),
            ("brb.html", include_str!("../../../templates/overlays/tryhard/brb.html")),
            ("ending.html", include_str!("../../../templates/overlays/tryhard/ending.html")),
            ("webcam_frame.html", include_str!("../../../templates/overlays/tryhard/webcam_frame.html")),
            ("backdrop.html", include_str!("../../../templates/overlays/tryhard/backdrop.html")),
        ]),
        _ => None,
    }
}

/// Anciens identifiants de thème → thème qui les remplace.
const RENAMED: &[(&str, &str)] = &[("neon", "studio"), ("glass", "eclipse"), ("liquid", "eclipse"), ("arena", "tryhard")];

/// Identifiant actuel d'un thème (alias des anciens noms compris), `None` si inconnu.
pub fn canonical_theme(id: &str) -> Option<&'static str> {
    let id = RENAMED.iter().find(|(old, _)| *old == id).map(|(_, new)| *new).unwrap_or(id);
    THEMES.iter().find(|t| t.id == id).map(|t| t.id)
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
    /// Thème des overlays (`studio`, `eclipse`, `tryhard` ; anciens noms : `neon`, `glass`,
    /// `liquid`, `arena`).
    pub theme: String,
    /// Compte à rebours de l'écran « Starting Soon » en minutes (0 = masqué).
    pub countdown_minutes: u32,
}

impl Default for Branding {
    fn default() -> Self {
        Branding {
            pseudo: "MonPseudo".into(),
            accent: "#7C5CFF".into(),
            accent2: "#00E5FF".into(),
            background: "#0D0D14".into(),
            text: "#FFFFFF".into(),
            font: "Segoe UI".into(),
            socials: vec![],
            starting_title: "Le live commence bientôt".into(),
            brb_title: "Petite pause, je reviens".into(),
            ending_title: "Merci d'avoir regardé !".into(),
            starting_subtitle: "Installe-toi, prends à boire : on démarre très vite".into(),
            brb_subtitle: "Reste dans le coin, le live reprend dans un instant".into(),
            ending_subtitle: "À très vite pour le prochain live".into(),
            theme: "studio".into(),
            countdown_minutes: 5,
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
        e
    }
}

impl Branding {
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

/// Pictogrammes génériques dessinés pour LiveSetup (pas de logos de marques déposées).
fn icon(network: &str) -> &'static str {
    match network {
        // écran + lecture : plateformes de live / vidéo
        "twitch" | "kick" | "youtube" => r#"<svg viewBox="0 0 24 24"><path d="M3 5.5A2.5 2.5 0 0 1 5.5 3h13A2.5 2.5 0 0 1 21 5.5v9a2.5 2.5 0 0 1-2.5 2.5H13l-4 4v-4H5.5A2.5 2.5 0 0 1 3 14.5zm7 1.8v5.4l4.6-2.7z"/></svg>"#,
        // deux bulles : communauté
        "discord" => r#"<svg viewBox="0 0 24 24"><path d="M4 4h11a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2H9l-4 3v-3H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zm15 4h1a2 2 0 0 1 2 2v6a2 2 0 0 1-2 2h-1v3l-4-3h-4a2 2 0 0 1-2-2h6a3 3 0 0 0 3-3z"/></svg>"#,
        // arobase : réseaux sociaux
        "x" | "instagram" | "tiktok" => r#"<svg viewBox="0 0 24 24"><path d="M12 2a10 10 0 1 0 5.3 18.5l-1-1.7A8 8 0 1 1 20 12v1.3a1.7 1.7 0 0 1-3.4 0V7.5h-2v.9A5 5 0 1 0 15.3 16a3.7 3.7 0 0 0 6.7-2.7V12A10 10 0 0 0 12 2zm0 13a3 3 0 1 1 0-6 3 3 0 0 1 0 6z"/></svg>"#,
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
    if THEMES.iter().any(|t| t.id == theme && t.webgl) {
        let disk = root.as_ref().map(|r| r.join("_vendor")).filter(|d| d.is_dir());
        for (n, s) in VENDOR_THREE {
            let content = match disk.as_ref().map(|d| d.join(n)).filter(|p| p.is_file()) {
                Some(p) => fs::read_to_string(&p).ctx(&p)?,
                None => s.to_string(),
            };
            files.insert(n.to_string(), content);
        }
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
        let is_element = ELEMENTS.contains(&stem);
        if is_element && !elements.iter().any(|e| e == stem) {
            continue;
        }
        // Le JS n'est pas un template (ses accolades sont du code) : copié tel quel.
        if name.ends_with(".js") {
            out.push((name.clone(), tpl.clone()));
            continue;
        }
        let (kicker, title, subtitle) = match stem {
            "starting_soon" => ("Starting soon", b.starting_title.as_str(), b.starting_subtitle.as_str()),
            "brb" => ("Pause", b.brb_title.as_str(), b.brb_subtitle.as_str()),
            "ending" => ("Fin du live", b.ending_title.as_str(), b.ending_subtitle.as_str()),
            _ => ("", "", ""),
        };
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
            ("title", title.to_string()),
            ("subtitle", subtitle.to_string()),
            ("countdown", b.countdown_minutes.to_string()),
            ("theme", theme_label(theme).to_string()),
            ("twitch", b.twitch_channel().unwrap_or_default()),
        ]
        .into_iter()
        .collect();
        let raw: BTreeMap<&str, String> = [("socials", socials.clone())].into_iter().collect();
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

/// Écrit un jeu d'overlays rendu dans `dest` de façon atomique : dossier de staging voisin,
/// puis échange (l'ancien dossier est supprimé seulement après le renommage réussi).
/// Retourne élément → chemin absolu du HTML.
pub fn write_set(dest: &Path, files: &[(String, String)]) -> Result<BTreeMap<String, PathBuf>> {
    write_set_with(dest, files, &[])
}

/// Comme [`write_set`], avec les images de masque de la caméra ([`crate::camframe`]).
pub fn write_set_with(dest: &Path, files: &[(String, String)], masks: &[(String, Vec<u8>)]) -> Result<BTreeMap<String, PathBuf>> {
    util::write_dir_atomic_with(dest, files, masks)?;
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
            // base.css + theme.css + 6 scripts communs + 9 éléments HTML (+ moteur 3D et Three.js,
            // ou ciel de l'éclipse)
            let expected = 17 + match t.id { "studio" => 2 + VENDOR_THREE.len(), "eclipse" => 1, _ => 0 };
            assert_eq!(files.len(), expected, "{}", t.id);
            for (n, c) in &files {
                if is_vendor_file(n) {
                    continue; // bibliothèque tierce copiée telle quelle
                }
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
            assert!(subs.contains("Reste dans le coin"));
            let start = &files.iter().find(|(n, _)| n == "starting_soon.html").unwrap().1;
            assert!(start.contains("twitch.tv/moi") && start.contains("MonPseudo"));
            assert!(start.contains(r#"data-countdown="5""#));
            let css = &files.iter().find(|(n, _)| n == "base.css").unwrap().1;
            assert!(css.contains("--accent-rgb: 124, 92, 255;"));
            let js = &files.iter().find(|(n, _)| n == "livesetup.js").unwrap().1;
            assert!(js.contains("setInterval"), "JS copié sans templating");
        }
    }

    #[test]
    fn unknown_theme_is_rejected_and_pick_falls_back() {
        assert!(render_set("inexistant", &all(), &Branding::default(), None).is_err());
        assert_eq!(pick_theme("tryhard", "studio"), "tryhard");
        assert_eq!(pick_theme("arena", "studio"), "tryhard");
        assert_eq!(pick_theme("", "studio"), "studio");
        // ancien nom → thème qui le remplace
        assert_eq!(pick_theme("neon", "tryhard"), "studio");
        assert_eq!(pick_theme("glass", "tryhard"), "eclipse");
        assert_eq!(pick_theme("liquid", "tryhard"), "eclipse", "look retiré → son remplaçant");
        assert!(render_set("neon", &["brb".into()], &Branding::default(), None).is_ok());
        // Un thème peut remplacer une page de base : Éclipse a son propre bandeau.
        let set = render_set("eclipse", &["info_bar".into()], &Branding::default(), None).unwrap();
        let bar = &set.iter().find(|(n, _)| n == "info_bar.html").unwrap().1;
        assert!(bar.contains("ib-moon") && bar.contains("overlay-api.js") && bar.contains("data-rotate"));
        assert_eq!(pick_theme("nope", "eclipse"), "eclipse");
    }

    #[test]
    fn user_input_is_escaped() {
        let mut b = Branding::default();
        b.pseudo = "<script>alert(1)</script>".into();
        let files = render_set("studio", &["brb".into()], &b, None).unwrap();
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
        write_set(&d, &render_set("tryhard", &el, &Branding::default(), None).unwrap()).unwrap();
        assert!(!scripts_outdated(&d), "à jour");
        fs::write(d.join("chat.js"), "// v1.0.0").unwrap();
        assert!(scripts_outdated(&d));
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn subtitles_are_editable_and_twitch_channel_normalized() {
        let mut b = Branding::default();
        b.brb_subtitle = "Je reviens après le café <3".into();
        let files = render_set("eclipse", &["brb".into()], &b, None).unwrap();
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
        assert!(render_set("studio", &all(), &b, None).is_err());
    }

    #[test]
    fn write_set_swaps_atomically() {
        let root = std::env::temp_dir().join(format!("ls-ov-{}", util::short_id()));
        let dest = root.join("fps");
        let files = render_set("studio", &all(), &Branding::default(), None).unwrap();
        let map = write_set(&dest, &files).unwrap();
        assert!(map["starting_soon"].exists());
        let map2 = write_set(&dest, &files[..2]).unwrap(); // regénération partielle
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 2);
        assert_eq!(map2.len(), 1);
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
        // Éclipse : écrans plein cadre propres au thème, mêmes crochets que la base.
        let files = render_set("eclipse", &all(), &b, None).unwrap();
        let get = |n: &str| files.iter().find(|(f, _)| f == n).map(|(_, c)| c.clone()).unwrap();
        assert!(get("starting_soon.html").contains("data-sky=\"starting\"") && get("starting_soon.html").contains("data-countdown=\"5\""));
        assert!(get("brb.html").contains("data-countup"));
        assert!(get("ending.html").contains("class=\"signature\""));
    }
}
