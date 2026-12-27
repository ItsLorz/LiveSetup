//! Raccourcis globaux du Streamdeck : une scène par touche (F1 à F5), caméra (F9),
//! micro (F10). Ce module décrit les touches ; l'écoute elle-même est dans [`crate::keywatch`].
//!
//! Format texte lisible, stocké dans `config.toml` et dans les fichiers `.livesetup` :
//!
//! | Texte | Touche |
//! |---|---|
//! | `F9`, `F13`, `M`, `1`, `Insert`, `PageUp`, `MediaPlayPause`… | clavier standard et multimédia |
//! | `Num4`, `NumPlus`, `NumEnter`… | pavé numérique, que Verr Num soit allumé ou non |
//! | `Ctrl+Shift+M`, `AltGr+E` | combinaisons |
//! | `Mouse4`, `Mouse5` | boutons latéraux de la souris |
//! | `G1`…`G18`, `MR`, `M1`…`M3` | touches macro Corsair (rapport HID) |
//! | `OemDE`, `VkE8`, `ScanE05D` | touche sans nom : code virtuel ou code matériel |
//! | `HID-…` | touche macro d'une autre marque, apprise à la capture |
//!
//! Un texte vide = action sans touche.
//!
//! **Aucune touche n'est refusée** (sauf Échap seule, qui annule la capture). Une touche de frappe
//! seule (lettre, chiffre, Espace…) donne un avertissement, voir [`warning`].

use serde::{Deserialize, Serialize};

/// `MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT`, `MOD_WIN` (winuser.h) ✅.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
/// Interne à LiveSetup. Windows voit AltGr comme Ctrl+Alt ; le confondre avec un vrai Ctrl+Alt
/// volerait `@`, `#` ou `€` sur un clavier français.
pub const MOD_ALTGR: u32 = 0x100;
/// `MOD_NOREPEAT` : une seule notification si la touche reste enfoncée ✅ (Windows 7+).
pub const MOD_NOREPEAT: u32 = 0x4000;

pub const CORSAIR_VID: u16 = 0x1B1C;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(from = "Raw")]
pub struct Hotkeys {
    /// Raccourcis actifs (écoutés par le daemon quand OBS est ouvert).
    pub enabled: bool,
    /// `true` : la touche est réservée à LiveSetup. `false` : le jeu la reçoit aussi.
    pub consume: bool,
    pub starting: String,
    pub game: String,
    pub just_chatting: String,
    pub pause_scene: String,
    pub ending: String,
    /// Coupe / rétablit la caméra et son cadre (`pause` jusqu'à la v1.5 : la touche choisie est gardée).
    pub camera: String,
    /// Coupe / rétablit le micro.
    pub mute: String,
}

/// Forme lue : un champ absent n'est pas un champ vide. Une config de la v1.0 (deux touches
/// seulement) reçoit F1 à F5, sauf une touche que l'utilisateur emploie déjà.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct Raw {
    enabled: Option<bool>,
    consume: Option<bool>,
    starting: Option<String>,
    game: Option<String>,
    just_chatting: Option<String>,
    pause_scene: Option<String>,
    ending: Option<String>,
    #[serde(alias = "pause")]
    camera: Option<String>,
    mute: Option<String>,
}

