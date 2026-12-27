//! Adaptation d'un preset au moment de l'injection, sans toucher au fichier du preset :
//!
//! - **chat et alertes sur toutes les scènes** : sources navigateur locales `chat` / `alerts`,
//!   placées du côté opposé à la webcam (horizontal) ou dans les zones sûres TikTok (vertical) ;
//! - **Just Chatting** (rôle `just_chatting`) : décor, capture d'écran et caméra visibles ensemble,
//!   disposition propre à chaque format, taille du chat identique aux autres scènes ;
//! - **anti-occlusion (thèmes `hud_safe`, 16:9)** : dans les scènes de jeu, webcam, bandeau,
//!   chat et alertes quittent les zones d'interface des FPS (minimap, killfeed, score, vie/munitions) ;
//! - **format vertical 9:16** (TikTok, Shorts, Reels) : canvas 1080×1920 et réagencement des
//!   éléments par rôle (webcam en haut, jeu au centre, bandeau puis chat dessous). Les écrans
//!   plein cadre restent plein cadre : leurs overlays s'adaptent en CSS (orientation portrait).
//!
//! Zones d'interface TikTok LIVE côté spectateur (fractions du canvas, approximatives, à
//! confirmer en réel) : en-tête du live en haut (~9 %), boutons à droite dans la moitié basse,
//! saisie tout en bas. TikTok superpose aussi ses propres commentaires en bas à gauche : le chat
//! Twitch y est placé quand même (utile en multistream) et peut être masqué d'un clic dans OBS.

use crate::preset::{ItemSpec, Preset, Res, SourceSpec};

pub const CHAT_SOURCE: &str = "Chat";
pub const ALERTS_SOURCE: &str = "Alertes";
pub const GOAL_SOURCE: &str = "Barre d'objectif";
pub const BACKDROP_SOURCE: &str = "Fond vertical";
/// Rôle de la scène « Just Chatting » (caméra + écran).
pub const TALK_ROLE: &str = "just_chatting";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Horizontal,
    Vertical,
}

impl Format {
    pub fn parse(s: &str) -> Self {
        if s == "vertical" {
            Format::Vertical
        } else {
            Format::Horizontal
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Format::Horizontal => "horizontal",
            Format::Vertical => "vertical",
        }
    }
}

/// Canvas vertical : 1080×1920 (recommandation TikTok LIVE / YouTube Shorts).
pub const VERTICAL_CANVAS: (u32, u32) = (1080, 1920);

// ── Horizontal (16:9) ────────────────────────────────────────────────────
const CHAT_H_LEFT: [f64; 4] = [0.012, 0.38, 0.22, 0.52];
const CHAT_H_RIGHT: [f64; 4] = [0.768, 0.38, 0.22, 0.52];
const ALERTS_H: [f64; 4] = [0.30, 0.07, 0.40, 0.26];

// ── Just Chatting ─────────────────────────────────────────────────────────
// 16:9 (px 1080p) : écran 1088×612 et caméra 720×405, tous deux en 16:9 (caméra non recadrée),
// marges de 40 ; chat sous la caméra, décor et pseudo sous l'écran.
pub const TALK_SCREEN_H: [f64; 4] = [40.0 / 1920.0, 40.0 / 1080.0, 1088.0 / 1920.0, 612.0 / 1080.0];
pub const TALK_CAM_H: [f64; 4] = [1160.0 / 1920.0, 40.0 / 1080.0, 720.0 / 1920.0, 405.0 / 1080.0];
const TALK_CHAT_H: (f64, f64) = (1160.0 / 1920.0, 480.0 / 1080.0);
// 9:16 : caméra 1000×562 sous l'en-tête TikTok, écran 1000×562 dessous, puis bandeau et chat.
pub const TALK_CAM_V: [f64; 4] = [40.0 / 1080.0, 185.0 / 1920.0, 1000.0 / 1080.0, 562.0 / 1920.0];
pub const TALK_SCREEN_V: [f64; 4] = [40.0 / 1080.0, 787.0 / 1920.0, 1000.0 / 1080.0, 562.0 / 1920.0];

// Relax Deluxe, 16:9 : tout tient dans le grand cadre arrondi. Titre et chat à gauche, écran
// 1200×675, caméra 496×279 dessous, objectif à droite sur la courbe. Mêmes cotes dans
// `relax-deluxe/theme.css` (.jc-screen), contrôlées par un test.
const RELAX_TALK_SCREEN: [f64; 4] = [524.0 / 1920.0, 52.0 / 1080.0, 1200.0 / 1920.0, 675.0 / 1080.0];
const RELAX_TALK_CAM: [f64; 4] = [524.0 / 1920.0, 750.0 / 1080.0, 496.0 / 1920.0, 279.0 / 1080.0];
const RELAX_TALK_CHAT: (f64, f64) = (62.0 / 1920.0, 200.0 / 1080.0);
/// Starting Soon, Pause et Fin : entre la colonne de texte (titre, minuteur, objectif) et la courbe.
const RELAX_PAGE_CHAT: [f64; 4] = [1160.0 / 1920.0, 380.0 / 1080.0, 0.22, 0.52];

