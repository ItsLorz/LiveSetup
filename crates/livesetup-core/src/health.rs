//! Santé du stream à partir des compteurs obs-websocket (deltas entre deux relevés).
//!
//! - Réseau : `GetStreamStatus.outputSkippedFrames / outputTotalFrames` (images perdues
//!   par la sortie RTMP) + `outputCongestion` (0..1).
//! - Encodage : `GetStats.outputSkippedFrames / outputTotalFrames` (encodeur en retard).
//! - Rendu : `GetStats.renderSkippedFrames / renderTotalFrames` (GPU saturé, souvent le jeu).
//!
//! VERIFY(OBS) : sémantique exacte des compteurs sur OBS 33 / obs-websocket 5.x.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Warn,
    Critical,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Sample {
    pub net_skipped: u64,
    pub net_total: u64,
    pub enc_skipped: u64,
    pub enc_total: u64,
    pub render_skipped: u64,
    pub render_total: u64,
    pub congestion: f64,
}

impl Sample {
    pub fn from_json(stream: &Value, stats: &Value) -> Self {
        let u = |v: &Value, k: &str| v[k].as_u64().unwrap_or(0);
        Sample {
            net_skipped: u(stream, "outputSkippedFrames"),
            net_total: u(stream, "outputTotalFrames"),
            enc_skipped: u(stats, "outputSkippedFrames"),
            enc_total: u(stats, "outputTotalFrames"),
            render_skipped: u(stats, "renderSkippedFrames"),
            render_total: u(stats, "renderTotalFrames"),
            congestion: stream["outputCongestion"].as_f64().unwrap_or(0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub net_pct: f64,
    pub enc_pct: f64,
    pub render_pct: f64,
    pub congestion: f64,
    pub level: Level,
}

/// Cause dominante d'un problème, traduite pour un débutant (Streamdeck, infobulle du daemon).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cause {
    None,
    Network,
    Encoder,
    Render,
}

impl Report {
    pub fn cause(&self) -> Cause {
        if self.level == Level::Ok {
            return Cause::None;
        }
        let net = self.net_pct.max(if self.congestion >= 0.6 { 100.0 * self.congestion } else { 0.0 });
        if net >= self.enc_pct && net >= self.render_pct {
            Cause::Network
        } else if self.enc_pct >= self.render_pct {
            Cause::Encoder
        } else {
            Cause::Render
        }
    }

    /// (titre, conseil) en français simple.
    pub fn human(&self) -> (&'static str, &'static str) {
        match self.cause() {
            Cause::None => ("Stream en bonne santé", "Image et connexion stables."),
            Cause::Network => ("Connexion internet instable", "Des images n'arrivent pas à Twitch : coupe les téléchargements, passe en câble, ou relance le test de connexion (débit adapté)."),
            Cause::Encoder => ("Encodage surchargé", "La carte graphique n'arrive pas à suivre : ferme les applis lourdes ou baisse la qualité du jeu."),
            Cause::Render => ("PC surchargé par le jeu", "OBS manque de temps pour dessiner l'image : limite les i/s du jeu (ex. 144) ou baisse ses graphismes."),
        }
    }

    pub fn summary(&self) -> String {
        let mut s = format!("pertes réseau {:.1} % · encodage {:.1} % · rendu {:.1} %", self.net_pct, self.enc_pct, self.render_pct);
        if self.congestion > 0.5 {
            s.push_str(&format!(" · congestion {:.0} %", self.congestion * 100.0));
        }
        s
    }
}

#[derive(Debug, Default)]
pub struct Health {
    prev: Option<Sample>,
}

fn pct(skipped: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        skipped as f64 * 100.0 / total as f64
    }
}

impl Health {
    pub fn reset(&mut self) {
        self.prev = None;
    }

    /// Ajoute un relevé ; renvoie le rapport sur l'intervalle écoulé (None au premier relevé).
    pub fn update(&mut self, s: Sample) -> Option<Report> {
        let prev = self.prev.replace(s)?;
        // Compteurs remis à zéro (nouveau stream) : on repart de ce relevé.
        if s.net_total < prev.net_total || s.enc_total < prev.enc_total || s.render_total < prev.render_total {
            return None;
        }
        let r = Report {
            net_pct: pct(s.net_skipped - prev.net_skipped.min(s.net_skipped), s.net_total - prev.net_total),
            enc_pct: pct(s.enc_skipped - prev.enc_skipped.min(s.enc_skipped), s.enc_total - prev.enc_total),
            render_pct: pct(s.render_skipped - prev.render_skipped.min(s.render_skipped), s.render_total - prev.render_total),
            congestion: s.congestion,
            level: Level::Ok,
        };
        let worst = r.net_pct.max(r.enc_pct).max(r.render_pct);
        let level = if worst >= 5.0 || r.congestion >= 0.9 {
            Level::Critical
        } else if worst >= 1.0 || r.congestion >= 0.6 {
            Level::Warn
        } else {
            Level::Ok
        };
        Some(Report { level, ..r })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deltas_and_levels() {
        let mut h = Health::default();
        let s = |net_skipped, net_total, enc_skipped, enc_total| Sample { net_skipped, net_total, enc_skipped, enc_total, render_skipped: 0, render_total: net_total, congestion: 0.0 };
        assert!(h.update(s(100, 10_000, 0, 10_000)).is_none());
        let r = h.update(s(100, 10_120, 0, 10_120)).unwrap();
        assert_eq!(r.level, Level::Ok);
        let r = h.update(s(103, 10_240, 0, 10_240)).unwrap(); // 3/120 = 2.5 %
        assert_eq!(r.level, Level::Warn);
        let r = h.update(s(103, 10_360, 12, 10_360)).unwrap(); // encodage 10 %
        assert_eq!(r.level, Level::Critical);
        assert!(h.update(s(0, 50, 0, 50)).is_none(), "nouveau stream : compteurs repartis de zéro");
    }

    #[test]
    fn cause_names_the_worst_counter() {
        let r = |net_pct, enc_pct, render_pct, congestion| {
            let worst: f64 = f64::max(net_pct, f64::max(enc_pct, render_pct));
            let level = if worst >= 1.0 || congestion >= 0.6 { Level::Warn } else { Level::Ok };
            Report { net_pct, enc_pct, render_pct, congestion, level }
        };
        assert_eq!(r(0.0, 0.0, 0.0, 0.0).cause(), Cause::None);
        assert_eq!(r(3.0, 0.5, 0.0, 0.0).cause(), Cause::Network);
        assert_eq!(r(0.0, 0.0, 0.0, 0.8).cause(), Cause::Network, "congestion seule = réseau");
        assert_eq!(r(0.2, 4.0, 1.0, 0.0).cause(), Cause::Encoder);
        assert_eq!(r(0.0, 0.0, 7.0, 0.0).cause(), Cause::Render);
        assert_eq!(r(0.0, 0.0, 7.0, 0.0).human().0, "PC surchargé par le jeu");
    }
}
