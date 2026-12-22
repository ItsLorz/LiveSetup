//! Raccourcis clavier globaux du Mode Live (F9 = Pause, F10 = Micro par défaut).
//!
//! Format texte lisible, stocké dans `config.toml` et dans les fichiers `.livesetup` :
//! `"F9"`, `"Ctrl+Shift+M"`, `"Alt+Num5"`. Le daemon les enregistre avec `RegisterHotKey`
//! (Win32 ✅) ; Windows réserve alors la touche à LiveSetup tant que le daemon tourne.
//!
//! Garde-fous :
//! - une lettre, un chiffre ou une touche du pavé numérique **seuls** sont refusés (ils seraient
//!   volés à toutes les applications pendant la frappe) : il faut Ctrl, Alt ou Win ;
//! - Shift seul + lettre est refusé pour la même raison (majuscules) ;
//! - les deux actions ne peuvent pas partager la même combinaison ;
//! - F12 seule est refusée : Windows la réserve au débogueur (documentation de `RegisterHotKey`).
//!
//! Limite connue : un jeu qui lit le clavier avec `RIDEV_NOHOTKEYS` (Raw Input) empêche tous les
//! raccourcis globaux tant qu'il est au premier plan. Aucun contournement propre : il faudrait un
//! crochet clavier, que les anti-triches signalent.

use serde::{Deserialize, Serialize};

/// `MOD_ALT`, `MOD_CONTROL`, `MOD_SHIFT`, `MOD_WIN` (winuser.h) ✅.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
/// `MOD_NOREPEAT` : une seule notification si la touche reste enfoncée ✅ (Windows 7+).
pub const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Hotkeys {
    /// Raccourcis actifs (le daemon les enregistre).
    pub enabled: bool,
    /// Bascule scène « Pause » ⇄ scène précédente.
    pub pause: String,
    /// Coupe / rétablit le micro.
    pub mute: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys { enabled: true, pause: "F9".into(), mute: "F10".into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Pause,
    Mute,
}

impl Action {
    pub const ALL: [Action; 2] = [Action::Pause, Action::Mute];
    /// Identifiant passé à `RegisterHotKey` (et rendu dans `WM_HOTKEY.wParam`).
    pub fn id(self) -> i32 {
        match self {
            Action::Pause => 1,
            Action::Mute => 2,
        }
    }
    pub fn from_id(id: usize) -> Option<Action> {
        Action::ALL.into_iter().find(|a| a.id() as usize == id)
    }
    pub fn key(self) -> &'static str {
        match self {
            Action::Pause => "pause",
            Action::Mute => "mute",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    pub mods: u32,
    pub vk: u32,
}

/// Touche → code virtuel (winuser.h ✅). Noms acceptés, insensibles à la casse.
fn vk_of(name: &str) -> Option<(u32, bool)> {
    let n = name.to_ascii_uppercase();
    // (code, « touche de saisie » qui exige un modificateur)
    if let Some(f) = n.strip_prefix('F').and_then(|d| d.parse::<u32>().ok()) {
        return (1..=24).contains(&f).then_some((0x70 + f - 1, false));
    }
    if let Some(d) = n.strip_prefix("NUM").and_then(|d| d.parse::<u32>().ok()) {
        return (d <= 9).then_some((0x60 + d, true));
    }
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some((c as u32, true));
        }
    }
    Some(match n.as_str() {
        "PAUSE" => (0x13, false),
        "INSERT" => (0x2D, false),
        "HOME" => (0x24, false),
        "END" => (0x23, false),
        "PAGEUP" => (0x21, false),
        "PAGEDOWN" => (0x22, false),
        "SCROLLLOCK" => (0x91, false),
        _ => return None,
    })
}

/// Analyse `"Ctrl+Shift+F9"`. Erreur en français si la combinaison est invalide ou dangereuse.
pub fn parse(text: &str) -> Result<Binding, String> {
    let parts: Vec<&str> = text.split('+').map(str::trim).filter(|s| !s.is_empty()).collect();
    let Some((key, mods)) = parts.split_last() else { return Err("Raccourci vide".into()) };
    let mut m = 0;
    for p in mods {
        m |= match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" | "maj" => MOD_SHIFT,
            "win" => MOD_WIN,
            _ => return Err(format!("Touche de modification inconnue : « {p} »")),
        };
    }
    let (vk, typing) = vk_of(key).ok_or_else(|| format!("Touche non prise en charge : « {key} » (F1-F24, lettres, chiffres, Num0-9, Pause, Inser…)"))?;
    if typing && m & (MOD_CONTROL | MOD_ALT | MOD_WIN) == 0 {
        return Err(format!("« {key} » seul gênerait ta frappe : ajoute Ctrl ou Alt (ex. Ctrl+{key})"));
    }
    if vk == 0x7B && m == 0 {
        return Err("F12 est réservée par Windows : choisis une autre touche (F9, F10…)".into());
    }
    Ok(Binding { mods: m, vk })
}

