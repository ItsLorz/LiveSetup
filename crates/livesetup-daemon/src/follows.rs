//! Alertes de follow : un thread qui relit les derniers follows tant qu'OBS est ouvert.
//! Sans connexion Twitch, il dort (un simple test de fichier toutes les 15 s).

use crate::engine::Event;
use livesetup_core::paths::AppPaths;
use livesetup_core::twitch::{self, Watch};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(5);
const IDLE: Duration = Duration::from_secs(15);
/// Twitch demande de revérifier le jeton au démarrage puis toutes les heures.
const VALIDATE: Duration = Duration::from_secs(3600);

pub fn spawn(app: AppPaths, tx: Sender<Event>) {
    let Some(api) = twitch::api() else { return };
    let _ = std::thread::Builder::new().name("follows".into()).stack_size(256 * 1024).spawn(move || {
        let (mut watch, mut validated, mut fails) = (Watch::default(), None::<Instant>, 0u32);
        let mut told = None::<u64>;
        loop {
            let ready = twitch::load(&app, &api.client_id).is_some_and(|s| !s.expired) && !livesetup_core::process::obs_pids().is_empty();
            if !ready {
                // Nouveau point de départ à la prochaine ouverture d'OBS.
                (watch, validated, told) = (Watch::default(), None, None);
                std::thread::sleep(IDLE);
                continue;
            }
            let force = validated.is_none_or(|t| t.elapsed() >= VALIDATE);
            let sent = match twitch::check(&app, &api, &mut watch, force) {
                Ok(Some(new)) => {
                    if force {
                        validated = Some(Instant::now());
                    }
                    fails = 0;
                    twitch::mark_ok(&app);
                    // Barre d'objectif : seulement quand le total change.
                    if watch.total != told {
                        told = watch.total;
                        if told.is_some_and(|n| tx.send(Event::Followers(n)).is_err()) {
                            return;
                        }
                    }
                    new.into_iter().try_for_each(|f| tx.send(Event::Follow(f.name)))
                }
                Ok(None) => tx.send(Event::Note("connexion Twitch absente ou périmée : alertes de follow en pause".into())),
                Err(e) => {
                    fails += 1;
                    tx.send(Event::Note(format!("follows : {e}")))
                }
            };
            if sent.is_err() {
                return; // le moteur est arrêté
            }
            // Panne d'Internet ou de Twitch : on espace les essais (5 s → 80 s).
            std::thread::sleep(EVERY * (1 << fails.min(4)));
        }
    });
}
