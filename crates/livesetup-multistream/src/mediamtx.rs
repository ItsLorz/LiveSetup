//! Générateur de configuration MediaMTX (`mediamtx.yml`).
//!
//! Clés utilisées (documentation MediaMTX v1.x, schéma `authInternalUsers` introduit en v1.5) :
//! `logLevel`, `logDestinations`, `logFile`, `api`, `apiAddress`, `metrics`, `pprof`, `playback`,
//! `rtsp`, `rtmp`, `rtmpAddress`, `hls`, `webrtc`, `srt`, `authMethod`, `authInternalUsers`
//! (`user`, `pass`, `ips`, `permissions[].action|path`), `paths.<nom>.source`,
//! `paths.<nom>.runOnReady`, `runOnReadyRestart`.
//! VERIFY(MediaMTX) : valider avec la version installée (`mediamtx --version`) ; LiveSetup
//! cible ≥ 1.9. L'API de contrôle `GET /v3/paths/list` est utilisée par le superviseur.
//!
//! **API de contrôle.** Elle permet de modifier la configuration, donc d'ajouter un `runOnInit` (une
//! commande exécutée par MediaMTX). `127.0.0.1` ne suffit pas à la protéger : une page web ouverte
//! dans un navigateur sur ce PC peut y envoyer des requêtes. Elle exige donc un mot de passe tiré au
//! hasard à chaque démarrage du relais, et reste coupée sur le VPS (rien ne l'utilise là-bas).
//!
//! **Aucune clé de stream dans ce fichier.**
//! - Local : MediaMTX ne fait que recevoir ; `livesetup-relay` lance lui-même un ffmpeg par
//!   cible (clés déchiffrées en mémoire).
//! - VPS : `runOnReady` appelle `push.sh <cible>`, qui lit les clés dans
//!   `/etc/livesetup/keys.env` (chmod 600) **rempli à la main sur le VPS**.

use crate::target::{Config, Feed, RelayHost, Target};

/// Échappement YAML : chaîne entre guillemets simples.
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn common(log_file: Option<&str>) -> String {
    let log = match log_file {
        Some(f) => format!("logDestinations: [file]\nlogFile: {}\n", q(f)),
        None => "logDestinations: [stdout]\n".to_string(),
    };
    format!(
        "logLevel: warn\n{log}\
         metrics: no\npprof: no\nplayback: no\n\
         rtsp: no\nhls: no\nwebrtc: no\nsrt: no\n"
    )
}

/// Identifiant du superviseur sur l'API de contrôle.
pub const API_USER: &str = "livesetup-api";

/// Relais local : tout sur 127.0.0.1, publication et lecture réservées à la machine ; API de contrôle
/// réservée au superviseur (`api_pass`).
pub fn local_config(cfg: &Config, log_file: Option<&str>, api_pass: &str) -> String {
    let r = &cfg.relay;
    format!(
        "# Généré par LiveSetup — relais multistream LOCAL. Aucune clé de stream ici.\n\
         {common}\
         api: yes\napiAddress: 127.0.0.1:{api}\n\
         rtmp: yes\nrtmpAddress: 127.0.0.1:{rtmp}\n\
         authMethod: internal\n\
         authInternalUsers:\n\
         \x20 - user: any\n\
         \x20   pass:\n\
         \x20   ips: ['127.0.0.1', '::1']\n\
         \x20   permissions:\n\
         \x20     - action: publish\n\
         \x20     - action: read\n\
         \x20 - user: {user}\n\
         \x20   pass: {pass}\n\
         \x20   ips: ['127.0.0.1', '::1']\n\
         \x20   permissions:\n\
         \x20     - action: api\n\
         paths:\n\
         \x20 {main}:\n\x20   source: publisher\n\
         \x20 {vert}:\n\x20   source: publisher\n",
        common = common(log_file),
        api = r.api_port,
        rtmp = r.rtmp_port,
        user = API_USER,
        pass = q(api_pass),
        main = Feed::Horizontal.path(),
        vert = Feed::Vertical.path(),
    )
}