impl From<Raw> for Hotkeys {
    fn from(r: Raw) -> Self {
        let given = [r.starting, r.game, r.just_chatting, r.pause_scene, r.ending, r.camera, r.mute];
        let used: Vec<Binding> = given.iter().flatten().filter_map(|t| parse(t).ok()).collect();
        let mut h = Hotkeys { enabled: r.enabled.unwrap_or(true), consume: r.consume.unwrap_or(true), ..Hotkeys::default() };
        for (a, text) in Action::ALL.into_iter().zip(given) {
            let v = text.unwrap_or_else(|| if parse(h.get(a)).is_ok_and(|b| used.contains(&b)) { String::new() } else { h.get(a).to_string() });
            h.set(a, v);
        }
        h
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys {
            enabled: true,
            consume: true,
            starting: "F1".into(),
            game: "F2".into(),
            just_chatting: "F3".into(),
            pause_scene: "F4".into(),
            ending: "F5".into(),
            camera: "F9".into(),
            mute: "F10".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Starting,
    Game,
    JustChatting,
    PauseScene,
    Ending,
    Camera,
    Mute,
}

impl Action {
    pub const ALL: [Action; 7] = [Action::Starting, Action::Game, Action::JustChatting, Action::PauseScene, Action::Ending, Action::Camera, Action::Mute];

    /// Identifiant passé à `RegisterHotKey` (et rendu dans `WM_HOTKEY.wParam`).
    pub fn id(self) -> i32 {
        Action::ALL.iter().position(|a| *a == self).unwrap_or(0) as i32 + 1
    }
    pub fn from_id(id: usize) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() as usize == id)
    }
    /// Nom du champ dans la config.
    pub fn key(self) -> &'static str {
        match self {
            Action::Starting => "starting",
            Action::Game => "game",
            Action::JustChatting => "just_chatting",
            Action::PauseScene => "pause_scene",
            Action::Ending => "ending",
            Action::Camera => "camera",
            Action::Mute => "mute",
        }
    }
    pub fn from_key(key: &str) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.key() == key)
    }
    pub fn label(self) -> &'static str {
        match self {
            Action::Starting => "Starting Soon",
            Action::Game => "Scène Jeu",
            Action::JustChatting => "Just Chatting",
            Action::PauseScene => "Pause (scène)",
            Action::Ending => "Fin du live",
            Action::Camera => "Couper / rétablir la caméra",
            Action::Mute => "Couper / rétablir le micro",
        }
    }
    /// Passe directement sur une scène (par opposition à une bascule).
    pub fn is_scene(self) -> bool {
        !matches!(self, Action::Camera | Action::Mute)
    }
}

/// Emplacement d'une touche dans un rapport HID.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spot {
    /// Usage déclaré par l'appareil (Consumer Control…).
    Usage(u16),
    /// Rapport propriétaire : identifiant du rapport, octet, bits.
    Bit { report: u8, byte: u8, mask: u8 },
}

/// Touche macro apprise à la capture : modèle d'appareil, collection HID et emplacement. Le numéro
/// de série n'en fait pas partie : la config reste valable avec un autre exemplaire du clavier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HidKey {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
    pub spot: Spot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// Code virtuel Windows. Entrée du pavé numérique = [`NUM_ENTER`].
    Vk(u16),
    /// Touche étendue sans code virtuel : code matériel (0xE000 = préfixe étendu).
    Scan(u16),
    /// 4 ou 5.
    Mouse(u8),
    /// Touche macro Corsair : numéro de touche dans le rapport HID (120 = G1).
    Corsair(u8),
    Hid(HidKey),
}

pub const NUM_ENTER: u16 = 0x10D;
const ESCAPE: u16 = 0x1B;

/// Numéros de touche du protocole Corsair (source : pilote libre ckb-next et `hid-corsair` de Linux).
const CORSAIR: [(&str, u8); 22] = [
    ("G1", 120), ("G2", 121), ("G3", 122), ("G4", 123), ("G5", 124), ("G6", 125), ("G7", 126), ("G8", 127), ("G9", 128), ("G10", 129),
    ("G11", 136), ("G12", 137), ("G13", 138), ("G14", 139), ("G15", 140), ("G16", 141), ("G17", 142), ("G18", 143),
    ("MR", 132), ("M1", 133), ("M2", 134), ("M3", 135),
];

