//! livesetup-daemon — résident ultra-léger (zone de notification).
//!
//! Architecture : 2 threads, aucun runtime async, aucune WebView.
//! - thread principal : boucle de messages Win32 (hook premier plan + icône tray) ;
//! - thread moteur : règles, client obs-websocket, santé (voir `engine.rs`).
//!
//! Options : `--console` (journal sur la sortie standard), `--probe` (connexion OBS,
//! GetVersion/GetStats/GetStreamStatus en lecture seule, puis sortie).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod follows;
mod foreground;
mod rules;
use livesetup_core::obsws as ws;

use engine::{Engine, Event, State, Ui};
use livesetup_core::paths::{AppPaths, ObsPaths};
use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;

const MAX_LOG: u64 = 256 * 1024;

fn logger(app: &AppPaths, console: bool) -> Box<dyn FnMut(&str)> {
    let path = app.state_dir.join("daemon.log");
    let _ = std::fs::create_dir_all(&app.state_dir);
    let old = path.with_extension("log.1");
    let mut size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let (mut last, mut repeats) = (String::new(), 0u32);
    Box::new(move |msg: &str| {
        // OBS injoignable toute une soirée : une seule ligne, avec le nombre de répétitions.
        if msg == last {
            repeats += 1;
            return;
        }
        let now = livesetup_core::util::utc_iso(livesetup_core::util::now_unix());
        let mut line = String::new();
        if repeats > 0 {
            line = format!("{now} (ligne précédente répétée {repeats} fois)\n");
        }
        line.push_str(&format!("{now} {msg}\n"));
        last = msg.to_string();
        repeats = 0;
        // Journal tournant : 256 Ko, un seul ancien fichier gardé.
        if size > MAX_LOG && std::fs::rename(&path, &old).is_ok() {
            size = 0;
        }
        size += line.len() as u64;
        if console {
            print!("{line}");
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            let _ = f.write_all(line.as_bytes());
        }
    })
}

/// Icône 32×32 générée (pas de fichier à embarquer) : pastille colorée selon l'état.
fn icon_for(state: State) -> tray_icon::Icon {
    let (r, g, b) = match state {
        State::Disconnected => (120, 120, 135),
        State::Idle => (124, 92, 255),
        State::Live => (40, 200, 110),
        State::Warn => (255, 170, 0),
        State::Critical => (235, 50, 50),
        State::Paused => (90, 90, 100),
    };
    let n = 32usize;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let d = (dx * dx + dy * dy).sqrt();
            let a = (15.0 - d).clamp(0.0, 1.0); // bord anti-crénelé
            let ring = d > 10.0 && d < 13.0 && matches!(state, State::Paused);
            let i = (y * n + x) * 4;
            let (pr, pg, pb) = if ring { (230, 230, 230) } else { (r, g, b) };
            px[i..i + 4].copy_from_slice(&[pr, pg, pb, (a * 255.0) as u8]);
        }
    }
    tray_icon::Icon::from_rgba(px, n as u32, n as u32).expect("icône valide")
}