// Black and White, Team NGP et Girly, 16:9 : grande fenêtre à gauche, caméra en haut à droite, chat encadré dessous,
// bandeau du titre en bas. Mêmes cotes dans leurs `theme.css` (.jc-screen), contrôlées par un test.
const INK_TALK_SCREEN: [f64; 4] = [56.0 / 1920.0, 60.0 / 1080.0, 1248.0 / 1920.0, 702.0 / 1080.0];
const INK_TALK_CAM: [f64; 4] = [1368.0 / 1920.0, 60.0 / 1080.0, 512.0 / 1920.0, 288.0 / 1080.0];
/// Cadre du chat : le chat y est centré et posé en bas, quelle que soit sa taille (normale ou FPS).
const INK_TALK_CHAT_BOX: [f64; 4] = [1368.0 / 1920.0, 384.0 / 1080.0, 512.0 / 1920.0, 602.0 / 1080.0];
/// Starting Soon, Pause et Fin : à droite de la colonne de texte.
const INK_PAGE_CHAT: (f64, f64) = (1440.0 / 1920.0, 300.0 / 1080.0);

// ── Barre d'objectif (5:1, une seule taille par format) ───────────────────
const GOAL_SIZE_H: (f64, f64) = (400.0 / 1920.0, 80.0 / 1080.0);
const GOAL_TALK_H: (f64, f64) = (1444.0 / 1920.0, 949.0 / 1080.0);
const GOAL_TALK_INK: (f64, f64) = (904.0 / 1920.0, 948.0 / 1080.0);
/// HOLO VIP : sous l'écran partagé, aligné sur son bord droit, au-dessus du titre « Just Chatting ».
const GOAL_TALK_HOLO: (f64, f64) = (728.0 / 1920.0, 674.0 / 1080.0);
const GOAL_GAP: f64 = 10.0 / 1080.0;
/// 9:16 : dans le bas de la caméra, ou au-dessus du bandeau si la caméra est en plein cadre.
const GOAL_CAM_V: [f64; 4] = [0.05, 0.3315, 480.0 / 1080.0, 96.0 / 1920.0];
/// HOLO VIP : au-dessus de la barre du cadre webcam (pseudo, micro), qui occupe le bas de la caméra.
const GOAL_CAM_V_HOLO: [f64; 4] = [0.05, 576.0 / 1920.0, 480.0 / 1080.0, 96.0 / 1920.0];
const GOAL_FULL_V: [f64; 4] = [0.05, 0.664, 480.0 / 1080.0, 96.0 / 1920.0];

// ── Anti-occlusion FPS (16:9) ─────────────────────────────────────────────
// Zones d'interface communes aux FPS en 16:9 (Valorant, CS2, Apex, Overwatch, Fortnite ;
// fractions approximatives, réglages d'interface par défaut — à confirmer jeu par jeu).
pub const HUD_ZONES: &[(&str, [f64; 4])] = &[
    ("minimap", [0.0, 0.0, 0.25, 0.40]),
    ("killfeed", [0.70, 0.0, 0.30, 0.30]),
    ("score", [0.35, 0.0, 0.30, 0.10]),
    ("viseur", [0.40, 0.38, 0.20, 0.24]),
    ("vie / munitions", [0.0, 0.85, 1.0, 0.15]),
];
// Libres : bord droit au milieu (webcam + télémétrie), bord gauche sous la minimap (chat),
// haut-centre sous le score (alertes, éphémères).
const CAM_HUD: [f64; 4] = [0.815, 0.34, 0.17, 0.216];
const BAR_HUD: [f64; 4] = [0.815, 0.566, 0.17, 0.07];
const CHAT_HUD: [f64; 4] = [0.012, 0.42, 0.2, 0.40];
const ALERTS_HUD: [f64; 4] = [0.33, 0.12, 0.34, 0.17];
/// Girly : alertes plus grandes (le chaton et ses effets débordent du bandeau, jamais de la source),
/// entre le score et le viseur, la minimap et le killfeed.
const ALERTS_GIRLY: [f64; 4] = [0.27, 0.10, 0.425, 0.28];

// ── Vertical (9:16) ──────────────────────────────────────────────────────
const CAM_V: [f64; 4] = [0.0, 0.09, 1.0, 0.30];
const GAME_V: [f64; 4] = [0.0, 0.40, 1.0, 0.3164];
const BAR_V: [f64; 4] = [0.0, 0.7245, 1.0, 0.032];
const CHAT_V: [f64; 4] = [0.03, 0.765, 0.62, 0.165];
/// Alertes en 9:16 : jamais sur la caméra (donc jamais sur le visage). Juste sous la
/// caméra, sur le haut du jeu, et finies avant le viseur (centre du jeu à 0,558).
const ALERTS_V: [f64; 4] = [0.06, 0.4, 0.88, 0.145];
/// Caméra en plein cadre (discussion, IRL) : tiers bas, sous le visage, au-dessus de l'objectif, du
/// bandeau et du chat. Même taille que [`ALERTS_V`] (une source Navigateur n'a qu'une taille).
const ALERTS_FULL_V: [f64; 4] = [0.06, 0.51, 0.88, 0.145];

fn item(source: &str, rect: [f64; 4]) -> ItemSpec {
    ItemSpec { source: source.into(), fit: None, rect: Some(rect), scale: None, visible: true, locked: false }
}

fn overlay_source(name: &str, element: &str) -> SourceSpec {
    SourceSpec { name: name.into(), kind: "overlay".into(), obs_id: None, overlay: Some(element.into()), settings: Default::default(), filters: vec![] }
}

/// (type de source, élément d'overlay) d'une source du preset.
fn kind_of<'a>(sources: &'a [SourceSpec], name: &str) -> (&'a str, Option<&'a str>) {
    sources.iter().find(|s| s.name == name).map(|s| (s.kind.as_str(), s.overlay.as_deref())).unwrap_or(("", None))
}