/// (code virtuel, nom enregistré, nom affiché, touche de frappe) — codes de winuser.h ✅.
const NAMED: [(u16, &str, &str, bool); 56] = [
    (0x13, "Pause", "Pause", false),
    (0x2D, "Insert", "Inser", false),
    (0x2E, "Delete", "Suppr", true),
    (0x24, "Home", "Début", false),
    (0x23, "End", "Fin", false),
    (0x21, "PageUp", "Page préc.", false),
    (0x22, "PageDown", "Page suiv.", false),
    (0x25, "Left", "Flèche gauche", true),
    (0x26, "Up", "Flèche haut", true),
    (0x27, "Right", "Flèche droite", true),
    (0x28, "Down", "Flèche bas", true),
    (0x91, "ScrollLock", "Arrêt défil.", false),
    (0x90, "NumLock", "Verr Num", false),
    (0x14, "CapsLock", "Verr Maj", true),
    (0x2C, "PrintScreen", "Impr. écran", false),
    (0x5D, "Menu", "Menu", false),
    (0x09, "Tab", "Tab", true),
    (0x0D, "Enter", "Entrée", true),
    (0x08, "Backspace", "Retour arrière", true),
    (0x20, "Space", "Espace", true),
    (0x0C, "Clear", "Effacer", false),
    (0x5F, "Sleep", "Veille", false),
    (0x6A, "NumMultiply", "Num*", false),
    (0x6B, "NumPlus", "Num+", false),
    (0x6C, "NumSeparator", "Num séparateur", false),
    (0x6D, "NumMinus", "Num-", false),
    (0x6E, "NumDecimal", "Num.", false),
    (0x6F, "NumDivide", "Num/", false),
    (NUM_ENTER, "NumEnter", "Num Entrée", false),
    (0xA6, "BrowserBack", "Navigateur : précédent", false),
    (0xA7, "BrowserForward", "Navigateur : suivant", false),
    (0xA8, "BrowserRefresh", "Navigateur : actualiser", false),
    (0xA9, "BrowserStop", "Navigateur : arrêter", false),
    (0xAA, "BrowserSearch", "Navigateur : rechercher", false),
    (0xAB, "BrowserFavorites", "Navigateur : favoris", false),
    (0xAC, "BrowserHome", "Navigateur : accueil", false),
    (0xAD, "VolumeMute", "Son coupé", false),
    (0xAE, "VolumeDown", "Volume -", false),
    (0xAF, "VolumeUp", "Volume +", false),
    (0xB0, "MediaNext", "Piste suivante", false),
    (0xB1, "MediaPrevious", "Piste précédente", false),
    (0xB2, "MediaStop", "Stop (média)", false),
    (0xB3, "MediaPlayPause", "Lecture / Pause", false),
    (0xB4, "LaunchMail", "Touche Courrier", false),
    (0xB5, "LaunchMedia", "Touche Média", false),
    (0xB6, "LaunchApp1", "Touche Ordinateur", false),
    (0xB7, "LaunchApp2", "Touche Calculatrice", false),
    (0x29, "Select", "Sélection", false),
    (0x2A, "Print", "Imprimer", false),
    (0x2B, "Execute", "Exécuter", false),
    (0x2F, "Help", "Aide", false),
    (0xF6, "Attn", "Attn", false),
    (0xF7, "CrSel", "CrSel", false),
    (0xF8, "ExSel", "ExSel", false),
    (0xFA, "Play", "Play", false),
    (0xFB, "Zoom", "Zoom", false),
];

/// Touches de ponctuation : leur caractère dépend du clavier (² ^ $ ù * < …).
fn is_oem(vk: u16) -> bool {
    matches!(vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE1..=0xE4)
}

impl Key {
    /// Sert à écrire ou à se déplacer dans un texte.
    pub fn is_typing(self) -> bool {
        match self {
            Key::Vk(v @ 0x30..=0x5A) => v <= 0x39 || v >= 0x41,
            Key::Vk(v) => is_oem(v) || NAMED.iter().any(|n| n.0 == v && n.3),
            _ => false,
        }
    }

    /// Touche en plus du clavier normal : reconnue même si Maj ou Ctrl est tenu (courir, s'accroupir).
    fn is_extra(self) -> bool {
        !matches!(self, Key::Vk(v) if !(0x7C..=0x87).contains(&v))
    }

    /// Numéro Corsair d'une vraie touche macro ?
    pub(crate) fn known(self) -> bool {
        matches!(self, Key::Corsair(i) if CORSAIR.iter().any(|c| c.1 == i))
    }

    fn name(self) -> String {
        match self {
            Key::Vk(v @ 0x70..=0x87) => format!("F{}", v - 0x6F),
            Key::Vk(v @ 0x60..=0x69) => format!("Num{}", v - 0x60),
            Key::Vk(v) if (0x30..=0x39).contains(&v) || (0x41..=0x5A).contains(&v) => (v as u8 as char).to_string(),
            Key::Vk(v) => match NAMED.iter().find(|n| n.0 == v) {
                Some(n) => n.1.into(),
                None if is_oem(v) => format!("Oem{v:02X}"),
                None => format!("Vk{v:02X}"),
            },
            Key::Scan(s) => format!("Scan{s:04X}"),
            Key::Mouse(n) => format!("Mouse{n}"),
            Key::Corsair(i) => CORSAIR.iter().find(|c| c.1 == i).map(|c| c.0.to_string()).unwrap_or_default(),
            Key::Hid(h) => {
                let spot = match h.spot {
                    Spot::Usage(u) => format!("U{u:04X}"),
                    Spot::Bit { report, byte, mask } => format!("R{report:02X}-B{byte:02X}-M{mask:02X}"),
                };
                format!("HID-{:04X}-{:04X}-{:04X}-{:04X}-{spot}", h.vid, h.pid, h.page, h.usage)
            }
        }
    }

