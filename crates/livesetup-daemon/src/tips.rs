//! Alertes de dons : un fil par service connecté (StreamElements, Streamlabs), tant qu'OBS est ouvert.
//! Sans connexion enregistrée, il dort (un simple test de fichier toutes les 10 s).

use crate::engine::Event;
use livesetup_core::paths::AppPaths;
use livesetup_core::tips::{self, Fail, Provider, Signal};
use std::collections::HashSet;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(10);

pub fn spawn(app: &AppPaths, tx: &Sender<Event>) {
    for p in Provider::ALL {
        let (app, tx) = (app.clone(), tx.clone());
        let _ = std::thread::Builder::new().name(format!("dons-{}", p.id())).stack_size(256 * 1024).spawn(move || run(&app, p, &tx));
    }
}

fn wanted(app: &AppPaths, p: Provider) -> bool {
    tips::connected(app, p) && !tips::denied(app, p) && !livesetup_core::process::obs_pids().is_empty()
}

fn run(app: &AppPaths, p: Provider, tx: &Sender<Event>) {
    let (mut seen, mut fails) = (HashSet::new(), 0u32);
    loop {
        let token = if wanted(app, p) { tips::token(app, p) } else { None };
        let Some(token) = token else {
            fails = 0;
            std::thread::sleep(IDLE);
            continue;
        };
        // Relu toutes les 10 s : OBS fermé, service déconnecté ou autre compte. Le rappel « toujours à
        // l'écoute » pour l'interface part au même rythme, une fois l'abonnement accepté.
        let state = std::sync::Mutex::new((Instant::now(), false));
        let stop = || {
            let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
            if s.0.elapsed() < IDLE {
                return false;
            }
            s.0 = Instant::now();
            let on = wanted(app, p) && tips::token(app, p).as_deref() == Some(&token);
            if on && s.1 {
                tips::mark_ok(app, p);
            }
            !on
        };
        let started = Instant::now();
        let end = tips::listen(p, &token, &mut seen, &stop, &mut |s| match s {
            Signal::Alive => {
                state.lock().unwrap_or_else(|e| e.into_inner()).1 = true;
                tips::mark_ok(app, p);
            }
            Signal::Tip(t) => {
                let _ = tx.send(Event::Tip(t));
            }
        });
        // Une connexion qui a tenu remet le compteur à zéro ; sinon on espace les essais (5 s → 80 s).
        fails = if started.elapsed() > Duration::from_secs(60) { 0 } else { fails + 1 };
        let note = match end {
            Err(Fail::Denied) => {
                tips::mark_denied(app, p);
                Some(format!("{} refuse le jeton : reconnecte-le dans LiveSetup, « Mes comptes »", p.label()))
            }
            Err(Fail::Other(e)) => Some(format!("dons {} : {e}", p.label())),
            Ok(()) => None,
        };
        if note.is_some_and(|n| tx.send(Event::Note(n)).is_err()) {
            return; // le moteur est arrêté
        }
        std::thread::sleep(Duration::from_secs(5) * (1 << fails.min(4)));
    }
}