/// Image principale d'une scène de jeu : capture d'écran (ou capture de jeu d'un style personnel).
fn is_screen(kind: &str) -> bool {
    matches!(kind, "display_capture" | "game_capture")
}

/// Emplacement des alertes en 16:9 ; `hud` : mode anti-occlusion.
fn alerts_h(theme: &str, hud: bool) -> [f64; 4] {
    match (theme, hud) {
        ("girly", _) => ALERTS_GIRLY,
        (_, true) => ALERTS_HUD,
        _ => ALERTS_H,
    }
}

/// Looks composés autour des cotes `INK_*`.
fn ink_layout(theme: &str) -> bool {
    matches!(theme, "black-white" | "team-ngp" | "girly")
}

/// La mascotte (Team NGP) ou le chaton (Girly) occupe la place du chat : il reste dans la scène, masqué (l'œil d'OBS l'affiche).
fn page_hides_chat(sources: &[SourceSpec], sc: &crate::preset::SceneSpec, theme: &str) -> bool {
    matches!(theme, "team-ngp" | "girly") && sc.items.iter().any(|it| matches!(kind_of(sources, &it.source).1, Some("starting_soon" | "ending")))
}

fn is_talk(sc: &crate::preset::SceneSpec) -> bool {
    sc.role.as_deref() == Some(TALK_ROLE)
}

/// Écran plein cadre : Starting Soon, Pause ou Fin.
fn is_page(sources: &[SourceSpec], it: &ItemSpec) -> bool {
    matches!(kind_of(sources, &it.source).1, Some("starting_soon" | "brb" | "ending"))
}

/// Caméra (ou flux caméra d'un style IRL) en plein cadre.
fn cam_fills(sources: &[SourceSpec], sc: &crate::preset::SceneSpec) -> bool {
    sc.items.iter().any(|it| it.rect.is_none() && !matches!(kind_of(sources, &it.source).0, "overlay" | "display_capture" | "game_capture" | ""))
}

/// Scène Just Chatting : écran et caméra à leur place, chat et alertes par-dessus.
fn place_talk(sc: &mut crate::preset::SceneSpec, sources: &[SourceSpec], format: Format, hud: bool, theme: &str) {
    let (relax, ink) = (theme == "relax-deluxe", ink_layout(theme));
    let (screen, cam) = match format {
        Format::Horizontal if relax => (RELAX_TALK_SCREEN, RELAX_TALK_CAM),
        Format::Horizontal if ink => (INK_TALK_SCREEN, INK_TALK_CAM),
        Format::Horizontal => (TALK_SCREEN_H, TALK_CAM_H),
        Format::Vertical => (TALK_SCREEN_V, TALK_CAM_V),
    };
    for it in &mut sc.items {
        let rect = match kind_of(sources, &it.source) {
            ("overlay", Some("webcam_frame")) => cam,
            ("overlay", _) => continue, // décor plein cadre
            (k, _) if is_screen(k) => screen,
            _ => cam, // webcam, ou flux caméra reçu (style IRL)
        };
        it.rect = Some(rect);
        it.fit = None;
    }
    let (chat, alerts) = match format {
        Format::Vertical => {
            if let Some(bar) = sources.iter().find(|s| s.overlay.as_deref() == Some("info_bar")) {
                sc.items.push(item(&bar.name, BAR_V));
            }
            (CHAT_V, ALERTS_V)
        }
        Format::Horizontal => {
            let (c, a) = (if hud { CHAT_HUD } else { CHAT_H_LEFT }, alerts_h(theme, hud));
            // Même taille que dans les autres scènes ; alertes centrées sur l'écran partagé.
            let x = screen[0] + (screen[2] - a[2]) / 2.0;
            let b = INK_TALK_CHAT_BOX;
            let at = match theme {
                "relax-deluxe" => RELAX_TALK_CHAT,
                _ if ink => (b[0] + (b[2] - c[2]) / 2.0, b[1] + b[3] - c[3] - 20.0 / 1080.0),
                _ => TALK_CHAT_H,
            };
            ([at.0, at.1, c[2], c[3]], [x, screen[1] + 0.02, a[2], a[3]])
        }
    };
    sc.items.push(item(CHAT_SOURCE, chat));
    sc.items.push(item(ALERTS_SOURCE, alerts));
}

/// Le preset est un FPS (tag `fps`) : son interface de jeu suit les zones de [`HUD_ZONES`].
pub fn is_fps(preset: &Preset) -> bool {
    preset.meta.tags.iter().any(|t| t.eq_ignore_ascii_case("fps"))
}