    fn label(self) -> String {
        match self {
            Key::Vk(v) if is_oem(v) => oem_char(v).map(|c| c.to_string()).unwrap_or_else(|| self.name()),
            Key::Vk(v) => match NAMED.iter().find(|n| n.0 == v) {
                Some(n) => n.2.into(),
                None if matches!(v, 0x30..=0x5A | 0x60..=0x69 | 0x70..=0x87) => self.name(),
                None => format!("Touche spéciale {v:02X}"),
            },
            Key::Scan(s) => format!("Touche spéciale {s:04X}"),
            Key::Mouse(n) => format!("Souris {n}"),
            Key::Corsair(_) => self.name(),
            Key::Hid(h) => {
                let brand = brand(h.vid);
                match h.spot {
                    Spot::Usage(u) => format!("Touche multimédia {brand} {u:03X}"),
                    Spot::Bit { byte, mask, .. } => format!("Touche macro {brand} {byte}.{}", mask.trailing_zeros()),
                }
            }
        }
    }
}

fn brand(vid: u16) -> &'static str {
    match vid {
        CORSAIR_VID => "Corsair",
        0x046D => "Logitech",
        0x1532 => "Razer",
        0x1038 => "SteelSeries",
        0x0951 | 0x03F0 => "HyperX",
        0x0B05 => "ASUS",
        0x1E7D => "Roccat",
        0x3434 => "Keychron",
        _ => "HID",
    }
}

/// Caractère d'une touche de ponctuation sur le clavier actuel.
#[cfg(windows)]
fn oem_char(vk: u16) -> Option<char> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_CHAR};
    // ✅ MapVirtualKeyW(MAPVK_VK_TO_CHAR) ; le bit de poids fort signale une touche morte (^).
    let c = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF_FFFF;
    char::from_u32(c).filter(|c| !c.is_control() && !c.is_whitespace())
}

#[cfg(not(windows))]
fn oem_char(_: u16) -> Option<char> {
    None
}

fn hex(s: &str, digits: usize) -> Option<u16> {
    (s.len() == digits && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u16::from_str_radix(s, 16).ok()).flatten()
}

fn parse_hid(n: &str) -> Option<Key> {
    let p: Vec<&str> = n.strip_prefix("HID-")?.split('-').collect();
    let spot = match p.get(4..)? {
        [u] => Spot::Usage(hex(u.strip_prefix('U')?, 4)?),
        [r, b, m] => Spot::Bit { report: hex(r.strip_prefix('R')?, 2)? as u8, byte: hex(b.strip_prefix('B')?, 2)? as u8, mask: hex(m.strip_prefix('M')?, 2)? as u8 },
        _ => return None,
    };
    if matches!(spot, Spot::Bit { mask: 0, .. } | Spot::Usage(0)) {
        return None;
    }
    Some(Key::Hid(HidKey { vid: hex(p[0], 4)?, pid: hex(p[1], 4)?, page: hex(p[2], 4)?, usage: hex(p[3], 4)?, spot }))
}

fn parse_key(name: &str) -> Option<Key> {
    let n = name.to_ascii_uppercase();
    let number = |prefix: &str| n.strip_prefix(prefix).filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())).and_then(|d| d.parse::<u16>().ok());
    if let [c] = n.as_bytes() {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(Key::Vk(*c as u16));
        }
    }
    if let Some(f) = number("F") {
        return (1..=24).contains(&f).then_some(Key::Vk(0x6F + f));
    }
    if let Some(d) = number("NUM") {
        return (d <= 9).then_some(Key::Vk(0x60 + d));
    }
    if let Some(b) = number("MOUSE") {
        return (4..=5).contains(&b).then_some(Key::Mouse(b as u8));
    }
    if let Some(c) = CORSAIR.iter().find(|c| c.0 == n) {
        return Some(Key::Corsair(c.1));
    }
    if let Some(k) = NAMED.iter().find(|k| k.1.eq_ignore_ascii_case(&n)) {
        return Some(Key::Vk(k.0));
    }
    if let Some(v) = n.strip_prefix("OEM").or_else(|| n.strip_prefix("VK")).and_then(|h| hex(h, 2)) {
        return (!is_modifier(v) && v > 0x06).then_some(Key::Vk(v));
    }
    if let Some(s) = n.strip_prefix("SCAN").and_then(|h| hex(h, 4)) {
        return Some(Key::Scan(s));
    }
    parse_hid(&n)
}

fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Binding {
    pub mods: u32,
    pub key: Key,
}

const MODS: [(u32, &str); 5] = [(MOD_CONTROL, "Ctrl"), (MOD_ALT, "Alt"), (MOD_ALTGR, "AltGr"), (MOD_SHIFT, "Shift"), (MOD_WIN, "Win")];