fn probe(obs: &ObsPaths) -> i32 {
    let Some(cfg) = obs.websocket_config() else {
        eprintln!("config obs-websocket introuvable");
        return 2;
    };
    println!("obs-websocket : activé={} port={} auth={}", cfg.enabled, cfg.port, cfg.auth_required);
    if !cfg.enabled {
        return 2;
    }
    match ws::ObsClient::connect(cfg.port, cfg.password.as_deref(), Duration::from_secs(3)) {
        Ok(mut c) => {
            println!("OBS {} / obs-websocket {}", c.obs_version, c.ws_version);
            for (name, r) in [("GetStats", c.stats()), ("GetStreamStatus", c.stream_status())] {
                println!("{name} : {}", r.map(|v| v.to_string()).unwrap_or_else(|e| e.to_string()));
            }
            println!("collection : {:?} / scène : {:?}", c.current_collection().ok(), c.current_program_scene().ok());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Partie Windows du thread principal : icône, menu et raccourcis globaux.
///
/// Tout passe par une fenêtre cachée (message-only) : pendant que le menu de l'icône est ouvert,
/// Windows fait tourner sa propre boucle, qui livre les messages aux fenêtres mais jette ceux
/// envoyés au thread. Un raccourci pressé à ce moment-là serait perdu.
#[cfg(windows)]
mod shell {
    use super::*;
    use livesetup_core::hotkeys::{Action, Binding, MOD_NOREPEAT};
    use std::cell::RefCell;
    use std::path::PathBuf;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem};
    use tray_icon::{TrayIcon, TrayIconBuilder};
    use windows::core::{w, Result};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS};
    use windows::Win32::UI::WindowsAndMessaging::*;

    pub const WM_UI: u32 = WM_APP + 1;
    const TIMER_KEYS: usize = 1;
    const TIMER_TRAY: usize = 2;
    /// Au démarrage de Windows, la barre des tâches peut arriver après le daemon.
    const TRAY_TRIES: u32 = 30;

    pub struct Shell {
        pub hwnd: HWND,
        pub ui: mpsc::Receiver<Ui>,
        pub engine: mpsc::Sender<Event>,
        pub menu: Menu,
        pub status: MenuItem,
        /// « Mode manuel » : suit l'état réel, y compris s'il est changé depuis l'interface.
        pub manual: CheckMenuItem,
        pub tray: Option<TrayIcon>,
        pub tray_tries: u32,
        pub shown: (String, State),
        /// État des raccourcis pour l'interface (Mode Live) : « ok », « busy » (pris par une autre
        /// application) ou absent (désactivés).
        pub keys_file: PathBuf,
        pub keys: Vec<(Action, Binding, bool)>,
    }

    thread_local! {
        static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    }

    pub fn window() -> Result<HWND> {
        // SAFETY : classe et fenêtre privées à ce processus ; la procédure ne touche qu'à SHELL.
        unsafe {
            let inst = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("LiveSetupDaemon"), ..Default::default() };
            RegisterClassW(&class);
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("LiveSetupDaemon"), w!("LiveSetup"), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, inst, None)
        }
    }

    pub fn install(s: Shell) {
        SHELL.with(|c| *c.borrow_mut() = Some(s));
        with(|s| {
            s.show_tray();
            s.drain();
        });
    }

    /// Retire l'icône et libère les raccourcis.
    pub fn uninstall() {
        if let Some(s) = SHELL.with(|c| c.borrow_mut().take()) {
            for (a, _, _) in &s.keys {
                unsafe {
                    let _ = UnregisterHotKey(s.hwnd, a.id());
                }
            }
        }
    }

    fn with(f: impl FnOnce(&mut Shell)) {
        SHELL.with(|c| {
            if let Ok(mut g) = c.try_borrow_mut() {
                if let Some(s) = g.as_mut() {
                    f(s);
                }
            }
        });
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_UI => with(Shell::drain),
            WM_HOTKEY => with(|s| {
                if let Some(a) = Action::from_id(wp.0) {
                    let _ = s.engine.send(Event::Hotkey(a));
                }
            }),
            WM_TIMER if wp.0 == TIMER_KEYS => with(Shell::retry_keys),
            WM_TIMER if wp.0 == TIMER_TRAY => with(Shell::show_tray),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }

    impl Shell {
        fn timer(&self, id: usize, every: Option<Duration>) {
            unsafe {
                match every {
                    Some(d) => {
                        SetTimer(self.hwnd, id, d.as_millis() as u32, None);
                    }
                    None => {
                        let _ = KillTimer(self.hwnd, id);
                    }
                }
            }
        }

        fn drain(&mut self) {
            while let Ok(u) = self.ui.try_recv() {
                match u {
                    Ui::Status(text, state) => {
                        self.status.set_text(&text);
                        if let Some(t) = &self.tray {
                            let _ = t.set_tooltip(Some(&text));
                            if state != self.shown.1 {
                                let _ = t.set_icon(Some(icon_for(state)));
                            }
                        }
                        self.shown = (text, state);
                    }
                    Ui::Hotkeys(list) => self.set_keys(list),
                    Ui::Manual(on) => self.manual.set_checked(on),
                }
            }
        }

        /// Sans icône (barre des tâches absente), raccourcis et Auto-Context marchent quand même.
        fn show_tray(&mut self) {
            if self.tray.is_none() {
                self.tray = TrayIconBuilder::new().with_menu(Box::new(self.menu.clone())).with_tooltip(&self.shown.0).with_icon(icon_for(self.shown.1)).build().ok();
                self.tray_tries += 1;
            }
            let again = self.tray.is_none() && self.tray_tries < TRAY_TRIES;
            self.timer(TIMER_TRAY, again.then_some(Duration::from_secs(2)));
        }

        /// ✅ RegisterHotKey / UnregisterHotKey (winuser.h).
        fn register(&self, a: Action, b: Binding) -> bool {
            unsafe { RegisterHotKey(self.hwnd, a.id(), HOT_KEY_MODIFIERS(b.mods | MOD_NOREPEAT), b.vk) }.is_ok()
        }

        fn set_keys(&mut self, list: Vec<(Action, Binding)>) {
            for (a, _, _) in &self.keys {
                unsafe {
                    let _ = UnregisterHotKey(self.hwnd, a.id());
                }
            }
            self.keys = list.into_iter().map(|(a, b)| (a, b, self.register(a, b))).collect();
            self.publish_keys();
        }

        /// Touche prise par une autre application : on la reprend dès qu'elle se libère.
        fn retry_keys(&mut self) {
            let mut changed = false;
            for i in 0..self.keys.len() {
                let (a, b, ok) = self.keys[i];
                if !ok && self.register(a, b) {
                    self.keys[i].2 = true;
                    changed = true;
                }
            }
            if changed {
                self.publish_keys();
            }
        }

        fn publish_keys(&self) {
            // Aucun réveil périodique quand tout est enregistré.
            let busy = self.keys.iter().any(|k| !k.2);
            self.timer(TIMER_KEYS, busy.then_some(Duration::from_secs(30)));
            let st: serde_json::Map<_, _> = self.keys.iter().map(|(a, _, ok)| (a.key().to_string(), serde_json::json!(if *ok { "ok" } else { "busy" }))).collect();
            let _ = livesetup_core::util::write_atomic(&self.keys_file, serde_json::Value::Object(st).to_string().as_bytes());
        }
    }
}

