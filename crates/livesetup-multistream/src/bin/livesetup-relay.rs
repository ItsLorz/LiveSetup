//! livesetup-relay — superviseur du multistream (relais MediaMTX local).
//!
//! ```text
//! livesetup-relay run                 superviseur (lancé par LiveSetup, sans fenêtre)
//! livesetup-relay stop                demande l'arrêt propre
//! livesetup-relay status              état JSON (aucun secret)
//! livesetup-relay test [id]           joignabilité des serveurs d'ingestion (sans publier)
//! livesetup-relay bandwidth <id> [kb/s]  test de débit Twitch (?bandwidthtest=true)
//! livesetup-relay config              mediamtx.yml local (sans clé) sur la sortie standard
//! livesetup-relay vps-bundle <dossier>   fichiers à déposer sur un VPS (sans clé)
//! ```
//! Console : LiveSetup le lance avec CREATE_NO_WINDOW (aucune fenêtre).

use livesetup_core::paths::AppPaths;
use livesetup_multistream::{mediamtx, net, relay, status::RelayStatus, target};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let app = match AppPaths::detect() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    };
    let _ = app.ensure();
    let r: Result<(), String> = match args.first().map(String::as_str) {
        Some("run") => relay::run(&app),
        Some("stop") => relay::request_stop(&app),
        Some("status") => {
            println!("{}", serde_json::to_string_pretty(&RelayStatus::load(&app).unwrap_or_default()).unwrap_or_default());
            Ok(())
        }
        Some("test") => target::Config::load(&app).map_err(|e| e.to_string()).map(|c| {
            for t in c.targets.iter().filter(|t| args.get(1).map(|id| *id == t.id).unwrap_or(true)) {
                println!("{} : {}", t.id, serde_json::to_string(&net::test_ingest(&t.ingest)).unwrap_or_default());
            }
        }),
        Some("bandwidth") => match args.get(1) {
            Some(id) => relay::twitch_bandwidth_test(&app, id, args.get(2).and_then(|k| k.parse().ok()).unwrap_or(6000), 12)
                .map(|m| println!("débit montant mesuré : {}{} kb/s", if m.capped { "au moins " } else { "" }, m.kbps))
                .map_err(|e| e.to_string()),
            None => Err("usage : livesetup-relay bandwidth <id> [kb/s]".into()),
        },
        Some("config") => target::Config::load(&app).map_err(|e| e.to_string()).map(|c| print!("{}", mediamtx::local_config(&c, None, "(tiré au hasard à chaque démarrage)"))),
        Some("vps-bundle") => match args.get(1) {
            Some(dir) => vps_bundle(&app, std::path::Path::new(dir)),
            None => Err("usage : livesetup-relay vps-bundle <dossier>".into()),
        },
        _ => Err("commandes : run | stop | status | test [id] | bandwidth <id> [kb/s] | config | vps-bundle <dossier>".into()),
    };
    if let Err(e) = r {
        eprintln!("livesetup-relay : {e}");
        std::process::exit(1);
    }
}

fn vps_bundle(app: &AppPaths, dir: &std::path::Path) -> Result<(), String> {
    let c = target::Config::load(app).map_err(|e| e.to_string())?;
    let sdir = livesetup_core::secrets::dir(app);
    let pass = match livesetup_core::secrets::load(&sdir, target::VPS_PUBLISH_PASS).map_err(|e| e.to_string())? {
        Some(p) => p,
        None => {
            let p = livesetup_core::util::random_password(24);
            livesetup_core::secrets::store(&sdir, target::VPS_PUBLISH_PASS, &p).map_err(|e| e.to_string())?;
            p
        }
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (name, content) in mediamtx::vps_bundle(&c, &pass) {
        livesetup_core::util::write_atomic(&dir.join(&name), content.as_bytes()).map_err(|e| e.to_string())?;
    }
    println!("fichiers écrits dans {}", dir.display());
    Ok(())
}