impl Binding {
    fn join(self, key: String) -> String {
        MODS.iter().filter(|(f, _)| self.mods & f != 0).map(|(_, n)| n.to_string()).chain([key]).collect::<Vec<_>>().join("+")
    }
    /// Texte enregistré (ordre Ctrl, Alt, AltGr, Shift, Win).
    pub fn text(self) -> String {
        self.join(self.key.name())
    }
    /// Texte affiché (noms du clavier français).
    pub fn label(self) -> String {
        self.join(self.key.label())
    }

    /// Enregistrement `RegisterHotKey` de secours : (modificateurs, code virtuel).
    ///
    /// Le crochet clavier ne voit pas les touches tapées dans une fenêtre lancée en administrateur ;
    /// `RegisterHotKey`, si. `None` pour les touches qu'il ne sait pas distinguer (Entrée du pavé
    /// numérique, flèches, AltGr) et pour F12 seule, que Windows réserve au débogueur.
    pub fn backup(self) -> Option<(u32, u32)> {
        let Key::Vk(v) = self.key else { return None };
        let clear = matches!(v, 0x13 | 0x20 | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0x70..=0x87 | 0x91 | 0xA6..=0xB7) || is_oem(v);
        let altgr = self.mods & MOD_ALTGR != 0 || self.mods & (MOD_CONTROL | MOD_ALT) == MOD_CONTROL | MOD_ALT && self.key.is_typing();
        (clear && !altgr && !(v == 0x7B && self.mods == 0)).then_some((self.mods, v as u32))
    }
}

/// Analyse `"Ctrl+Shift+F9"`. Erreur en français si le texte ne désigne aucune touche.
pub fn parse(text: &str) -> Result<Binding, String> {
    // Écritures naturelles « Num+ » et « Ctrl+Num+ » : le « + » final est la touche.
    let t = text.trim();
    let plus = t.len() >= 4 && t.is_char_boundary(t.len() - 4) && t[t.len() - 4..].eq_ignore_ascii_case("num+");
    let t = if plus { format!("{}Plus", &t[..t.len() - 1]) } else { t.to_string() };
    let parts: Vec<&str> = t.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    let Some((key, mods)) = parts.split_last() else { return Err("Raccourci vide".into()) };
    let mut m = 0;
    for p in mods {
        m |= match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "altgr" => MOD_ALTGR,
            "shift" | "maj" => MOD_SHIFT,
            "win" => MOD_WIN,
            _ => return Err(format!("Touche de modification inconnue : « {p} »")),
        };
    }
    let key = match *key {
        "Num*" => Key::Vk(0x6A),
        "Num-" => Key::Vk(0x6D),
        "Num." => Key::Vk(0x6E),
        "Num/" => Key::Vk(0x6F),
        k => parse_key(k).ok_or_else(|| format!("Touche inconnue : « {k} »"))?,
    };
    if key == Key::Vk(ESCAPE) {
        return Err("Échap sert à annuler : choisis une autre touche".into());
    }
    Ok(Binding { mods: m, key })
}

/// Forme enregistrée d'un raccourci. Vide = sans touche.
pub fn canonical(text: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    parse(text).map(Binding::text)
}

/// Touche vue par le crochet clavier (`KBDLLHOOKSTRUCT`) → touche LiveSetup. `None` : modificateur ou
/// évènement parasite.
///
/// Pavé numérique : avec Verr Num éteint, Windows envoie « flèche gauche » pour Num4. Le code
/// matériel non étendu lève le doute : Num4 reste Num4 dans les deux cas.
pub fn key_from_hook(vk: u32, scan: u32, extended: bool) -> Option<Key> {
    let vk = vk as u16;
    if is_modifier(vk) || vk == 0xE7 || vk == 0xE5 {
        return None; // modificateur, VK_PACKET (texte injecté), VK_PROCESSKEY (saisie asiatique)
    }
    const PAD: [(u32, u16); 11] = [(0x47, 0x67), (0x48, 0x68), (0x49, 0x69), (0x4B, 0x64), (0x4C, 0x65), (0x4D, 0x66), (0x4F, 0x61), (0x50, 0x62), (0x51, 0x63), (0x52, 0x60), (0x53, 0x6E)];
    if !extended && matches!(vk, 0x0C | 0x21..=0x28 | 0x2D | 0x2E) {
        if let Some(p) = PAD.iter().find(|p| p.0 == scan) {
            return Some(Key::Vk(p.1));
        }
    }
    match vk {
        0x03 => Some(Key::Vk(0x13)), // Ctrl+Pause est envoyé comme « Cancel »
        0x0D if extended => Some(Key::Vk(NUM_ENTER)),
        // Sans code virtuel : touche en plus du clavier, sauf les préfixes fantômes de Pause et Impr. écran.
        0x00 | 0xFF => (!matches!(scan, 0 | 0x1D | 0x2A | 0x36 | 0x45)).then_some(Key::Scan((scan as u16 & 0xFF) | if extended { 0xE000 } else { 0 })),
        v => Some(Key::Vk(v)),
    }
}