/// `theme` : thème effectif (après [`crate::overlay::pick_theme`]). Thème `hud_safe` + preset
/// FPS ([`is_fps`]) en 16:9 : les éléments quittent les zones d'interface du jeu.
pub fn adapt(preset: &Preset, format: Format, theme: &str) -> Preset {
    let hud = format == Format::Horizontal && is_fps(preset) && crate::overlay::THEMES.iter().any(|t| t.id == theme && t.hud_safe);
    let mut p = preset.clone();
    let Some(ov) = p.overlay.as_mut() else { return p };
    for el in ["chat", "alerts"] {
        if !ov.elements.iter().any(|e| e == el) {
            ov.elements.push(el.into());
        }
    }

    let sources = p.sources.clone();
    let mut needs_backdrop = false;
    if format == Format::Vertical {
        // Profil / collection distincts : la version horizontale reste installée à côté.
        p.meta.id = format!("{}-vertical", p.meta.id);
        p.meta.name = format!("{} (Vertical)", p.meta.name);
        p.video.base = Res::Size([VERTICAL_CANVAS.0, VERTICAL_CANVAS.1]);
        p.video.output = Res::Size([VERTICAL_CANVAS.0, VERTICAL_CANVAS.1]);
        for sc in p.scenes.iter_mut().filter(|sc| !is_talk(sc)) {
            let pip_cam = sc.items.iter().find(|it| kind_of(&sources, &it.source).0 == "webcam" && it.rect.is_some()).and_then(|it| it.rect);
            let mut band = false;
            for it in &mut sc.items {
                match kind_of(&sources, &it.source) {
                    ("webcam", _) if it.rect.is_some() => it.rect = Some(CAM_V),
                    ("overlay", Some("webcam_frame")) => it.rect = Some(CAM_V),
                    ("overlay", Some("info_bar")) => it.rect = Some(BAR_V),
                    ("display_capture" | "game_capture" | "media", _) if pip_cam.is_some() && it.rect.is_none() => {
                        it.rect = Some(GAME_V);
                        it.fit = None;
                        band = true;
                    }
                    _ => {} // plein cadre (overlays, webcam plein écran, flux IRL) : inchangé
                }
            }
            if band {
                needs_backdrop = true;
                sc.items.insert(0, ItemSpec { source: BACKDROP_SOURCE.into(), fit: Some("canvas".into()), rect: None, scale: None, visible: true, locked: true });
            }
        }
        if needs_backdrop {
            ov.elements.push("backdrop".into());
            p.sources.push(overlay_source(BACKDROP_SOURCE, "backdrop"));
        }
    }

    p.sources.push(overlay_source(CHAT_SOURCE, "chat"));
    p.sources.push(overlay_source(ALERTS_SOURCE, "alerts"));
    for sc in &mut p.scenes {
        if is_talk(sc) {
            place_talk(sc, &sources, format, hud, theme);
            continue;
        }
        // Scène de jeu avec webcam en incrustation : placement anti-occlusion.
        let game = sc.items.iter().any(|it| is_screen(kind_of(&sources, &it.source).0));
        let pip = sc.items.iter().any(|it| kind_of(&sources, &it.source).0 == "webcam" && it.rect.is_some());
        if hud && game {
            for it in &mut sc.items {
                match kind_of(&sources, &it.source) {
                    ("webcam", _) if pip => it.rect = Some(CAM_HUD),
                    ("overlay", Some("webcam_frame")) if pip => it.rect = Some(CAM_HUD),
                    ("overlay", Some("info_bar")) => it.rect = Some(BAR_HUD),
                    _ => {}
                }
            }
            sc.items.push(item(CHAT_SOURCE, CHAT_HUD));
            sc.items.push(item(ALERTS_SOURCE, alerts_h(theme, true)));
            continue;
        }
        // Une source Navigateur n'a qu'une taille (celle de son premier emplacement) : en mode
        // anti-occlusion, chat et alertes gardent donc les rectangles HUD dans toutes les scènes.
        let page = sc.items.iter().any(|it| is_page(&sources, it));
        let chat_on = !page_hides_chat(&sources, sc, theme);
        let chat_item = |rect| ItemSpec { visible: chat_on, ..item(CHAT_SOURCE, rect) };
        let page_chat = |r: [f64; 4]| if ink_layout(theme) && page && format == Format::Horizontal { [INK_PAGE_CHAT.0, INK_PAGE_CHAT.1, r[2], r[3]] } else { r };
        if hud {
            sc.items.push(chat_item(page_chat(CHAT_HUD)));
            sc.items.push(item(ALERTS_SOURCE, alerts_h(theme, true)));
            continue;
        }
        let (chat, alerts) = match format {
            Format::Vertical => (CHAT_V, if cam_fills(&sources, sc) { ALERTS_FULL_V } else { ALERTS_V }),
            Format::Horizontal => {
                // Côté opposé à la webcam ; à droite si la webcam est plein cadre.
                let cam = sc.items.iter().find(|it| kind_of(&sources, &it.source).0 == "webcam");
                let left = match cam.map(|c| c.rect) {
                    Some(Some([x, _, w, _])) => x + w / 2.0 > 0.5,
                    Some(None) => false,
                    None => true,
                };
                let chat = if theme == "relax-deluxe" && page { RELAX_PAGE_CHAT } else if left { CHAT_H_LEFT } else { CHAT_H_RIGHT };
                (page_chat(chat), alerts_h(theme, false))
            }
        };
        sc.items.push(chat_item(chat));
        sc.items.push(item(ALERTS_SOURCE, alerts));
    }
    p
}

