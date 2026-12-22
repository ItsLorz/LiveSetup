//! Rapport de support (`livesetup-cli report`), à coller dans une issue GitHub.
//!
//! Versions, carte graphique, réglages généraux et fin du journal. Aucun secret ni identité : pas de
//! nom de périphérique, de pseudo, de chaîne, de scène personnelle ni de mot de passe ; le journal
//! passe par [`scrub`].

use crate::config::UserConfig;
use crate::detect::Detection;
use crate::paths::AppPaths;
use crate::share::looks_secret;
use std::fmt::Write;

const LOG_LINES: usize = 40;

/// Retire d'un texte le dossier et le nom de l'utilisateur Windows, les lignes qui ressemblent à un
/// secret, les adresses et les longues suites de caractères (jetons, identifiants).
pub fn scrub(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        if looks_secret(line) {
            out.push_str("[ligne masquée]\n");
            continue;
        }
        let mut l = line.to_string();
        for (what, by) in [(home, "%USERPROFILE%"), (user, "<utilisateur>")] {
            // Un nom très court se retrouverait au milieu de mots ordinaires.
            if let Some(w) = what.filter(|w| w.chars().count() >= 3) {
                l = replace_ci(&l, w, by);
                l = replace_ci(&l, &w.replace('\\', "/"), by);
            }
        }
        let words: Vec<String> = l.split(' ').map(mask_word).collect();
        out.push_str(&words.join(" "));
        out.push('\n');
    }
    out
}

/// Remplacement insensible à la casse (ASCII), sans découper un caractère accentué.
fn replace_ci(text: &str, what: &str, by: &str) -> String {
    let (lower, w) = (text.to_ascii_lowercase(), what.to_ascii_lowercase());
    let (mut out, mut from) = (String::new(), 0);
    while let Some(i) = lower[from..].find(&w) {
        out.push_str(&text[from..from + i]);
        out.push_str(by);
        from += i + w.len();
    }
    out + &text[from..]
}

fn mask_word(w: &str) -> String {
    if let Some(i) = w.find("://") {
        // Le bus local n'a rien de privé et aide au diagnostic.
        let local = w[i + 3..].starts_with("127.0.0.1");
        return if local && !w.contains('?') { w.into() } else { format!("{}://***", &w[..i]) };
    }
    let run = w.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).map(str::len).max().unwrap_or(0);
    let digits = w.chars().any(|c| c.is_ascii_digit());
    if run >= 20 && digits { "***".into() } else { w.into() }
}

pub fn build(det: &Detection, app: &AppPaths, preset: Option<&str>) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "LiveSetup : {}", env!("CARGO_PKG_VERSION"));
    let obs = match &det.obs {
        Some(o) => o.version.clone().unwrap_or_else(|| "version inconnue".into()),
        None => "non trouvé".into(),
    };
    let _ = writeln!(s, "OBS Studio : {obs} ({})", if det.obs_running.is_empty() { "fermé" } else { "ouvert" });
    let gpus: Vec<&str> = det.gpus.iter().map(|g| g.name.as_str()).collect();
    let _ = writeln!(s, "Carte graphique : {}", if gpus.is_empty() { "inconnue".into() } else { gpus.join(", ") });
    let _ = writeln!(s, "Encodeurs : {}", det.encoders.join(", "));
    let screens: Vec<String> = det.displays.iter().map(|d| format!("{}x{} @ {} Hz", d.width, d.height, d.refresh_hz)).collect();
    let _ = writeln!(s, "Écrans : {}", screens.join(", "));
    let _ = writeln!(s, "Micros / sorties / webcams : {} / {} / {}", det.audio.inputs.len(), det.audio.outputs.len(), det.webcams.len());
    match UserConfig::load(&app.config_file()) {
        Ok(c) => {
            let _ = writeln!(s, "Réglages : {} · {} · look {} · style {}", c.destination, c.format, c.branding.theme, preset.unwrap_or("aucun installé"));
        }
        Err(_) => s.push_str("Réglages : illisibles\n"),
    }
    let _ = writeln!(s, "\nFin du journal ({LOG_LINES} lignes au plus) :");
    match std::fs::read(app.state_dir.join("daemon.log")) {
        Ok(b) => {
            let log = String::from_utf8_lossy(&b);
            let lines: Vec<&str> = log.lines().collect();
            let home = std::env::var("USERPROFILE").ok();
            let user = std::env::var("USERNAME").ok();
            s.push_str(&scrub(&lines[lines.len().saturating_sub(LOG_LINES)..].join("\n"), home.as_deref(), user.as_deref()));
        }
        Err(_) => s.push_str("(pas de journal)\n"),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_removes_identity_and_secrets_but_keeps_the_diagnosis() {
        let log = "2026-12-22T10:00:00Z OBS connecté (33.0.3)\n\
                   ouverture de C:\\Users\\Zoé.K\\AppData\\x.json et c:/users/zoé.k/y\n\
                   bonjour zoé.k\n\
                   clé live_123456789_abcdefghijklmnopqrstuvwxyz refusée\n\
                   widget https://exemple.fr/w/abc?jeton=1\n\
                   jeton a1b2c3d4e5f6a7b8c9d0e1f2 périmé\n\
                   bus des overlays : ws://127.0.0.1:4466/overlay\n\
                   envoi rtmp://live.exemple/app/x";
        let out = scrub(log, Some(r"C:\Users\Zoé.K"), Some("Zoé.K"));
        for leak in ["Zoé", "zoé", "live_1", "abcdefgh", "exemple.fr", "jeton=1", "a1b2c3", "live.exemple"] {
            assert!(!out.contains(leak), "{leak} dans :\n{out}");
        }
        for kept in ["2026-12-22T10:00:00Z OBS connecté (33.0.3)", r"%USERPROFILE%\AppData\x.json", "%USERPROFILE%/y", "<utilisateur>", "ws://127.0.0.1:4466/overlay", "périmé"] {
            assert!(out.contains(kept), "{kept} absent de :\n{out}");
        }
        assert_eq!(out.lines().count(), 8, "une ligne masquée reste comptée");
    }

    #[test]
    fn short_names_do_not_damage_ordinary_words() {
        assert_eq!(scrub("le live demarre", None, Some("le")), "le live demarre\n");
    }
}