/// Action d'une touche pressée. La combinaison exacte d'abord ; une touche macro ou un bouton de souris
/// sans modificateur marche aussi pendant que Maj ou Ctrl est tenu.
pub fn find(keys: &[(Action, Binding)], key: Key, mods: u32) -> Option<Action> {
    let hit = |m: u32| keys.iter().find(|(_, b)| b.key == key && b.mods == m).map(|k| k.0);
    hit(mods).or_else(|| key.is_extra().then(|| hit(0)).flatten())
}

/// Avertissement non bloquant pour une touche gênante, sinon `None`.
pub fn warning(b: Binding, consume: bool) -> Option<String> {
    let label = b.label();
    let Key::Vk(v) = b.key else { return None };
    if b.key.is_typing() && b.mods & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return Some(if consume {
            format!("« {label} » sert à écrire : quand OBS est ouvert, tu ne pourras plus l'utiliser ailleurs (chat, jeu, navigateur).")
        } else {
            format!("« {label} » sert à écrire : chaque appui dans un chat ou un jeu déclenchera aussi l'action.")
        });
    }
    let common = match (b.mods, v) {
        (MOD_ALT, 0x73 | 0x09) => true,                                          // Alt+F4, Alt+Tab
        (MOD_CONTROL, 0x41 | 0x43 | 0x46 | 0x53 | 0x56 | 0x58 | 0x5A) => true, // Ctrl+A C F S V X Z
        (m, _) => m & MOD_WIN != 0,
    };
    common.then(|| format!("« {label} » est déjà un raccourci de Windows ou de tes logiciels."))
}

impl Hotkeys {
    /// Normalise et vérifie les raccourcis : texte reconnu, aucune touche en double.
    pub fn validated(&self) -> Result<Hotkeys, String> {
        let mut out = self.clone();
        let mut seen: Vec<(Action, Binding)> = Vec::new();
        for a in Action::ALL {
            let text = canonical(self.get(a)).map_err(|e| format!("{} : {e}", a.label()))?;
            if let Ok(b) = parse(&text) {
                if let Some((other, _)) = seen.iter().find(|(_, x)| *x == b) {
                    return Err(format!("« {} » est utilisé deux fois : {} et {}", b.label(), other.label(), a.label()));
                }
                seen.push((a, b));
            }
            out.set(a, text);
        }
        Ok(out)
    }

    pub fn get(&self, a: Action) -> &str {
        match a {
            Action::Starting => &self.starting,
            Action::Game => &self.game,
            Action::JustChatting => &self.just_chatting,
            Action::PauseScene => &self.pause_scene,
            Action::Ending => &self.ending,
            Action::Camera => &self.camera,
            Action::Mute => &self.mute,
        }
    }

    pub fn set(&mut self, a: Action, text: String) {
        *match a {
            Action::Starting => &mut self.starting,
            Action::Game => &mut self.game,
            Action::JustChatting => &mut self.just_chatting,
            Action::PauseScene => &mut self.pause_scene,
            Action::Ending => &mut self.ending,
            Action::Camera => &mut self.camera,
            Action::Mute => &mut self.mute,
        } = text;
    }

    /// Autre action qui utilise déjà cette touche.
    pub fn conflict(&self, a: Action, b: Binding) -> Option<Action> {
        Action::ALL.into_iter().find(|o| *o != a && parse(self.get(*o)).is_ok_and(|x| x == b))
    }