/// Forme canonique (ordre Ctrl, Alt, Shift, Win ; touche en majuscules).
pub fn canonical(text: &str) -> Result<String, String> {
    let b = parse(text)?;
    let key = text.split('+').map(str::trim).rfind(|s| !s.is_empty()).unwrap_or_default();
    let up = key.to_ascii_uppercase();
    let is_f = up.len() > 1 && up.starts_with('F') && up[1..].bytes().all(|c| c.is_ascii_digit());
    let key = match up.as_str() {
        _ if up.len() == 1 || is_f => up.clone(),
        "PAGEUP" => "PageUp".into(),
        "PAGEDOWN" => "PageDown".into(),
        "SCROLLLOCK" => "ScrollLock".into(),
        k if k.starts_with("NUM") => format!("Num{}", &k[3..]),
        k => k[..1].to_string() + &k[1..].to_ascii_lowercase(), // PAUSE → Pause
    };
    let mut out = Vec::new();
    for (flag, name) in [(MOD_CONTROL, "Ctrl"), (MOD_ALT, "Alt"), (MOD_SHIFT, "Shift"), (MOD_WIN, "Win")] {
        if b.mods & flag != 0 {
            out.push(name.to_string());
        }
    }
    out.push(key);
    Ok(out.join("+"))
}

impl Hotkeys {
    /// Normalise et vérifie les deux raccourcis (refuse un doublon).
    pub fn validated(&self) -> Result<Hotkeys, String> {
        let pause = canonical(&self.pause).map_err(|e| format!("Pause : {e}"))?;
        let mute = canonical(&self.mute).map_err(|e| format!("Micro : {e}"))?;
        if parse(&pause)? == parse(&mute)? {
            return Err(format!("« {pause} » est utilisé deux fois : choisis une autre touche pour le micro"));
        }
        Ok(Hotkeys { enabled: self.enabled, pause, mute })
    }

    pub fn get(&self, a: Action) -> &str {
        match a {
            Action::Pause => &self.pause,
            Action::Mute => &self.mute,
        }
    }

    /// Raccourcis à enregistrer (aucun si désactivés ou invalides).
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

    #[test]
    fn parses_common_bindings() {
        assert_eq!(parse("F9").unwrap(), Binding { mods: 0, vk: 0x78 });
        assert_eq!(parse("f10").unwrap(), Binding { mods: 0, vk: 0x79 });
        assert_eq!(parse("Ctrl+Shift+M").unwrap(), Binding { mods: MOD_CONTROL | MOD_SHIFT, vk: b'M' as u32 });
        assert_eq!(parse("Alt+Num5").unwrap(), Binding { mods: MOD_ALT, vk: 0x65 });
        assert_eq!(parse("Pause").unwrap(), Binding { mods: 0, vk: 0x13 });
        assert_eq!(parse("Ctrl+1").unwrap().vk, b'1' as u32);
    }

    #[test]
    fn refuses_keys_that_would_steal_typing() {
        assert!(parse("M").is_err());
        assert!(parse("Shift+M").is_err(), "Shift+lettre = majuscule");
        assert!(parse("Num4").is_err());
        assert!(parse("F25").is_err());
        assert!(parse("F12").is_err() && parse("Ctrl+F12").is_ok(), "F12 seule : réservée par Windows");
        assert!(parse("Ctrl+").is_err());
        assert!(parse("Hyper+F9").is_err());
        assert!(parse("").is_err());
    }

    #[test]
    fn canonical_form_and_duplicates() {
        assert_eq!(canonical("shift+ctrl+m").unwrap(), "Ctrl+Shift+M");
        assert_eq!(canonical("alt+num5").unwrap(), "Alt+Num5");
        assert_eq!(canonical("pageup").unwrap(), "PageUp");
        assert_eq!(canonical("f9").unwrap(), "F9");
        let h = Hotkeys { enabled: true, pause: "F9".into(), mute: "f9".into() };
        assert!(h.validated().is_err());
        let h = Hotkeys { enabled: true, pause: "ctrl+f9".into(), mute: "F10".into() };
        assert_eq!(h.validated().unwrap().pause, "Ctrl+F9");
        assert_eq!(Hotkeys::default().bindings().len(), 2);
        assert!(Hotkeys { enabled: false, ..Default::default() }.bindings().is_empty());
        assert_eq!(Action::from_id(2), Some(Action::Mute));
    }
}
