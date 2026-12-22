//! Cibles de diffusion et configuration du multistream.
//!
//! `multistream.toml` (dossier de données) ne contient **aucune** clé : chaque clé est un
//! secret DPAPI `ms-key-<id>` (voir `livesetup_core::secrets`). Le fichier peut donc être
//! partagé / exporté tel quel ; [`Config::export_shareable`] retire en plus les URL de VPS.

use livesetup_core::paths::AppPaths;
use livesetup_core::{secrets, util, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Pas de multistream : OBS diffuse comme configuré par l'utilisateur.
    #[default]
    Off,
    Relay,
    Restream,
    MultiRtmp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Twitch,
    Youtube,
    Kick,
    Custom,
}

impl Platform {
    /// Serveur d'ingestion par défaut. ✅ documentés par les plateformes ; Kick : aucune URL
    /// fixe (copiée depuis le tableau de bord Kick → « Stream URL »).
    pub fn default_ingest(self) -> Option<&'static str> {
        match self {
            Platform::Twitch => Some("rtmp://live.twitch.tv/app"),
            Platform::Youtube => Some("rtmp://a.rtmp.youtube.com/live2"),
            Platform::Kick | Platform::Custom => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Platform::Twitch => "Twitch",
            Platform::Youtube => "YouTube",
            Platform::Kick => "Kick",
            Platform::Custom => "RTMP personnalisé",
        }
    }
}

/// Flux source d'une cible : 16:9 (OBS principal) ou 9:16 (dock / OBS Vertical).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Feed {
    #[default]
    Horizontal,
    Vertical,
}