    /// Raccourcis à écouter (aucun si désactivés ; une action sans touche est ignorée).
    pub fn bindings(&self) -> Vec<(Action, Binding)> {
        if !self.enabled {
            return Vec::new();
        }
        Action::ALL.into_iter().filter_map(|a| parse(self.get(a)).ok().map(|b| (a, b))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vk(mods: u32, v: u16) -> Binding {
        Binding { mods, key: Key::Vk(v) }
    }

    #[test]
    fn parses_common_bindings() {
        assert_eq!(parse("F9").unwrap(), vk(0, 0x78));
        assert_eq!(parse("f10").unwrap(), vk(0, 0x79));
        assert_eq!(parse("F24").unwrap(), vk(0, 0x87));
        assert_eq!(parse("Ctrl+Shift+M").unwrap(), vk(MOD_CONTROL | MOD_SHIFT, b'M' as u16));
        assert_eq!(parse("Alt+Num5").unwrap(), vk(MOD_ALT, 0x65));
        assert_eq!(parse("Pause").unwrap(), vk(0, 0x13));
        assert_eq!(parse("Ctrl+1").unwrap().key, Key::Vk(b'1' as u16));
        assert_eq!(parse("Mouse4").unwrap().key, Key::Mouse(4));
        assert_eq!(parse("G1").unwrap().key, Key::Corsair(120));
        assert_eq!(parse("g6").unwrap().key, Key::Corsair(125));
        for bad in ["", "Ctrl+", "Hyper+F9", "F25", "F0", "Num10", "Mouse3", "G19", "Escape", "Vk1B", "VkA0", "HID-1B1C", "HID-1B1C-1B2D-FFC0-0002-R03-B10-M00", "é", "Oem"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    /// Le blocage de la v1.0 a disparu : une touche seule est acceptée, avec un avertissement si elle
    /// sert à écrire.
    #[test]
    fn any_lone_key_is_accepted() {
        for t in ["Num4", "Num0", "Num+", "Num-", "Num*", "Num/", "Num.", "F12", "F13", "Insert", "Home", "PageDown", "ScrollLock", "MediaPlayPause", "G1", "Mouse5", "NumEnter"] {
            let b = parse(t).unwrap_or_else(|e| panic!("{t} : {e}"));
            assert_eq!(warning(b, true), None, "{t}");
        }
        for t in ["M", "Shift+M", "Space", "1", "Enter", "OemDE", "AltGr+E", "Left"] {
            assert!(warning(parse(t).unwrap(), true).is_some(), "{t}");
        }
        assert!(warning(parse("Ctrl+M").unwrap(), true).is_none());
        assert!(warning(parse("Alt+F4").unwrap(), true).is_some());
        assert_ne!(warning(parse("M").unwrap(), true), warning(parse("M").unwrap(), false));
    }

    #[test]
    fn every_key_survives_a_save() {
        let mut keys: Vec<Key> = (0x07..=0xFE).filter(|v| !is_modifier(*v) && *v != ESCAPE).map(Key::Vk).collect();
        keys.push(Key::Vk(NUM_ENTER));
        keys.extend(CORSAIR.iter().map(|c| Key::Corsair(c.1)));
        keys.extend([Key::Mouse(4), Key::Mouse(5), Key::Scan(0xE05D), Key::Scan(0x7F)]);
        let hid = |spot| Key::Hid(HidKey { vid: 0x046D, pid: 0xC232, page: 0xFF00, usage: 1, spot });
        keys.extend([hid(Spot::Usage(0x183)), hid(Spot::Bit { report: 2, byte: 5, mask: 0x10 })]);
        for key in keys {
            for mods in [0, MOD_CONTROL | MOD_SHIFT, MOD_ALTGR] {
                let b = Binding { mods, key };
                assert_eq!(parse(&b.text()), Ok(b), "{}", b.text());
                assert!(!b.label().is_empty());
            }
        }
        for n in NAMED {
            assert_eq!(NAMED.iter().filter(|x| x.0 == n.0 || x.1.eq_ignore_ascii_case(n.1)).count(), 1, "{}", n.1);
        }
    }

    #[test]
    fn numpad_does_not_depend_on_numlock() {
        assert_eq!(key_from_hook(0x64, 0x4B, false), Some(Key::Vk(0x64)), "Verr Num allumé");
        assert_eq!(key_from_hook(0x25, 0x4B, false), Some(Key::Vk(0x64)), "Verr Num éteint");
        assert_eq!(key_from_hook(0x25, 0x4B, true), Some(Key::Vk(0x25)), "vraie flèche gauche");
        assert_eq!(key_from_hook(0x0C, 0x4C, false), Some(Key::Vk(0x65)));
        assert_eq!(key_from_hook(0x2E, 0x53, false), Some(Key::Vk(0x6E)));
        assert_eq!(key_from_hook(0x0D, 0x1C, true), Some(Key::Vk(NUM_ENTER)));
        assert_eq!(key_from_hook(0x0D, 0x1C, false), Some(Key::Vk(0x0D)));
        assert_eq!(key_from_hook(0x03, 0x46, true), Some(Key::Vk(0x13)), "Ctrl+Pause");
        assert_eq!(key_from_hook(0xFF, 0x5D, true), Some(Key::Scan(0xE05D)));
        assert_eq!(key_from_hook(0xFF, 0x2A, true), None, "préfixe fantôme d'Impr. écran");
        for m in [0x10, 0x11, 0x12, 0x5B, 0xA0, 0xA5] {
            assert_eq!(key_from_hook(m, 0x1D, false), None);
        }
    }

    #[test]
    fn combinations_are_exact_except_for_macro_keys() {
        let h = Hotkeys { game: "G2".into(), pause_scene: "F4".into(), mute: "Mouse4".into(), ending: "Ctrl+G2".into(), ..Default::default() };
        let k = h.bindings();
        assert_eq!(find(&k, Key::Vk(0x73), 0), Some(Action::PauseScene));
        assert_eq!(find(&k, Key::Vk(0x73), MOD_ALT), None, "Alt+F4 ferme le jeu, rien d'autre");
        assert_eq!(find(&k, Key::Corsair(121), MOD_SHIFT), Some(Action::Game), "Maj tenu pour courir");
        assert_eq!(find(&k, Key::Corsair(121), MOD_CONTROL), Some(Action::Ending), "combinaison exacte d'abord");
        assert_eq!(find(&k, Key::Mouse(4), MOD_CONTROL), Some(Action::Mute));
        assert_eq!(find(&k, Key::Mouse(5), 0), None);
    }

    #[test]
    fn backup_registration_never_steals_another_key() {
        assert_eq!(parse("F9").unwrap().backup(), Some((0, 0x78)));
        assert_eq!(parse("Ctrl+Shift+M").unwrap().backup(), Some((MOD_CONTROL | MOD_SHIFT, 0x4D)));
        for t in ["F12", "NumEnter", "Home", "G1", "Mouse4", "AltGr+E", "Ctrl+Alt+E", "ScanE05D"] {
            assert_eq!(parse(t).unwrap().backup(), None, "{t}");
        }
    }

    #[test]
    fn canonical_form_and_duplicates() {
        assert_eq!(canonical("shift+ctrl+m").unwrap(), "Ctrl+Shift+M");
        assert_eq!(canonical("alt+num5").unwrap(), "Alt+Num5");
        assert_eq!(canonical("ctrl+num+").unwrap(), "Ctrl+NumPlus");
        assert_eq!(canonical("pageup").unwrap(), "PageUp");
        assert_eq!(canonical("  ").unwrap(), "");
        assert_eq!(parse("NumPlus").unwrap().label(), "Num+");
        let h = Hotkeys { mute: "f9".into(), ..Default::default() };
        assert!(h.validated().unwrap_err().contains("deux fois"));
        let h = Hotkeys { camera: "ctrl+f9".into(), game: String::new(), ending: String::new(), ..Default::default() };
        let v = h.validated().unwrap();
        assert_eq!((v.camera.as_str(), v.game.as_str()), ("Ctrl+F9", ""), "deux actions sans touche ne sont pas un doublon");
        assert_eq!(v.bindings().len(), 5);
        assert_eq!(v.conflict(Action::Game, parse("F1").unwrap()), Some(Action::Starting));
        assert_eq!(v.conflict(Action::Starting, parse("F1").unwrap()), None);
        assert_eq!(Hotkeys::default().bindings().len(), 7);
        assert!(Hotkeys { enabled: false, ..Default::default() }.bindings().is_empty());
        for a in Action::ALL {
            assert_eq!((Action::from_id(a.id() as usize), Action::from_key(a.key())), (Some(a), Some(a)));
        }
    }

    #[test]
    fn old_settings_get_scene_keys_without_conflict() {
        let old: Hotkeys = toml::from_str("enabled = true\npause = \"F9\"\nmute = \"F10\"").unwrap();
        assert_eq!(old, Hotkeys::default());
        let old: Hotkeys = toml::from_str("pause = \"f3\"\nmute = \"Ctrl+M\"").unwrap();
        assert_eq!((old.game.as_str(), old.just_chatting.as_str(), old.camera.as_str()), ("F2", "", "f3"), "F3 déjà prise : gardée pour la caméra");
        assert!(old.validated().is_ok());
        // Une touche effacée le reste.
        let h = Hotkeys { game: String::new(), consume: false, ..Default::default() };
        let back: Hotkeys = toml::from_str(&toml::to_string(&h).unwrap()).unwrap();
        assert_eq!(back, h);
        assert!(toml::from_str::<Hotkeys>("inconnu = 1").is_err());
    }
}
