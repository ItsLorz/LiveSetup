//! Évaluation pure des règles Auto-Context (sans E/S ⇒ testable) + anti-rebond.

use livesetup_core::preset::Rule;
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub struct Observed<'a> {
    pub foreground_exe: Option<&'a str>,
    pub foreground_title: Option<&'a str>,
    /// Exécutables en cours (minuscules). `None` si non calculé (aucune règle `process_running`).
    pub running: Option<&'a HashSet<String>>,
}

pub fn matches(rule: &Rule, o: &Observed) -> bool {
    let w = &rule.when;
    if w.always {
        return true;
    }
    let fg = o.foreground_exe.map(str::to_lowercase);
    let title = o.foreground_title.map(str::to_lowercase);
    (!w.process_running.is_empty() && o.running.is_some_and(|r| w.process_running.iter().any(|p| r.contains(&p.to_lowercase()))))
        || (!w.foreground_exe.is_empty() && fg.as_ref().is_some_and(|f| w.foreground_exe.iter().any(|p| p.eq_ignore_ascii_case(f))))
        || (!w.window_title_contains.is_empty() && title.as_ref().is_some_and(|t| w.window_title_contains.iter().any(|p| t.contains(&p.to_lowercase()))))
}

/// Règle gagnante : priorité la plus haute, puis ordre de déclaration.
pub fn select<'a>(rules: &'a [Rule], o: &Observed) -> Option<&'a Rule> {
    let mut best: Option<&Rule> = None;
    for r in rules {
        if matches(r, o) && best.is_none_or(|b| r.priority > b.priority) {
            best = Some(r);
        }
    }
    best
}

pub fn needs_process_list(rules: &[Rule]) -> bool {
    rules.iter().any(|r| !r.when.process_running.is_empty())
}

/// Anti-rebond : un nouveau contexte n'est appliqué qu'après être resté stable `delay`.
/// Évite les bascules intempestives (chargement d'un jeu, Alt-Tab rapide, popup).
#[derive(Debug, Default)]
pub struct Debouncer {
    pub current: Option<String>,
    pending: Option<(String, Instant)>,
}

impl Debouncer {
    /// Retourne `Some(nom)` quand il faut appliquer la règle `nom` maintenant.
    pub fn update(&mut self, desired: Option<&str>, now: Instant, delay: Duration) -> Option<String> {
        let Some(d) = desired else {
            self.pending = None;
            return None;
        };
        if self.current.as_deref() == Some(d) {
            self.pending = None;
            return None;
        }
        match &self.pending {
            Some((p, since)) if p == d => {
                if now.duration_since(*since) >= delay {
                    self.pending = None;
                    self.current = Some(d.to_string());
                    return Some(d.to_string());
                }
            }
            _ => self.pending = Some((d.to_string(), now)),
        }
        None
    }

    /// Délai restant avant qu'un contexte en attente ne mûrisse (pour dimensionner l'attente).
    pub fn remaining(&self, now: Instant, delay: Duration) -> Option<Duration> {
        self.pending.as_ref().map(|(_, since)| delay.saturating_sub(now.duration_since(*since)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use livesetup_core::preset::{self, When};

    fn rule(name: &str, prio: i32, when: When) -> Rule {
        Rule { name: name.into(), priority: prio, when, scene: None, mute: vec![], unmute: vec![], volume_db: Default::default() }
    }

    #[test]
    fn process_rule_survives_alt_tab() {
        let rules = vec![
            rule("jeu", 100, When { process_running: vec!["cs2.exe".into()], ..Default::default() }),
            rule("bureau", 0, When { always: true, ..Default::default() }),
        ];
        let running: HashSet<String> = ["cs2.exe".to_string(), "discord.exe".to_string()].into();
        let o = Observed { foreground_exe: Some("Discord.exe"), foreground_title: None, running: Some(&running) };
        assert_eq!(select(&rules, &o).unwrap().name, "jeu");
        let none: HashSet<String> = HashSet::new();
        let o = Observed { foreground_exe: Some("explorer.exe"), foreground_title: None, running: Some(&none) };
        assert_eq!(select(&rules, &o).unwrap().name, "bureau");
    }

    #[test]
    fn foreground_and_title_are_case_insensitive() {
        let r = rule("nav", 1, When { foreground_exe: vec!["Chrome.exe".into()], window_title_contains: vec!["Twitch".into()], ..Default::default() });
        assert!(matches(&r, &Observed { foreground_exe: Some("chrome.exe"), foreground_title: None, running: None }));
        assert!(matches(&r, &Observed { foreground_exe: Some("x.exe"), foreground_title: Some("Mon TWITCH dashboard"), running: None }));
        assert!(!matches(&r, &Observed { foreground_exe: Some("x.exe"), foreground_title: Some("autre"), running: None }));
    }

    #[test]
    fn builtin_fps_rules_behave() {
        let p = preset::find("fps-competitif", None).unwrap();
        let rules = p.auto_context.unwrap().rules;
        let running: HashSet<String> = ["valorant-win64-shipping.exe".to_string()].into();
        let o = Observed { foreground_exe: Some("VALORANT-Win64-Shipping.exe"), foreground_title: None, running: Some(&running) };
        assert_eq!(select(&rules, &o).unwrap().scene.as_deref(), Some("Jeu"));
    }

    /// Vie privée : aucun style ne met tout l'écran à l'antenne parce qu'un navigateur est au premier plan.
    #[test]
    fn a_browser_never_starts_a_full_screen_scene() {
        for (id, _) in preset::BUILTIN {
            let p = preset::find(id.trim_end_matches(".toml"), None).unwrap();
            let Some(ac) = p.auto_context else { continue };
            for exe in ["chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe"] {
                let o = Observed { foreground_exe: Some(exe), foreground_title: Some("Tableau de bord"), running: None };
                assert!(select(&ac.rules, &o).is_none_or(|r| r.when.always), "{id} : {exe}");
            }
        }
    }

    #[test]
    fn debounce_waits_for_stability() {
        let mut d = Debouncer::default();
        let t0 = Instant::now();
        let delay = Duration::from_millis(2500);
        assert_eq!(d.update(Some("jeu"), t0, delay), None);
        assert_eq!(d.update(Some("bureau"), t0 + Duration::from_millis(1000), delay), None, "flapping → reset");
        assert_eq!(d.update(Some("bureau"), t0 + Duration::from_millis(3000), delay), None);
        assert_eq!(d.update(Some("bureau"), t0 + Duration::from_millis(3600), delay).as_deref(), Some("bureau"));
        assert_eq!(d.update(Some("bureau"), t0 + Duration::from_millis(9000), delay), None, "déjà appliqué");
        assert!(d.remaining(t0, delay).is_none());
    }
}