/// Ajoute la barre d'objectif aux scènes de jeu, de discussion et Just Chatting ; les
/// écrans plein cadre l'ont dans leur page. Au-dessus de la caméra en incrustation (dessous si elle
/// est en haut de l'image), sinon dans le coin libre au-dessus du bandeau.
pub fn add_goal(p: &mut Preset, format: Format, theme: &str) {
    let Some(ov) = p.overlay.as_mut() else { return };
    let sources = p.sources.clone();
    let kind = |it: &ItemSpec| kind_of(&sources, &it.source);
    let mut used = false;
    for sc in &mut p.scenes {
        if sc.items.iter().any(|it| is_page(&sources, it)) {
            continue;
        }
        let pip = sc.items.iter().find(|it| kind(it).0 == "webcam").and_then(|it| it.rect);
        let rect = match format {
            Format::Vertical if is_talk(sc) || pip.is_some() => if theme == "holo-topo" { GOAL_CAM_V_HOLO } else { GOAL_CAM_V },
            Format::Vertical => GOAL_FULL_V,
            Format::Horizontal => {
                let (w, h) = GOAL_SIZE_H;
                let (x, y) = match pip {
                    _ if is_talk(sc) => match theme {
                        t if ink_layout(t) => GOAL_TALK_INK,
                        "holo-topo" => GOAL_TALK_HOLO,
                        _ => GOAL_TALK_H,
                    },
                    // Placement FPS : sous le bandeau, hors du killfeed.
                    Some(r) if r == CAM_HUD => (r[0] + r[2] - w, BAR_HUD[1] + BAR_HUD[3] + GOAL_GAP),
                    Some([cx, cy, cw, ch]) => {
                        let right = cx + cw / 2.0 > 0.5;
                        let y = if cy >= h + GOAL_GAP + 0.05 { cy - h - GOAL_GAP } else { cy + ch + GOAL_GAP };
                        (if right { cx + cw - w } else { cx }, y)
                    }
                    // Caméra plein cadre : coin opposé au chat.
                    None => {
                        let chat_right = sc.items.iter().find(|it| it.source == CHAT_SOURCE).and_then(|it| it.rect).is_some_and(|r| r[0] > 0.5);
                        (if chat_right { 0.012 } else { 0.988 - w }, 0.945 - h)
                    }
                };
                [x, y, w, h]
            }
        };
        // Sous le chat et les alertes, qui restent au-dessus de tout.
        let at = sc.items.iter().position(|it| it.source == CHAT_SOURCE).unwrap_or(sc.items.len());
        sc.items.insert(at, item(GOAL_SOURCE, rect));
        used = true;
    }
    if used {
        ov.elements.push(crate::overlay::GOAL.into());
        p.sources.push(overlay_source(GOAL_SOURCE, crate::overlay::GOAL));
    }
}

/// Emplacement des éléments d'une scène, pour l'aperçu de l'application : mêmes
/// valeurs que celles écrites dans OBS. `None` = élément absent de cette scène.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct PreviewLayout {
    pub scene: String,
    /// Webcam : cadre en incrustation, ou plein écran (`cam_full`).
    pub cam: Option<[f64; 4]>,
    pub cam_full: bool,
    pub frame: Option<[f64; 4]>,
    pub game: Option<[f64; 4]>,
    pub bar: Option<[f64; 4]>,
    pub chat: Option<[f64; 4]>,
    pub alerts: Option<[f64; 4]>,
    pub goal: Option<[f64; 4]>,
    pub backdrop: bool,
    /// Scène Just Chatting : décor `just_chatting` sous l'écran et la caméra.
    pub talk: bool,
    /// Placement anti-occlusion (thème `hud_safe` sur un style FPS).
    pub hud: bool,
}

/// `adapted` : résultat de [`adapt`]. Scène principale (la première avec une webcam, sinon la première
/// qui n'est pas un écran plein cadre), puis Just Chatting si le style l'a.
pub fn preview(adapted: &Preset) -> Vec<PreviewLayout> {
    let kind = |n: &str| kind_of(&adapted.sources, n);
    let has = |sc: &crate::preset::SceneSpec, k: &str| sc.items.iter().any(|it| kind(&it.source).0 == k);
    let screen = |sc: &crate::preset::SceneSpec| sc.items.iter().any(|it| matches!(kind(&it.source).1, Some("starting_soon" | "brb" | "ending")));
    let main = adapted.scenes.iter().find(|s| !is_talk(s) && has(s, "webcam")).or_else(|| adapted.scenes.iter().find(|s| !is_talk(s) && !screen(s)));
    main.into_iter().chain(adapted.scenes.iter().find(|s| is_talk(s))).map(|sc| preview_scene(adapted, sc)).collect()
}