#[cfg(windows)]
fn single_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    // Le handle est volontairement « fuité » : le mutex vit autant que le processus.
    match unsafe { CreateMutexW(None, true, w!("Local\\LiveSetup.Daemon")) } {
        Ok(_) => (unsafe { GetLastError() }) != ERROR_ALREADY_EXISTS,
        Err(_) => false,
    }
}

#[cfg(windows)]
fn main() {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, PostMessageW, PostQuitMessage, TranslateMessage, MSG};

    let args: Vec<String> = std::env::args().collect();
    let console = args.iter().any(|a| a == "--console");
    let app = match AppPaths::detect() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2)
        }
    };
    let install = livesetup_core::detect::obs_install::detect();
    let obs_paths = ObsPaths::detect(install.as_ref().map(|i| i.install_dir.as_path())).ok();

    if args.iter().any(|a| a == "--probe") {
        std::process::exit(obs_paths.as_ref().map(probe).unwrap_or(2));
    }
    if !single_instance() {
        eprintln!("LiveSetup daemon déjà lancé");
        return;
    }

    let (tx, rx) = mpsc::channel::<Event>();
    let (ui_tx, ui_rx) = mpsc::channel::<Ui>();
    let _ = app.ensure();
    let hwnd = match shell::window() {
        Ok(h) => h,
        Err(e) => {
            logger(&app, console)(&format!("démarrage impossible : {e}"));
            std::process::exit(1);
        }
    };
    let target = hwnd.0 as isize; // HWND n'est pas Send ; PostMessageW s'appelle de tout thread
    let keys_file = app.state_dir.join("hotkeys.json");
    let mode_app = app.clone();
    let follow_app = app.clone();

    let engine_thread = std::thread::Builder::new()
        .name("engine".into())
        .stack_size(256 * 1024)
        .spawn(move || {
            let log = logger(&app, console);
            let notify = move |u: Ui| {
                let _ = ui_tx.send(u);
                unsafe {
                    let _ = PostMessageW(HWND(target as *mut _), shell::WM_UI, WPARAM(0), LPARAM(0));
                }
            };
            Engine::new(app, obs_paths, notify, log).run(rx);
        })
        .expect("thread moteur");

    // Menu : pause/manuel en 1 clic, rechargement après injection, ouverture de l'UI.
    let menu = Menu::new();
    let status = MenuItem::new("LiveSetup", false, None);
    let pause = CheckMenuItem::new("Mode manuel (scènes automatiques en pause)", true, false, None);
    let reload = MenuItem::new("Recharger le preset", true, None);
    let open_ui = MenuItem::new("Ouvrir LiveSetup…", true, None);
    let open_live = MenuItem::new("Mode Live (scènes, micro, live)…", true, None);
    let open_ms = MenuItem::new("Multistream & Dual-Preview…", true, None);
    let quit = MenuItem::new("Quitter", true, None);
    let _ = menu.append_items(&[&status, &PredefinedMenuItem::separator(), &open_live, &pause, &reload, &open_ui, &open_ms, &PredefinedMenuItem::separator(), &quit]);

    let (pause_id, reload_id, open_id, quit_id) = (pause.id().clone(), reload.id().clone(), open_ui.id().clone(), quit.id().clone());
    let ms_id = open_ms.id().clone();
    let live_id = open_live.id().clone();
    let menu_tx = tx.clone();
    // muda >= 0.22 : le gestionnaire est un Arc<dyn Fn + Send + Sync>.
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        if e.id == pause_id {
            // État partagé avec l'interface ; le moteur le relit et remet la coche en accord avec lui.
            use livesetup_core::live::{scenes_manual, set_scenes_manual};
            let _ = set_scenes_manual(&mode_app, !scenes_manual(&mode_app));
            let _ = menu_tx.send(Event::Wake);
        } else if e.id == reload_id {
            let _ = menu_tx.send(Event::Reload);
        } else if e.id == open_id {
            // L'UI (WebView2) est un processus séparé, lancé à la demande : 0 Mo quand elle est fermée.
            if let Ok(exe) = std::env::current_exe() {
                let ui = exe.with_file_name("LiveSetup.exe");
                let _ = std::process::Command::new(ui).spawn();
            }
        } else if e.id == ms_id || e.id == live_id {
            let panel = if e.id == live_id { "live" } else { "multistream" };
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe.with_file_name("LiveSetup.exe")).args(["--open", panel]).spawn();
            }
        } else if e.id == quit_id {
            let _ = menu_tx.send(Event::Quit);
            unsafe { PostQuitMessage(0) };
        }
    })));

    foreground::install(tx.clone());
    follows::spawn(follow_app, tx.clone());

    shell::install(shell::Shell {
        hwnd,
        ui: ui_rx,
        engine: tx.clone(),
        menu,
        status,
        manual: pause,
        tray: None,
        tray_tries: 0,
        shown: ("LiveSetup".into(), State::Disconnected),
        keys_file,
        keys: Vec::new(),
    });
    let mut msg = MSG::default();
    loop {
        let r = unsafe { GetMessageW(&mut msg, HWND(std::ptr::null_mut()), 0, 0) };
        if r.0 <= 0 {
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    shell::uninstall();
    let _ = tx.send(Event::Quit);
    let _ = engine_thread.join();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("livesetup-daemon : Windows uniquement");
}