/// Fichiers à déposer sur un VPS Linux (`/opt/livesetup/`). `publish_pass` protège la
/// publication ; les clés des cibles restent des variables à renseigner sur le VPS.
pub fn vps_bundle(cfg: &Config, publish_pass: &str) -> Vec<(String, String)> {
    let r = &cfg.relay;
    let mut paths = String::new();
    for feed in [Feed::Horizontal, Feed::Vertical] {
        let targets: Vec<&Target> = cfg.enabled().filter(|t| t.feed == feed).collect();
        paths += &format!("  {}:\n    source: publisher\n", feed.path());
        if !targets.is_empty() {
            let ids: Vec<&str> = targets.iter().map(|t| t.id.as_str()).collect();
            // MediaMTX remplace $MTX_PATH ; runOnReadyRestart relance le push s'il tombe.
            paths += &format!("    runOnReady: /opt/livesetup/push.sh $MTX_PATH {}\n    runOnReadyRestart: yes\n", ids.join(" "));
        }
    }
    let yml = format!(
        "# Généré par LiveSetup — relais multistream VPS. Aucune clé de stream ici.\n\
         {common}\
         api: no\n\
         rtmp: yes\nrtmpAddress: :{rtmp}\n\
         authMethod: internal\n\
         authInternalUsers:\n\
         \x20 - user: livesetup\n\
         \x20   pass: {pass}\n\
         \x20   ips: []\n\
         \x20   permissions:\n\
         \x20     - action: publish\n\
         \x20 - user: any\n\
         \x20   pass:\n\
         \x20   ips: ['127.0.0.1', '::1']\n\
         \x20   permissions:\n\
         \x20     - action: read\n\
         paths:\n{paths}",
        common = common(None),
        rtmp = r.rtmp_port,
        pass = q(publish_pass),
    );
    let mut env = String::from("# /etc/livesetup/keys.env — à remplir SUR LE VPS (chmod 600). Jamais généré avec les clés.\n");
    let mut urls = String::new();
    for t in cfg.enabled() {
        let var = t.id.to_ascii_uppercase().replace('-', "_");
        env += &format!("KEY_{var}=\n");
        urls += &format!("  {}) URL={} ; KEY=\"$KEY_{var}\" ;;\n", t.id, sh_quote(&t.ingest));
    }
    let push = format!(
        "#!/bin/sh\n# Généré par LiveSetup : un ffmpeg -c copy par cible (aucun réencodage).\n\
         set -eu\n. /etc/livesetup/keys.env\nSRC=\"rtmp://127.0.0.1:{rtmp}/$1\"\nshift\n\
         for T in \"$@\"; do\n  case \"$T\" in\n{urls}    *) continue ;;\n  esac\n\
         \x20 [ -n \"$KEY\" ] || {{ echo \"clé manquante pour $T\" >&2; continue; }}\n\
         \x20 ( while :; do ffmpeg -hide_banner -nostdin -loglevel error -i \"$SRC\" -c copy -f flv \"$URL/$KEY\"; sleep 3; done ) &\n\
         done\nwait\n",
        rtmp = r.rtmp_port,
    );
    let readme = format!(
        "# Relais LiveSetup sur VPS\n\n1. Copier `mediamtx.yml` et `push.sh` dans `/opt/livesetup/` (`chmod +x push.sh`), installer `ffmpeg` et MediaMTX ≥ 1.9.\n\
         2. Créer `/etc/livesetup/keys.env` à partir de `keys.env.example` (`chmod 600`) et y coller les clés.\n\
         3. Lancer `mediamtx /opt/livesetup/mediamtx.yml` (service systemd conseillé) ; ouvrir le port TCP {rtmp}.\n\
         4. Dans OBS, LiveSetup règle le serveur `rtmp://<vps>:{rtmp}/livesetup` et la clé `main?user=livesetup&pass=…`.\n\n\
         VERIFY : syntaxe `runOnReady` / `$MTX_PATH` selon la version de MediaMTX installée.\n",
        rtmp = r.rtmp_port
    );
    vec![("mediamtx.yml".into(), yml), ("push.sh".into(), push), ("keys.env.example".into(), env), ("LISEZMOI.md".into(), readme)]
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Serveur + clé à saisir dans OBS pour publier vers le relais. ✅ MediaMTX accepte les
/// identifiants en paramètres de requête RTMP (`?user=…&pass=…`).
pub fn obs_publish_target(cfg: &Config, feed: Feed, vps_pass: Option<&str>) -> (String, String) {
    let stream = feed.path().trim_start_matches("livesetup/");
    match cfg.relay.host {
        RelayHost::Local => (format!("rtmp://127.0.0.1:{}/livesetup", cfg.relay.rtmp_port), stream.to_string()),
        RelayHost::Vps => {
            let base = cfg.relay.vps_url.trim().trim_end_matches('/');
            (format!("{base}/livesetup"), format!("{stream}?user=livesetup&pass={}", vps_pass.unwrap_or("")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::{Platform, RelaySettings};

    fn cfg() -> Config {
        let mut c = Config::default();
        c.targets.push(Target { id: "twitch".into(), name: "Twitch".into(), platform: Platform::Twitch, ingest: "rtmp://live.twitch.tv/app".into(), enabled: true, feed: Feed::Horizontal });
        c.targets.push(Target { id: "tiktok".into(), name: "TikTok".into(), platform: Platform::Custom, ingest: "rtmp://push.example/live".into(), enabled: true, feed: Feed::Vertical });
        c.targets.push(Target { id: "off".into(), name: "Off".into(), platform: Platform::Custom, ingest: "rtmp://x/app".into(), enabled: false, feed: Feed::Horizontal });
        c
    }

    #[test]
    fn local_config_is_loopback_only() {
        let y = local_config(&cfg(), Some("C:\\x\\relay.log"), "s'ecret");
        assert!(y.contains("rtmpAddress: 127.0.0.1:1935") && y.contains("apiAddress: 127.0.0.1:9997"));
        assert!(y.contains("ips: ['127.0.0.1', '::1']"));
        assert!(y.contains("livesetup/main:") && y.contains("livesetup/vertical:"));
        assert!(y.contains("rtsp: no") && y.contains("webrtc: no"));
        assert!(y.contains("logFile: 'C:\\x\\relay.log'"));
        assert!(!y.contains("twitch.tv"), "le relais local ne contient pas les cibles");
        // API de contrôle (elle peut lancer des commandes) : jamais ouverte à « any », même en local.
        let (any, api) = y.split_once("  - user: livesetup-api\n").unwrap();
        assert!(any.contains("user: any") && !any.contains("action: api"));
        assert!(api.starts_with("    pass: 's''ecret'\n") && api.contains("action: api") && !api.contains("action: publish"));
    }

    #[test]
    fn vps_bundle_has_no_keys_and_routes_feeds() {
        let mut c = cfg();
        c.relay = RelaySettings { host: RelayHost::Vps, vps_url: "rtmp://vps.example:1935".into(), ..Default::default() };
        let files = vps_bundle(&c, "pa'ss");
        let yml = &files[0].1;
        assert!(yml.contains("pass: 'pa''ss'"));
        assert!(yml.contains("api: no\n") && !yml.contains("action: api"));
        assert!(yml.contains("push.sh $MTX_PATH twitch\n") && yml.contains("push.sh $MTX_PATH tiktok\n"));
        let env = &files[2].1;
        assert!(env.contains("KEY_TWITCH=\n") && env.contains("KEY_TIKTOK=\n") && !env.contains("KEY_OFF"));
        assert!(!files[1].1.contains("live_"));
        let (srv, key) = obs_publish_target(&c, Feed::Horizontal, Some("p"));
        assert_eq!(srv, "rtmp://vps.example:1935/livesetup");
        assert_eq!(key, "main?user=livesetup&pass=p");
        let (srv, key) = obs_publish_target(&cfg(), Feed::Vertical, None);
        assert_eq!((srv.as_str(), key.as_str()), ("rtmp://127.0.0.1:1935/livesetup", "vertical"));
    }
}