fn preview_scene(adapted: &Preset, sc: &crate::preset::SceneSpec) -> PreviewLayout {
    let kind = |n: &str| kind_of(&adapted.sources, n);
    let overlay = |el: &str| sc.items.iter().find(|it| kind(&it.source).1 == Some(el)).and_then(|it| it.rect);
    let source = |k: &str| sc.items.iter().find(|it| kind(&it.source).0 == k);
    let chat = overlay("chat");
    let talk = is_talk(sc);
    PreviewLayout {
        scene: sc.name.clone(),
        cam: overlay("webcam_frame").or_else(|| source("webcam").and_then(|it| it.rect)),
        cam_full: source("webcam").is_some_and(|it| it.rect.is_none()),
        frame: overlay("webcam_frame"),
        game: sc.items.iter().find(|it| is_screen(kind(&it.source).0)).and_then(|it| it.rect),
        bar: overlay("info_bar"),
        chat,
        alerts: overlay("alerts"),
        goal: overlay(crate::overlay::GOAL),
        backdrop: sc.items.iter().any(|it| kind(&it.source).1 == Some("backdrop")),
        talk,
        hud: chat == Some(CHAT_HUD),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset;

    #[test]
    fn preview_uses_the_injected_positions() {
        let all = |id: &str, f, th: &str| preview(&adapt(&preset::find(id, None).unwrap(), f, th));
        let get = |id: &str, f, th: &str| all(id, f, th).remove(0);
        let p = get("fps-competitif", Format::Horizontal, "black-white");
        assert!(p.hud && p.scene == "Jeu" && p.cam == Some(CAM_HUD) && p.frame == Some(CAM_HUD) && p.bar == Some(BAR_HUD));
        let p = get("lets-play", Format::Horizontal, "black-white");
        assert!(!p.hud && p.chat == Some(CHAT_H_RIGHT), "webcam à gauche : chat à droite");
        let p = get("fps-competitif", Format::Vertical, "holo-topo");
        assert!(p.backdrop && p.cam == Some(CAM_V) && p.game == Some(GAME_V));
        assert_eq!(get("just-chatting", Format::Horizontal, "holo-topo").scene, "Discussion");
        assert_eq!(get("live-irl", Format::Horizontal, "holo-topo").scene, "IRL");
        for id in ["fps-competitif", "lets-play", "just-chatting", "live-irl"] {
            for (f, cam, screen) in [(Format::Horizontal, TALK_CAM_H, TALK_SCREEN_H), (Format::Vertical, TALK_CAM_V, TALK_SCREEN_V)] {
                let v = all(id, f, "holo-topo");
                assert_eq!(v.len(), 2, "{id}");
                assert!(v[1].talk && v[1].scene == "Just Chatting" && v[1].cam == Some(cam) && v[1].frame == Some(cam) && v[1].game == Some(screen), "{id} {f:?}");
                assert!(!v[0].talk);
            }
        }
    }

    /// Just Chatting : caméra, écran et chat visibles ensemble, sans se recouvrir, dans l'image.
    #[test]
    fn just_chatting_shows_camera_and_screen_together() {
        for base in preset::load_all(None).0 {
            for f in [Format::Horizontal, Format::Vertical] {
                for th in crate::overlay::THEMES {
                    let p = adapt(&base, f, th.id);
                    let sc = p.scenes.iter().find(|s| s.name == "Just Chatting").unwrap_or_else(|| panic!("{} sans Just Chatting", p.meta.id));
                    let v = preview(&p).pop().unwrap();
                    let parts = [v.cam, v.game, v.chat, v.bar].into_iter().flatten().collect::<Vec<_>>();
                    assert_eq!(parts.len(), if f == Format::Vertical { 4 } else { 3 });
                    for (i, a) in parts.iter().enumerate() {
                        assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[0] + a[2] <= 1.0 && a[1] + a[3] <= 1.0, "{a:?} hors image");
                        for b in &parts[i + 1..] {
                            assert!(!overlaps(*a, *b), "{} {f:?} {} : {a:?} recouvre {b:?}", p.meta.id, th.id);
                        }
                    }
                    assert!(sc.items.iter().all(|it| it.visible));
                    // Le cadre est juste au-dessus de la caméra.
                    let at = |want: &str| sc.items.iter().position(|it| kind_of(&p.sources, &it.source).1 == Some(want)).unwrap();
                    assert!(at("just_chatting") == 0 && at("webcam_frame") > 1);
                }
            }
        }
    }

    /// 9:16 : une alerte ne recouvre jamais la caméra, le chat, l'objectif ni le bandeau, dans aucun
    /// look ni aucun style ; caméra en plein cadre, elle reste dans la moitié basse, sous le visage.
    #[test]
    fn vertical_alerts_never_cover_the_face() {
        for base in preset::load_all(None).0 {
            for th in crate::overlay::THEMES {
                let mut p = adapt(&base, Format::Vertical, th.id);
                add_goal(&mut p, Format::Vertical, th.id);
                for sc in &p.scenes {
                    let what = format!("{} / {} / {}", p.meta.id, th.id, sc.name);
                    let a = sc.items.iter().find(|i| i.source == ALERTS_SOURCE).and_then(|i| i.rect).unwrap();
                    assert!(a[0] >= 0.0 && a[0] + a[2] <= 1.0 && a[1] >= 0.09 && a[1] + a[3] <= 0.94, "{what} : hors zone sûre");
                    for it in sc.items.iter().filter(|i| i.source != ALERTS_SOURCE) {
                        let (kind, el) = kind_of(&p.sources, &it.source);
                        let screen = is_screen(kind) || kind == "media" || el == Some("backdrop");
                        if let Some(r) = it.rect.filter(|_| !screen) {
                            assert!(!overlaps(a, r), "{what} : alerte sur « {} »", it.source);
                        }
                    }
                    if cam_fills(&p.sources, sc) {
                        assert!(a[1] >= 0.5, "{what} : alerte trop haute, le visage est derrière");
                    }
                }
            }
        }
    }

    fn rect_of(p: &Preset, scene: &str, source: &str) -> Option<[f64; 4]> {
        p.scenes.iter().find(|s| s.name == scene)?.items.iter().find(|i| i.source == source)?.rect
    }

    #[test]
    fn chat_and_alerts_on_every_scene_of_every_preset() {
        for base in preset::load_all(None).0 {
            for f in [Format::Horizontal, Format::Vertical] {
                let p = adapt(&base, f, "");
                for sc in &p.scenes {
                    assert!(sc.items.iter().any(|i| i.source == CHAT_SOURCE), "{} / {} : chat", p.meta.id, sc.name);
                    assert!(sc.items.iter().any(|i| i.source == ALERTS_SOURCE), "{} / {} : alertes", p.meta.id, sc.name);
                    // chat et alertes au-dessus de tout le reste
                    let n = sc.items.len();
                    assert_eq!(sc.items[n - 1].source, ALERTS_SOURCE);
                }
                let el = &p.overlay.as_ref().unwrap().elements;
                assert!(el.iter().any(|e| e == "chat") && el.iter().any(|e| e == "alerts"));
                // toute source référencée existe
                for sc in &p.scenes {
                    for it in &sc.items {
                        assert!(p.sources.iter().any(|s| s.name == it.source), "{} : {} sans source", p.meta.id, it.source);
                    }
                }
            }
        }
    }

    #[test]
    fn horizontal_chat_avoids_the_webcam() {
        let fps = adapt(&preset::find("fps-competitif", None).unwrap(), Format::Horizontal, "");
        assert_eq!(rect_of(&fps, "Jeu", CHAT_SOURCE), Some(CHAT_H_LEFT), "webcam en bas à droite → chat à gauche");
        let lp = adapt(&preset::find("lets-play", None).unwrap(), Format::Horizontal, "");
        assert_eq!(rect_of(&lp, "Jeu", CHAT_SOURCE), Some(CHAT_H_RIGHT), "webcam à gauche → chat à droite");
    }

    #[test]
    fn vertical_stacks_cam_game_bar_chat() {
        let p = adapt(&preset::find("fps-competitif", None).unwrap(), Format::Vertical, "black-white");
        assert_eq!(rect_of(&p, "Jeu", "Webcam"), Some(CAM_V));
        assert_eq!(rect_of(&p, "Jeu", "Cadre Webcam"), Some(CAM_V));
        assert_eq!(rect_of(&p, "Jeu", "Capture Écran"), Some(GAME_V));
        assert_eq!(rect_of(&p, "Jeu", "Bandeau Infos"), Some(BAR_V));
        let jeu = p.scenes.iter().find(|s| s.name == "Jeu").unwrap();
        assert_eq!(jeu.items[0].source, BACKDROP_SOURCE, "fond thématique sous le jeu");
        // pas de chevauchement vertical caméra / jeu / bandeau / chat
        for w in [CAM_V, GAME_V, BAR_V, CHAT_V].windows(2) {
            assert!(w[0][1] + w[0][3] <= w[1][1] + 1e-9, "{:?} chevauche {:?}", w[0], w[1]);
        }
        // zones sûres TikTok : sous l'en-tête du live (7 % du haut), chat au-dessus de la saisie
        const { assert!(CAM_V[1] >= 0.09 && CHAT_V[1] + CHAT_V[3] <= 0.94) };
        // les écrans plein cadre restent plein cadre
        assert_eq!(rect_of(&p, "Starting Soon", "Écran Starting Soon"), None);
        assert_eq!(p.meta.id, "fps-competitif-vertical");
        assert!(matches!(p.video.base, Res::Size([1080, 1920])));
    }

    fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
        a[0] < b[0] + b[2] - 1e-9 && b[0] < a[0] + a[2] - 1e-9 && a[1] < b[1] + b[3] - 1e-9 && b[1] < a[1] + a[3] - 1e-9
    }

    #[test]
    fn hud_safe_theme_keeps_fps_hud_clear() {
        let base = preset::find("fps-competitif", None).unwrap();
        for th in crate::overlay::THEMES.iter().filter(|t| t.hud_safe) {
            let mut p = adapt(&base, Format::Horizontal, th.id);
            add_goal(&mut p, Format::Horizontal, th.id);
            for it in &p.scenes.iter().find(|s| s.name == "Jeu").unwrap().items {
                let Some(r) = it.rect else { continue };
                assert!(HUD_ZONES.iter().all(|(_, z)| !overlaps(r, *z)), "{} : {} sur l'interface du jeu", th.id, it.source);
            }
        }
        let mut p = adapt(&base, Format::Horizontal, "black-white");
        add_goal(&mut p, Format::Horizontal, "black-white");
        let jeu = p.scenes.iter().find(|s| s.name == "Jeu").unwrap();
        let mut checked = 0;
        for it in &jeu.items {
            let Some(r) = it.rect else { continue }; // plein cadre : jeu, capture d'écran
            for (zone, z) in HUD_ZONES {
                assert!(!overlaps(r, *z), "{} empiète sur la zone {zone}", it.source);
            }
            checked += 1;
        }
        assert_eq!(checked, 6, "webcam, cadre, bandeau, chat, alertes, objectif");
        // webcam et cadre restent superposés, le bandeau est sous la webcam
        assert_eq!(rect_of(&p, "Jeu", "Webcam"), rect_of(&p, "Jeu", "Cadre Webcam"));
        const { assert!(BAR_HUD[1] >= CAM_HUD[1] + CAM_HUD[3]) };
        // les autres thèmes et le vertical gardent leur placement
        assert_eq!(rect_of(&adapt(&base, Format::Horizontal, "holo-topo"), "Jeu", CHAT_SOURCE), Some(CHAT_H_LEFT));
        assert_eq!(rect_of(&adapt(&base, Format::Vertical, "black-white"), "Jeu", CHAT_SOURCE), Some(CHAT_V));
        // hors FPS (tag absent) : placement habituel, même avec Black and White
        let lp = preset::find("lets-play", None).unwrap();
        assert!(!is_fps(&lp) && is_fps(&base));
        assert!(adapt(&lp, Format::Horizontal, "black-white").scenes.iter().flat_map(|s| s.items.iter()).all(|it| it.rect != Some(CHAT_HUD)));
        // chat et alertes : même taille dans toutes les scènes (une source = une taille)
        assert_eq!(rect_of(&p, "Starting Soon", CHAT_SOURCE), Some([INK_PAGE_CHAT.0, INK_PAGE_CHAT.1, CHAT_HUD[2], CHAT_HUD[3]]));
    }

    /// Team NGP et Girly : le chat laisse la place à la mascotte (Lancement et Fin), il reste affiché ailleurs.
    #[test]
    fn mascot_pages_keep_the_chat_hidden() {
        for (f, th) in [Format::Horizontal, Format::Vertical].into_iter().flat_map(|f| crate::overlay::THEMES.iter().map(move |t| (f, t.id))) {
            for id in ["fps-competitif", "just-chatting"] {
                let p = adapt(&preset::find(id, None).unwrap(), f, th);
                for sc in &p.scenes {
                    let mascot = matches!(th, "team-ngp" | "girly") && sc.items.iter().any(|i| matches!(kind_of(&p.sources, &i.source).1, Some("starting_soon" | "ending")));
                    let chat = sc.items.iter().find(|i| i.source == CHAT_SOURCE).unwrap();
                    assert_eq!(chat.visible, !mascot, "{id} {f:?} {th} / {}", sc.name);
                }
            }
        }
    }

    /// Une source Navigateur OBS n'a qu'une taille (width/height, prise au premier emplacement) :
    /// chaque overlay doit garder les mêmes dimensions dans toutes les scènes, sinon OBS le
    /// réduit pour le faire entrer dans la boîte (texte plus petit, décalé).
    #[test]
    fn overlay_sources_keep_one_size_across_scenes() {
        for id in ["fps-competitif", "lets-play", "just-chatting", "live-irl"] {
            let base = preset::find(id, None).unwrap();
            for f in [Format::Horizontal, Format::Vertical] {
                for th in crate::overlay::THEMES {
                    let p = adapt(&base, f, th.id);
                    for s in p.sources.iter().filter(|s| s.kind == "overlay") {
                        let sizes: Vec<(i64, i64)> = p.scenes.iter().flat_map(|sc| sc.items.iter()).filter(|it| it.source == s.name)
                            .map(|it| it.rect.map(|r| ((r[2] * 1e4).round() as i64, (r[3] * 1e4).round() as i64)).unwrap_or((10_000, 10_000)))
                            .collect();
                        assert!(sizes.windows(2).all(|w| w[0] == w[1]), "{id} {f:?} {} : « {} » change de taille {sizes:?}", th.id, s.name);
                    }
                }
            }
        }
    }

    /// Objectif visible hors écrans plein cadre, sans gêner le reste, et cotes de
    /// l'écran partagé identiques à celles du décor (theme.css).
    #[test]
    fn goal_bar_has_a_clear_place_everywhere() {
        for base in preset::load_all(None).0 {
            for (f, th) in [Format::Horizontal, Format::Vertical].into_iter().flat_map(|f| crate::overlay::THEMES.iter().map(move |t| (f, t.id))) {
                let mut p = adapt(&base, f, th);
                add_goal(&mut p, f, th);
                let mut sizes = vec![];
                for sc in &p.scenes {
                    let goal = sc.items.iter().find(|i| i.source == GOAL_SOURCE).and_then(|i| i.rect);
                    let full = sc.items.iter().any(|i| is_page(&p.sources, i));
                    let chat = sc.items.iter().find(|i| i.source == CHAT_SOURCE).and_then(|i| i.rect).unwrap();
                    assert!(!full || f == Format::Vertical || th == "holo-topo" || chat[0] >= 1156.0 / 1920.0, "chat sur le texte de « {} »", sc.name);
                    assert_eq!(goal.is_none(), full, "{} / {}", p.meta.id, sc.name);
                    assert_eq!(sc.items.last().unwrap().source, ALERTS_SOURCE);
                    let Some(g) = goal else { continue };
                    assert!(g[0] >= 0.0 && g[1] >= 0.0 && g[0] + g[2] <= 1.0 && g[1] + g[3] <= 1.0, "{g:?}");
                    sizes.push([g[2], g[3]]);
                    for it in sc.items.iter().filter(|i| i.source != GOAL_SOURCE && i.source != ALERTS_SOURCE) {
                        let cam = kind_of(&p.sources, &it.source).0 == "webcam" || kind_of(&p.sources, &it.source).1 == Some("webcam_frame") || it.source.starts_with("Flux");
                        // En 9:16, elle est posée sur le bas de la caméra, faute d'autre place sûre.
                        if let Some(r) = it.rect.filter(|_| !(cam && f == Format::Vertical)) {
                            assert!(!overlaps(g, r), "{} / {} : objectif sur « {} »", p.meta.id, sc.name, it.source);
                        }
                    }
                }
                assert!(!sizes.is_empty() && sizes.windows(2).all(|w| w[0] == w[1]), "une source Navigateur = une taille");
                assert!(preview(&p).iter().all(|v| v.goal.is_some()));
            }
        }
        let rem = |v: f64| (v * 10.0).round() / 10.0;
        for (css, r) in [(include_str!("../../../templates/overlays/relax-deluxe/theme.css"), RELAX_TALK_SCREEN), (include_str!("../../../templates/overlays/black-white/theme.css"), INK_TALK_SCREEN), (include_str!("../../../templates/overlays/black-white/theme.css"), INK_TALK_CHAT_BOX), (include_str!("../../../templates/overlays/team-ngp/theme.css"), INK_TALK_SCREEN), (include_str!("../../../templates/overlays/team-ngp/theme.css"), INK_TALK_CHAT_BOX), (include_str!("../../../templates/overlays/girly/theme.css"), INK_TALK_SCREEN), (include_str!("../../../templates/overlays/girly/theme.css"), INK_TALK_CHAT_BOX)] {
            let want = format!("left: {}rem; top: {}rem; width: {}rem; height: {}rem;", rem(r[0] * 192.0), rem(r[1] * 108.0), rem(r[2] * 192.0), rem(r[3] * 108.0));
            assert!(css.contains(&want), "theme.css .jc-* ≠ {want}");
        }
    }
}