impl Feed {
    /// Chemin MediaMTX (`rtmp://hôte/livesetup/<main|vertical>`).
    pub fn path(self) -> &'static str {
        match self {
            Feed::Horizontal => "livesetup/main",
            Feed::Vertical => "livesetup/vertical",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Target {
    pub id: String,
    pub name: String,
    pub platform: Platform,
    /// URL du serveur d'ingestion **sans** la clé (rtmp://, rtmps:// ou srt://).
    pub ingest: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub feed: Feed,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RelayHost {
    #[default]
    Local,
    Vps,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelaySettings {
    #[serde(default)]
    pub host: RelayHost,
    /// VPS : `rtmp://mon-vps.exemple:1935` (sans chemin). Ignoré en local.
    #[serde(default)]
    pub vps_url: String,
    #[serde(default = "rtmp_port")]
    pub rtmp_port: u16,
    #[serde(default = "api_port")]
    pub api_port: u16,
}

fn rtmp_port() -> u16 {
    1935
}
fn api_port() -> u16 {
    9997
}

impl Default for RelaySettings {
    fn default() -> Self {
        RelaySettings { host: RelayHost::Local, vps_url: String::new(), rtmp_port: 1935, api_port: 9997 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Config {
    #[serde(default)]
    pub mode: Mode,
    #[serde(default)]
    pub relay: RelaySettings,
    /// Débit montant mesuré (test Twitch) ou déclaré (speedtest), en kb/s.
    #[serde(default)]
    pub upload_kbps: Option<u32>,
    /// Le 9:16 est-il diffusé en même temps que le 16:9 ?
    #[serde(default)]
    pub vertical_live: bool,
    #[serde(default)]
    pub targets: Vec<Target>,
}

pub const MAX_TARGETS: usize = 8;

pub fn config_path(app: &AppPaths) -> PathBuf {
    app.data_dir.join("multistream.toml")
}

pub fn key_secret_name(id: &str) -> String {
    format!("ms-key-{id}")
}
pub const RESTREAM_KEY: &str = "ms-restream-key";
/// Mot de passe de publication vers le relais VPS (généré, jamais affiché en clair dans un journal).
pub const VPS_PUBLISH_PASS: &str = "ms-vps-publish";
/// Sauvegarde chiffrée du service de diffusion d'OBS avant que LiveSetup le remplace.
pub const SERVICE_BACKUP: &str = "ms-obs-service-backup";

impl Config {
    pub fn load(app: &AppPaths) -> Result<Config> {
        match util::read_text_lossy(&config_path(app)) {
            Ok(t) => {
                let c: Config = toml::from_str(&t).map_err(|e| Error::Toml(e.to_string()))?;
                c.validate()?;
                Ok(c)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(Error::Other(format!("multistream.toml : {e}"))),
        }
    }

    /// Comme [`Self::load`], mais un fichier abîmé est mis de côté et les cibles lisibles gardées
    /// (leurs clés sont dans des fichiers séparés). Renvoie le chemin de la copie.
    pub fn load_or_repair(app: &AppPaths) -> Result<(Config, Option<PathBuf>)> {
        match Self::load(app) {
            Ok(c) => return Ok((c, None)),
            Err(Error::Toml(_) | Error::Config(_)) => {}
            Err(e) => return Err(e),
        }
        let path = config_path(app);
        let raw = std::fs::read(&path).map_err(|e| Error::Other(format!("multistream.toml : {e}")))?;
        let copy = livesetup_core::config::keep_damaged(&path, &raw)?;
        let c = Self::salvage(&String::from_utf8_lossy(&raw));
        c.save(app)?;
        Ok((c, Some(copy)))
    }

    fn salvage(text: &str) -> Config {
        use livesetup_core::config::salvage_table;
        let ok = |t: &toml::Table| t.clone().try_into::<Config>().is_ok_and(|c| Config { targets: vec![], ..c }.validate().is_ok());
        let mut table = salvage_table(text, |t| {
            let mut t = t.clone();
            t.remove("targets");
            ok(&t)
        });
        let listed = table.remove("targets");
        let mut c: Config = table.try_into().unwrap_or_default();
        for v in listed.as_ref().and_then(|v| v.as_array()).into_iter().flatten() {
            if let Ok(t) = v.clone().try_into::<Target>() {
                c.targets.push(t);
                if c.validate().is_err() {
                    c.targets.pop();
                }
            }
        }
        c
    }

    pub fn save(&self, app: &AppPaths) -> Result<()> {
        self.validate()?;
        let t = toml::to_string_pretty(self).map_err(|e| Error::Toml(e.to_string()))?;
        util::write_atomic(&config_path(app), t.as_bytes())
    }

    pub fn validate(&self) -> Result<()> {
        if self.targets.len() > MAX_TARGETS {
            return Err(Error::Config(format!("{MAX_TARGETS} cibles au maximum")));
        }
        let mut ids = std::collections::BTreeSet::new();
        for t in &self.targets {
            valid_id(&t.id)?;
            if !ids.insert(&t.id) {
                return Err(Error::Config(format!("identifiant de cible en double : {}", t.id)));
            }
            if t.name.trim().is_empty() || t.name.chars().count() > 40 {
                return Err(Error::Config("nom de cible : 1 à 40 caractères".into()));
            }
            validate_ingest(&t.ingest)?;
        }
        // Adresse vide permise : on choisit « Sur un VPS » avant de pouvoir la saisir.
        if self.relay.host == RelayHost::Vps && !self.relay.vps_url.trim().is_empty() {
            validate_ingest(&self.relay.vps_url)?;
        }
        if self.relay.rtmp_port == 0 || self.relay.api_port == 0 || self.relay.rtmp_port == self.relay.api_port {
            return Err(Error::Config("ports du relais invalides".into()));
        }
        Ok(())
    }

    pub fn enabled(&self) -> impl Iterator<Item = &Target> {
        self.targets.iter().filter(|t| t.enabled)
    }

    /// Version partageable (preset, capture d'écran de support) : sans URL de VPS ni débit.
    pub fn export_shareable(&self) -> String {
        let mut c = self.clone();
        c.relay.vps_url.clear();
        c.upload_kbps = None;
        toml::to_string_pretty(&c).unwrap_or_default()
    }
}

pub fn valid_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 24 || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(Error::Config("identifiant de cible : a-z, 0-9, « - », 24 caractères max".into()));
    }
    Ok(())
}

/// Identifiant libre dérivé du nom (« YouTube Gaming » → `youtube-gaming`, `-2` si pris).
pub fn new_id(name: &str, taken: &[Target]) -> String {
    let base: String = util::ascii_fold(name).to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let base: String = base.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-").chars().take(18).collect();
    let base = if base.is_empty() { "cible".to_string() } else { base };
    let mut id = base.clone();
    let mut n = 2;
    while taken.iter().any(|t| t.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

pub fn validate_ingest(url: &str) -> Result<()> {
    let u = url.trim();
    let rest = ["rtmp://", "rtmps://", "srt://"].iter().find_map(|s| u.strip_prefix(s));
    let host = rest.and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
    if host.is_empty() || host.contains('@') || u.len() > 512 || u.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"') {
        return Err(Error::Config("URL d'ingestion invalide : rtmp://, rtmps:// ou srt:// sans identifiants".into()));
    }
    Ok(())
}

/// Contrôle de forme d'une clé. `Err` = refus (caractères interdits) ; `Ok(Some)` = avertissement
/// (format inhabituel pour la plateforme : la clé reste enregistrée, la plateforme tranchera).
pub fn check_key(platform: Platform, key: &str) -> Result<Option<String>> {
    let k = key.trim();
    if k.is_empty() || k.len() > 256 || !k.chars().all(|c| c.is_ascii_graphic()) || k.contains(['/', '"', '\'', '\\']) {
        return Err(Error::Config("clé invalide : 1 à 256 caractères ASCII, sans espace ni « / »".into()));
    }
    let warn = match platform {
        // ✅ format Twitch actuel : live_<chiffres>_<alphanumérique>
        Platform::Twitch if !k.starts_with("live_") => Some("une clé Twitch commence normalement par « live_ »"),
        // Format YouTube usuel xxxx-xxxx-xxxx-xxxx-xxxx (VERIFY : clés « persistantes » plus anciennes)
        Platform::Youtube if k.split('-').count() != 5 => Some("une clé YouTube a normalement la forme xxxx-xxxx-xxxx-xxxx-xxxx"),
        // VERIFY : format des clés Kick (« sk_… » observé)
        Platform::Kick if !k.starts_with("sk_") => Some("une clé Kick commence normalement par « sk_ » (à vérifier)"),
        _ => None,
    };
    Ok(warn.map(String::from))
}

pub fn store_key(app: &AppPaths, id: &str, key: &str) -> Result<()> {
    valid_id(id)?;
    secrets::store(&secrets::dir(app), &key_secret_name(id), key.trim())
}

pub fn load_key(app: &AppPaths, id: &str) -> Result<Option<String>> {
    secrets::load(&secrets::dir(app), &key_secret_name(id))
}

pub fn has_key(app: &AppPaths, id: &str) -> bool {
    secrets::dir(app).join(format!("{}.dpapi", key_secret_name(id))).exists()
}

pub fn remove_key(app: &AppPaths, id: &str) -> Result<()> {
    secrets::remove(&secrets::dir(app), &key_secret_name(id))
}

/// URL complète de publication (contient la clé : ne jamais la journaliser, voir [`redact`]).
/// SRT : la clé devient `streamid` (VERIFY selon la plateforme, ex. passphrase en plus).
pub fn publish_url(ingest: &str, key: &str) -> String {
    let i = ingest.trim();
    if i.starts_with("srt://") {
        let sep = if i.contains('?') { '&' } else { '?' };
        format!("{i}{sep}streamid={key}")
    } else {
        format!("{}/{}", i.trim_end_matches('/'), key)
    }
}

/// Remplace chaque secret connu par « *** » (messages d'erreur ffmpeg, journaux).
pub fn redact(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_string();
    for s in secrets.iter().filter(|s| s.len() >= 4) {
        out = out.replace(*s, "***");
    }
    out
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn t(id: &str, p: Platform, ingest: &str) -> Target {
        Target { id: id.into(), name: id.into(), platform: p, ingest: ingest.into(), enabled: true, feed: Feed::Horizontal }
    }

    #[test]
    fn config_roundtrip_never_contains_keys() {
        let root = std::env::temp_dir().join(format!("ls-ms-{}", util::short_id()));
        let app = AppPaths::at(&root);
        app.ensure().unwrap();
        let mut c = Config { mode: Mode::Relay, ..Default::default() };
        c.targets.push(t("twitch", Platform::Twitch, "rtmp://live.twitch.tv/app"));
        c.targets.push(t("yt", Platform::Youtube, "rtmp://a.rtmp.youtube.com/live2"));
        c.save(&app).unwrap();
        #[cfg(windows)]
        {
            store_key(&app, "twitch", "live_123456_abcdefSECRET").unwrap();
            assert_eq!(load_key(&app, "twitch").unwrap().as_deref(), Some("live_123456_abcdefSECRET"));
            assert!(has_key(&app, "twitch") && !has_key(&app, "yt"));
            for f in util::walk_files(&root).unwrap() {
                let b = std::fs::read(root.join(&f)).unwrap();
                assert!(!b.windows(6).any(|w| w == b"SECRET"), "clé en clair dans {}", f.display());
            }
        }
        assert_eq!(Config::load(&app).unwrap(), c);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn damaged_file_keeps_readable_targets() {
        let app = AppPaths::at(&std::env::temp_dir().join(format!("ls-ms-{}", util::short_id())));
        app.ensure().unwrap();
        let mut c = Config { mode: Mode::Relay, upload_kbps: Some(20_000), ..Default::default() };
        c.targets.push(t("twitch", Platform::Twitch, "rtmp://live.twitch.tv/app"));
        c.targets.push(t("casse", Platform::Custom, "rtmp://h/app"));
        let good = toml::to_string_pretty(&c).unwrap();
        std::fs::write(config_path(&app), good.replace("rtmp://h/app", "http://h").replace("upload_kbps = 20000", "upload_kbps = \"?\"")).unwrap();
        assert!(Config::load(&app).is_err());
        let (r, copy) = Config::load_or_repair(&app).unwrap();
        assert!(copy.unwrap().exists());
        assert_eq!((r.mode, r.upload_kbps, r.targets.len()), (Mode::Relay, None, 1));
        assert_eq!(r.targets[0].id, "twitch");
        assert_eq!(Config::load(&app).unwrap(), r);
        // « Sur un VPS » se choisit avant de saisir l'adresse.
        let vps = Config { relay: RelaySettings { host: RelayHost::Vps, ..Default::default() }, ..Default::default() };
        assert!(vps.validate().is_ok());
        std::fs::remove_dir_all(&app.data_dir).unwrap();
    }

    #[test]
    fn validation_and_ids() {
        assert!(validate_ingest("rtmp://live.twitch.tv/app").is_ok());
        assert!(validate_ingest("rtmps://x.global-contribute.live-video.net:443/app").is_ok());
        assert!(validate_ingest("http://x").is_err());
        assert!(validate_ingest("rtmp://user:pw@host/app").is_err());
        assert!(validate_ingest("rtmp:// spaced").is_err());
        assert!(check_key(Platform::Twitch, "live_1_ab").unwrap().is_none());
        assert!(check_key(Platform::Twitch, "abc123").unwrap().is_some());
        assert!(check_key(Platform::Custom, "a b").is_err());
        assert!(check_key(Platform::Custom, "../x").is_err());
        let taken = vec![t("youtube", Platform::Youtube, "rtmp://a")];
        assert_eq!(new_id("YouTube", &taken), "youtube-2");
        assert_eq!(new_id("Kick (FR) !", &[]), "kick-fr");
        let mut c = Config::default();
        c.targets = vec![t("a", Platform::Custom, "rtmp://h/app"), t("a", Platform::Custom, "rtmp://h/app")];
        assert!(c.validate().is_err(), "identifiants en double");
    }

    #[test]
    fn publish_url_and_redaction() {
        assert_eq!(publish_url("rtmp://live.twitch.tv/app/", "live_1"), "rtmp://live.twitch.tv/app/live_1");
        assert_eq!(publish_url("srt://h:9000?latency=200", "k1"), "srt://h:9000?latency=200&streamid=k1");
        let err = "[flv] rtmp://live.twitch.tv/app/live_SECRET: I/O error";
        assert_eq!(redact(err, &["live_SECRET"]), "[flv] rtmp://live.twitch.tv/app/***: I/O error");
        let c = Config { relay: RelaySettings { host: RelayHost::Vps, vps_url: "rtmp://mon-vps:1935".into(), ..Default::default() }, upload_kbps: Some(20000), ..Default::default() };
        let s = c.export_shareable();
        assert!(!s.contains("mon-vps") && !s.contains("20000"));
    }
}
