//! Écoute globale du clavier, de la souris et des touches macro (HID), sans aucun polling.
//!
//! Deux usages, même mécanique :
//! - [`Listener`] (daemon) : prévient quand une touche choisie est pressée, même en plein jeu ;
//! - [`capture`] (interface) : « Appuie sur une touche… ». À lancer dans un processus sans fenêtre au premier
//!   plan ([`capture_process`]) : si le processus de la fenêtre active reçoit du Raw Input et tient le crochet
//!   le plus récent, Windows n'appelle plus aucun crochet clavier (constaté, Windows 11 26300).
//!
//! Sources (toutes ✅ documentées par Microsoft) :
//!
//! | Touche | Source |
//! |---|---|
//! | clavier, pavé numérique, F13-F24, multimédia | `SetWindowsHookExW(WH_KEYBOARD_LL)` |
//! | Mouse4 / Mouse5 | `WH_MOUSE_LL`, posé seulement si un bouton de souris est choisi |
//! | touches macro, Consumer Control | Raw Input (`WM_INPUT`, `RIDEV_INPUTSINK`), seulement si besoin |
//! | secours en fenêtre administrateur | `RegisterHotKey` (mode « réservée à LiveSetup ») |
//!
//! Vie privée : chaque touche est comparée aux touches choisies puis oubliée. Rien n'est écrit, journalisé ni
//! transmis. Le crochet est retiré quand OBS est fermé.
//!
//! Les claviers sont lus **passivement** : aucune commande ne leur est envoyée. Un clavier Corsair
//! n'émet ses touches G vers le PC que dans le mode « logiciel » que son pilote active ; sans rapport
//! reçu, le repli est d'affecter F13 à F18 aux touches G dans iCUE.

use crate::hotkeys::{find, Action, Binding, HidKey, Key, Spot, CORSAIR_VID};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Une collection HID (un clavier en expose plusieurs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    pub vid: u16,
    pub pid: u16,
    pub page: u16,
    pub usage: u16,
}

const CONSUMER: u16 = 0x0C;
const VENDOR: u16 = 0xFF00;

/// Au-delà, deux « enfoncée » de suite sont deux appuis (la répétition clavier démarre en 1 s au plus).
/// Utile si le relâchement n'a pas été vu (fenêtre administrateur, écran de verrouillage).
const REPEAT: Duration = Duration::from_millis(1200);

/// Touche macro Corsair `i` dans ce rapport. Rapport 0x03 : un bit par touche, octet `i / 8`, bit `i % 8`,
/// après l'identifiant (source : ckb-next et `hid-corsair`). `None` = rapport d'un autre type.
fn corsair_down(d: &Device, data: &[u8], i: u8) -> Option<bool> {
    if d.vid != CORSAIR_VID || d.page < VENDOR || data.first() != Some(&3) {
        return None;
    }
    data.get(1 + i as usize / 8).map(|b| b >> (i % 8) & 1 == 1)
}

/// La touche est-elle enfoncée dans ce rapport ? `None` = le rapport ne la concerne pas.
fn hid_down(key: Key, d: &Device, data: &[u8], usages: Option<&[u16]>) -> Option<bool> {
    match key {
        Key::Corsair(i) => corsair_down(d, data, i),
        Key::Hid(h) if (h.vid, h.pid, h.page, h.usage) == (d.vid, d.pid, d.page, d.usage) => match h.spot {
            Spot::Usage(u) => usages.map(|l| l.contains(&u)),
            Spot::Bit { report, byte, mask } => (data.first() == Some(&report)).then(|| data.get(byte as usize).is_some_and(|b| b & mask == mask)),
        },
        _ => None,
    }
}

/// Décide quoi faire de chaque touche. Sans Windows : testable.
#[derive(Default)]
pub struct Matcher {
    keys: Vec<(Action, Binding)>,
    consume: bool,
    /// Touches choisies encore enfoncées : (touche, dernier signal, avalée).
    held: Vec<(Key, Instant, bool)>,
    /// Touches HID enfoncées, dans l'ordre de `keys`.
    hid: Vec<bool>,
}

impl Matcher {
    pub fn new(keys: Vec<(Action, Binding)>, consume: bool) -> Self {
        Matcher { hid: vec![false; keys.len()], keys, consume, held: Vec::new() }
    }

    /// Touche enfoncée : (action à lancer, touche à avaler). `busy` : une capture est en cours dans
    /// l'interface, la touche lui revient.
    pub fn down(&mut self, key: Key, mods: u32, now: Instant, busy: impl FnOnce() -> bool) -> (Option<Action>, bool) {
        if !self.keys.iter().any(|(_, b)| b.key == key) {
            return (None, false);
        }
        if let Some(h) = self.held.iter_mut().find(|h| h.0 == key) {
            let repeat = now.saturating_duration_since(h.1) < REPEAT;
            h.1 = now;
            if repeat {
                return (None, h.2);
            }
            self.held.retain(|h| h.0 != key);
        }
        let action = find(&self.keys, key, mods).filter(|_| !busy());
        let swallow = action.is_some() && self.consume;
        self.held.push((key, now, swallow));
        (action, swallow)
    }

    /// Touche relâchée : à avaler si l'appui l'a été.
    pub fn up(&mut self, key: Key) -> bool {
        let swallow = self.held.iter().any(|h| h.0 == key && h.2);
        self.held.retain(|h| h.0 != key);
        swallow
    }

    /// Rapport HID : actions des touches qui viennent d'être enfoncées.
    pub fn report(&mut self, d: &Device, data: &[u8], usages: Option<&[u16]>, mods: u32, busy: impl Fn() -> bool) -> Vec<Action> {
        let mut pressed: Vec<Key> = Vec::new();
        for (i, (_, b)) in self.keys.iter().enumerate() {
            if let Some(on) = hid_down(b.key, d, data, usages) {
                if on && !self.hid[i] && !pressed.contains(&b.key) {
                    pressed.push(b.key);
                }
                self.hid[i] = on;
            }
        }
        if pressed.is_empty() || busy() {
            return Vec::new();
        }
        pressed.into_iter().filter_map(|k| find(&self.keys, k, mods)).collect()
    }
}

/// Reconnaît une touche HID inconnue pendant la capture.
///
/// Rapport propriétaire : la signification des octets n'est pas publiée. Une touche se reconnaît à son
/// aller-retour : des bits s'allument dans **un seul** octet puis s'éteignent en moins de 3 s. Les rapports
/// de batterie, de position ou de compteur ne font pas ça.
#[derive(Default)]
pub struct Learner {
    /// (appareil, identifiant du rapport) → dernier contenu, heure, nombre reçu.
    last: HashMap<(isize, u8), (Vec<u8>, Instant, u32)>,
    usages: HashMap<isize, Vec<u16>>,
}

/// Au-delà, ce rapport est un flux (capteur, souris), pas une touche.
const STREAM: u32 = 12;

impl Learner {
    pub fn feed(&mut self, dev: isize, d: &Device, data: &[u8], usages: Option<&[u16]>, now: Instant) -> Option<Key> {
        let hid = |spot| Key::Hid(HidKey { vid: d.vid, pid: d.pid, page: d.page, usage: d.usage, spot });
        if d.page == CONSUMER {
            let new = usages?.to_vec();
            let old = self.usages.insert(dev, new.clone()).unwrap_or_default();
            return new.into_iter().find(|u| *u != 0 && !old.contains(u)).map(|u| hid(Spot::Usage(u)));
        }
        let id = *data.first()?;
        let count = self.last.get(&(dev, id)).map_or(1, |l| l.2 + 1);
        let prev = self.last.insert((dev, id), (data.to_vec(), now, count));
        // Corsair : emplacement connu, reconnu dès l'appui.
        let mut lit = (120u8..=143).filter(|i| corsair_down(d, data, *i) == Some(true) && Key::Corsair(*i).known());
        if let (Some(i), None) = (lit.next(), lit.next()) {
            let was = prev.as_ref().and_then(|p| corsair_down(d, &p.0, i)).unwrap_or(false);
            return (!was).then_some(Key::Corsair(i));
        }
        let (old, at, _) = prev.filter(|_| count <= STREAM)?;
        let mut diff = old.iter().zip(data).enumerate().skip(1).filter(|(_, (a, b))| a != b);
        let (byte, (a, b)) = diff.next()?;
        let held = now.saturating_duration_since(at);
        let one_key = old.len() == data.len() && diff.next().is_none() && a & b == *b && byte < 256;
        let known = d.vid == CORSAIR_VID && id == 3 && Key::Corsair(((byte - 1) * 8) as u8 + (a ^ b).trailing_zeros() as u8).known();
        (one_key && !known && (Duration::from_millis(15)..Duration::from_secs(3)).contains(&held)).then(|| hid(Spot::Bit { report: id, byte: byte as u8, mask: a ^ b }))
    }
}

/// Résultat d'une capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Captured {
    Key(Binding),
    /// Échap, ou [`cancel_capture`].
    Cancelled,
    /// Aucune touche pendant [`CAPTURE_TIMEOUT`].
    TimedOut,
}

pub const CAPTURE_TIMEOUT: Duration = Duration::from_secs(20);

impl Captured {
    /// Une ligne, du processus de capture vers l'interface.
    pub fn line(&self) -> String {
        match self {
            Captured::Key(b) => format!("key {}", b.text()),
            Captured::Cancelled => "cancelled".into(),
            Captured::TimedOut => "timed_out".into(),
        }
    }

    pub fn from_line(s: &str) -> Option<Captured> {
        match s.trim() {
            "cancelled" => Some(Captured::Cancelled),
            "timed_out" => Some(Captured::TimedOut),
            s => crate::hotkeys::parse(s.strip_prefix("key ")?).ok().map(Captured::Key),
        }
    }
}

/// Corps du processus de capture : attend une touche, écrit [`Captured::line`], rend le code de sortie.
/// L'entrée standard qui se ferme annule : c'est aussi ce qui arrive si l'interface s'arrête.
#[cfg(windows)]
pub fn capture_process() -> i32 {
    use std::io::{Read, Write};
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        cancel_capture();
    });
    match capture() {
        Ok(c) => writeln!(std::io::stdout(), "{}", c.line()).map_or(1, |_| 0),
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{e}");
            1
        }
    }
}

/// Ce que le daemon doit écouter.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Watch {
    pub keys: Vec<(Action, Binding)>,
    /// Touche réservée à LiveSetup (sinon le jeu la reçoit aussi).
    pub consume: bool,
    /// OBS est ouvert. Sinon rien n'est écouté : F5 reste F5 dans le navigateur.
    pub armed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
    Press(Action),
    /// Action → `ok`, `shared` (une autre application a réservé la touche, LiveSetup passe avant),
    /// `standby` (OBS fermé), `absent` (clavier débranché), `error`.
    Status(Vec<(Action, &'static str)>),
}

#[cfg(windows)]
pub use win::{cancel_capture, capture, corsair_keyboard, Listener};

#[cfg(windows)]
mod win {
    use super::*;
    use crate::hotkeys::{key_from_hook, MOD_ALT, MOD_ALTGR, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::mpsc::{channel, Receiver, Sender};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Devices::HumanInterfaceDevice::{HidP_GetUsages, HidP_Input, HidP_MaxUsageListLength, HIDP_STATUS_SUCCESS, PHIDP_PREPARSED_DATA};
    use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{CreateMutexW, GetCurrentThread, OpenMutexW, SetThreadPriority, SYNCHRONIZATION_SYNCHRONIZE, THREAD_PRIORITY_HIGHEST};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    use windows::Win32::UI::Input::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    const WM_CMD: u32 = WM_APP + 1;
    const TIMER_RETRY: usize = 1;
    const TIMER_SETTLE: usize = 2;
    const TIMER_LIMIT: usize = 3;
    /// Marque les touches envoyées par LiveSetup lui-même.
    const TAG: usize = 0x4C53_4B59;
    /// Existe tant qu'une capture est en cours : le daemon laisse passer les touches. Windows le
    /// supprime tout seul si l'interface s'arrête.
    const CAPTURING: PCWSTR = w!("Local\\LiveSetup.Capture");

    fn capturing() -> bool {
        // ✅ OpenMutexW échoue si le mutex n'existe pas.
        unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, CAPTURING) }.map(|h| unsafe { CloseHandle(h) }).is_ok()
    }

    /// Modificateurs tenus. AltGr arrive comme « Ctrl gauche + Alt droit ».
    fn mods_now() -> u32 {
        let on = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } < 0;
        let (lc, rc, la, ra) = (on(VK_LCONTROL), on(VK_RCONTROL), on(VK_LMENU), on(VK_RMENU));
        let mut m = if ra && lc && !rc && !la {
            MOD_ALTGR
        } else {
            (if lc || rc { MOD_CONTROL } else { 0 }) | (if la || ra { MOD_ALT } else { 0 })
        };
        if on(VK_LSHIFT) || on(VK_RSHIFT) {
            m |= MOD_SHIFT;
        }
        if on(VK_LWIN) || on(VK_RWIN) {
            m |= MOD_WIN;
        }
        m
    }

    /// Alt ou Win relâché sans que Windows ait vu de touche ouvrirait un menu : une touche neutre
    /// (0xE8, non attribuée) l'évite. Même méthode que PowerToys.
    fn neutral_key() {
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0xE8), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
        };
        unsafe { SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32) };
    }

    // ── Appareils ────────────────────────────────────────────────────────────────

    /// Données de description d'une collection (`RIDI_PREPARSEDDATA`), alignées.
    type Parsed = Vec<u64>;

    fn device_info(h: HANDLE) -> Option<Device> {
        let mut info = RID_DEVICE_INFO { cbSize: size_of::<RID_DEVICE_INFO>() as u32, ..Default::default() };
        let mut size = info.cbSize;
        let n = unsafe { GetRawInputDeviceInfoW(h, RIDI_DEVICEINFO, Some(&mut info as *mut _ as *mut c_void), &mut size) };
        if n == u32::MAX || n == 0 || info.dwType != RIM_TYPEHID {
            return None;
        }
        let hid = unsafe { info.Anonymous.hid };
        Some(Device { vid: hid.dwVendorId as u16, pid: hid.dwProductId as u16, page: hid.usUsagePage, usage: hid.usUsage })
    }

    fn preparsed(h: HANDLE) -> Parsed {
        let mut size = 0u32;
        unsafe { GetRawInputDeviceInfoW(h, RIDI_PREPARSEDDATA, None, &mut size) };
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let n = unsafe { GetRawInputDeviceInfoW(h, RIDI_PREPARSEDDATA, Some(buf.as_mut_ptr() as *mut c_void), &mut size) };
        if n == u32::MAX { Vec::new() } else { buf }
    }

    /// Boutons enfoncés d'un rapport, d'après la description de l'appareil. `None` = rapport d'un autre type.
    fn usages(p: &Parsed, page: u16, report: &[u8]) -> Option<Vec<u16>> {
        if p.is_empty() {
            return None;
        }
        let data = PHIDP_PREPARSED_DATA(p.as_ptr() as isize);
        let mut copy = report.to_vec();
        unsafe {
            let mut n = HidP_MaxUsageListLength(HidP_Input, page, data);
            if n == 0 {
                return None;
            }
            let mut list = vec![0u16; n as usize];
            let st = HidP_GetUsages(HidP_Input, page, 0, list.as_mut_ptr(), &mut n, data, &mut copy);
            (st == HIDP_STATUS_SUCCESS).then(|| {
                list.truncate(n as usize);
                list
            })
        }
    }

    fn handles() -> Vec<RAWINPUTDEVICELIST> {
        let size = size_of::<RAWINPUTDEVICELIST>() as u32;
        let mut n = 0u32;
        unsafe { GetRawInputDeviceList(None, &mut n, size) };
        let mut list = vec![RAWINPUTDEVICELIST::default(); n as usize + 8];
        n = list.len() as u32;
        let got = unsafe { GetRawInputDeviceList(Some(list.as_mut_ptr()), &mut n, size) };
        list.truncate(if got == u32::MAX { 0 } else { got as usize });
        list
    }

    /// Collections HID branchées (les claviers et souris classiques n'en font pas partie).
    fn devices() -> Vec<Device> {
        handles().iter().filter(|d| d.dwType == RIM_TYPEHID).filter_map(|d| device_info(d.hDevice)).collect()
    }

    /// Un clavier Corsair est-il branché ? (D'après le nom de ses interfaces clavier.)
    pub fn corsair_keyboard() -> bool {
        let named = |h: HANDLE| {
            let mut n = 0u32;
            unsafe { GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, None, &mut n) };
            let mut buf = vec![0u16; n as usize + 1];
            unsafe { GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, Some(buf.as_mut_ptr() as *mut c_void), &mut n) };
            String::from_utf16_lossy(&buf).to_uppercase().contains("VID_1B1C")
        };
        // Une souris Corsair expose aussi un « clavier » : seule une interface de touches macro compte.
        handles().iter().any(|d| d.dwType == RIM_TYPEKEYBOARD && named(d.hDevice)) && devices().iter().any(|d| d.vid == CORSAIR_VID && matches!((d.page, d.usage), (0xFFC0, 2) | (0xFFC2, 3 | 4)))
    }

    // ── État du thread d'écoute ──────────────────────────────────────────────────

    enum Cmd {
        Watch(Watch),
        Refresh,
        Quit,
    }

    enum Mode {
        Listen { m: Matcher, w: Watch, rx: Receiver<Cmd>, out: Box<dyn Fn(Signal)>, backups: Vec<(Action, bool)>, fired: Option<(Action, Instant)> },
        Capture { learn: Learner, hid: Option<Binding>, got: Option<(Binding, Key)>, end: Option<Captured> },
    }

    struct Ctx {
        hwnd: HWND,
        kb: Option<HHOOK>,
        mouse: Option<HHOOK>,
        raw: Vec<(u16, u16)>,
        devices: HashMap<isize, Option<(Device, Parsed)>>,
        mode: Mode,
    }

    thread_local! {
        static CTX: RefCell<Option<Ctx>> = const { RefCell::new(None) };
    }

    /// Accès à l'état. Pendant un appel imbriqué, `None` : l'évènement est simplement laissé passer.
    fn with<T>(f: impl FnOnce(&mut Ctx) -> T) -> Option<T> {
        CTX.with(|c| c.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
    }

    fn timer(hwnd: HWND, id: usize, every: Option<Duration>) {
        unsafe {
            match every {
                Some(d) => {
                    SetTimer(hwnd, id, d.as_millis() as u32, None);
                }
                None => {
                    let _ = KillTimer(hwnd, id);
                }
            }
        }
    }

    impl Ctx {
        /// Pose, retire ou renouvelle les crochets. Le nouveau est posé avant de retirer l'ancien.
        /// ✅ Windows retire en silence un crochet qui a trop tardé à répondre : `renew` répare ce cas.
        fn hooks(&mut self, kb: bool, mouse: bool, renew: bool) {
            let set = |slot: &mut Option<HHOOK>, want: bool, id: WINDOWS_HOOK_ID, f: HOOKPROC| {
                if want && slot.is_some() && !renew {
                    return;
                }
                let old = slot.take();
                if want {
                    *slot = unsafe { GetModuleHandleW(None).and_then(|m| SetWindowsHookExW(id, f, m, 0)) }.ok();
                }
                if let Some(h) = old {
                    if want && slot.is_none() {
                        *slot = Some(h);
                    } else {
                        let _ = unsafe { UnhookWindowsHookEx(h) };
                    }
                }
            };
            set(&mut self.kb, kb, WH_KEYBOARD_LL, Some(kb_proc));
            set(&mut self.mouse, mouse, WH_MOUSE_LL, Some(mouse_proc));
        }

        /// Collections HID à recevoir. Aucune = aucun réveil.
        fn listen_raw(&mut self, want: Vec<(u16, u16)>) {
            let dev = |(p, u): (u16, u16), flags, hwnd| RAWINPUTDEVICE { usUsagePage: p, usUsage: u, dwFlags: flags, hwndTarget: hwnd };
            let size = size_of::<RAWINPUTDEVICE>() as u32;
            for old in self.raw.iter().filter(|r| !want.contains(r)) {
                let _ = unsafe { RegisterRawInputDevices(&[dev(*old, RIDEV_REMOVE, HWND::default())], size) };
            }
            let hwnd = self.hwnd;
            // Une par une : une collection refusée n'empêche pas les autres.
            self.raw = want.into_iter().filter(|w| unsafe { RegisterRawInputDevices(&[dev(*w, RIDEV_INPUTSINK | RIDEV_DEVNOTIFY, hwnd)], size) }.is_ok()).collect();
        }

        /// Applique la liste du daemon et publie l'état de chaque touche.
        fn apply(&mut self, renew: bool) {
            let Mode::Listen { w, backups, .. } = &mut self.mode else { return };
            for (a, _) in backups.drain(..) {
                let _ = unsafe { UnregisterHotKey(self.hwnd, a.id()) };
            }
            let w = w.clone();
            let has = |f: fn(Key) -> bool| w.armed && w.keys.iter().any(|(_, b)| f(b.key));
            let (kb, mouse) = (has(|k| matches!(k, Key::Vk(_) | Key::Scan(_))), has(|k| matches!(k, Key::Mouse(_))));
            self.hooks(kb, mouse, renew);

            let mut raw: Vec<(u16, u16)> = Vec::new();
            for (_, b) in w.keys.iter().filter(|_| w.armed) {
                match b.key {
                    Key::Corsair(_) => {
                        raw.extend([(0xFFC0, 2), (0xFFC2, 3), (0xFFC2, 4)]);
                        raw.extend(devices().iter().filter(|d| d.vid == CORSAIR_VID && d.page >= VENDOR).map(|d| (d.page, d.usage)));
                    }
                    Key::Hid(h) => raw.push((h.page, h.usage)),
                    _ => {}
                }
            }
            raw.sort_unstable();
            raw.dedup();
            self.listen_raw(raw);

            let hwnd = self.hwnd;
            if let Mode::Listen { backups, .. } = &mut self.mode {
                if w.armed && w.consume {
                    // ✅ RegisterHotKey : ne sert que si le crochet n'a pas vu la touche (il l'avale avant).
                    *backups = w.keys.iter().filter_map(|(a, b)| b.backup().map(|(m, v)| (*a, unsafe { RegisterHotKey(hwnd, a.id(), HOT_KEY_MODIFIERS(m | MOD_NOREPEAT), v) }.is_ok()))).collect();
                }
            }
            self.publish();
        }

        fn publish(&self) {
            let Mode::Listen { w, out, backups, .. } = &self.mode else { return };
            let here = if self.raw.is_empty() { Vec::new() } else { devices() };
            let state = |a: Action, k: Key| match k {
                _ if !w.armed => "standby",
                Key::Vk(_) | Key::Scan(_) if self.kb.is_none() => "error",
                Key::Mouse(_) if self.mouse.is_none() => "error",
                Key::Corsair(_) if !here.iter().any(|d| d.vid == CORSAIR_VID && d.page >= VENDOR) => "absent",
                Key::Hid(h) if !here.iter().any(|d| (d.vid, d.pid, d.page, d.usage) == (h.vid, h.pid, h.page, h.usage)) => "absent",
                _ if backups.contains(&(a, false)) => "shared",
                _ => "ok",
            };
            let list: Vec<_> = w.keys.iter().map(|(a, b)| (*a, state(*a, b.key))).collect();
            // Réveil toutes les 30 s seulement si un crochet a été refusé.
            timer(self.hwnd, TIMER_RETRY, list.iter().any(|s| s.1 == "error").then_some(Duration::from_secs(30)));
            out(Signal::Status(list));
        }

        fn fire(&mut self, a: Action) {
            if let Mode::Listen { out, fired, .. } = &mut self.mode {
                *fired = Some((a, Instant::now()));
                out(Signal::Press(a));
            }
        }

        fn finish(&mut self, c: Captured) {
            if let Mode::Capture { end, .. } = &mut self.mode {
                end.get_or_insert(c);
                unsafe { PostQuitMessage(0) };
            }
        }

        /// Touche ou bouton vu par un crochet. Renvoie (avaler, neutraliser Alt / Win).
        fn key(&mut self, key: Key, down: bool) -> (bool, bool) {
            let mods = if down { mods_now() } else { 0 };
            match &mut self.mode {
                Mode::Listen { m, .. } => {
                    if !down {
                        return (m.up(key), false);
                    }
                    let (a, swallow) = m.down(key, mods, Instant::now(), capturing);
                    if let Some(a) = a {
                        self.fire(a);
                    }
                    (swallow, a.is_some() && swallow && mods & (MOD_ALT | MOD_WIN) != 0)
                }
                Mode::Capture { got, .. } => {
                    if key == Key::Vk(VK_ESCAPE.0) {
                        if down && got.is_none() {
                            self.finish(Captured::Cancelled);
                        }
                        return (true, false);
                    }
                    match got {
                        None if down => {
                            // Attend le relâchement : la répétition de la touche n'atteint ni la page ni le daemon.
                            *got = Some((Binding { mods, key }, key));
                            timer(self.hwnd, TIMER_SETTLE, Some(Duration::from_millis(600)));
                            (true, mods & (MOD_ALT | MOD_WIN) != 0)
                        }
                        Some((b, k)) if !down && *k == key => {
                            let b = *b;
                            self.finish(Captured::Key(b));
                            (true, false)
                        }
                        _ => (down, false),
                    }
                }
            }
        }

        fn raw_input(&mut self, lp: LPARAM) {
            let header = size_of::<RAWINPUTHEADER>();
            let hraw = HRAWINPUT(lp.0 as *mut c_void);
            let mut size = 0u32;
            unsafe { GetRawInputData(hraw, RID_INPUT, None, &mut size, header as u32) };
            if (size as usize) < header + 8 || size > 64 * 1024 {
                return;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let n = unsafe { GetRawInputData(hraw, RID_INPUT, Some(buf.as_mut_ptr() as *mut c_void), &mut size, header as u32) };
            if n == u32::MAX || n as usize > buf.len() * 8 {
                return;
            }
            // SAFETY : tampon de `n` octets, aligné sur 8, rempli par Windows.
            let (head, bytes) = unsafe { (*(buf.as_ptr() as *const RAWINPUTHEADER), std::slice::from_raw_parts(buf.as_ptr() as *const u8, n as usize)) };
            if head.dwType != RIM_TYPEHID.0 {
                return;
            }
            let int = |at: usize| u32::from_ne_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]) as usize;
            let (len, count) = (int(header), int(header + 4));
            if len == 0 {
                return;
            }
            let id = head.hDevice.0 as isize;
            let Some((d, parsed)) = self.devices.entry(id).or_insert_with(|| device_info(head.hDevice).map(|d| (d, if d.page == CONSUMER { preparsed(head.hDevice) } else { Vec::new() }))) else { return };
            let d = *d;
            let reports: Vec<(&[u8], Option<Vec<u16>>)> = bytes[header + 8..].chunks_exact(len).take(count).map(|r| (r, if d.page == CONSUMER { usages(parsed, d.page, r) } else { None })).collect();
            for (r, used) in reports {
                let mut fire = Vec::new();
                match &mut self.mode {
                    Mode::Listen { m, .. } => fire = m.report(&d, r, used.as_deref(), mods_now(), capturing),
                    Mode::Capture { learn, hid, got, .. } => {
                        let key = learn.feed(id, &d, r, used.as_deref(), Instant::now());
                        if let (Some(key), None, None) = (key, &hid, &got) {
                            // Une touche normale peut aussi apparaître dans les rapports du clavier : le
                            // crochet clavier a 150 ms pour la réclamer.
                            *hid = Some(Binding { mods: mods_now(), key });
                            timer(self.hwnd, TIMER_SETTLE, Some(Duration::from_millis(150)));
                        }
                    }
                }
                for a in fire {
                    self.fire(a);
                }
            }
        }

        fn on_timer(&mut self, id: usize) {
            match id {
                TIMER_RETRY => self.apply(true),
                TIMER_LIMIT => self.finish(Captured::TimedOut),
                TIMER_SETTLE => {
                    let Mode::Capture { hid, got, .. } = &self.mode else { return };
                    if let Some(b) = got.map(|g| g.0).or(*hid) {
                        self.finish(Captured::Key(b));
                    }
                }
                _ => {}
            }
        }

        fn commands(&mut self) {
            let Mode::Listen { rx, .. } = &self.mode else { return self.finish(Captured::Cancelled) };
            let list: Vec<Cmd> = rx.try_iter().collect();
            for c in list {
                match c {
                    Cmd::Watch(new) => {
                        if let Mode::Listen { m, w, .. } = &mut self.mode {
                            *m = Matcher::new(new.keys.clone(), new.consume);
                            *w = new;
                        }
                        self.apply(false);
                    }
                    Cmd::Refresh => {
                        let (kb, mouse) = (self.kb.is_some(), self.mouse.is_some());
                        self.hooks(kb, mouse, true);
                    }
                    Cmd::Quit => unsafe { PostQuitMessage(0) },
                }
            }
        }

        /// Retire tout ce qui a été posé.
        fn close(mut self) -> Mode {
            self.hooks(false, false, false);
            self.listen_raw(Vec::new());
            if let Mode::Listen { backups, .. } = &self.mode {
                for (a, _) in backups {
                    let _ = unsafe { UnregisterHotKey(self.hwnd, a.id()) };
                }
            }
            let _ = unsafe { DestroyWindow(self.hwnd) };
            self.mode
        }
    }

    /// Les essais automatiques n'agissent que sur leurs propres touches, jamais sur celles de l'utilisateur.
    #[cfg(test)]
    pub(super) static ONLY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn ours(extra: usize) -> bool {
        #[cfg(test)]
        {
            let only = ONLY.load(Ordering::Relaxed);
            if only != 0 && extra != only {
                return false;
            }
        }
        extra != TAG
    }

    unsafe extern "system" fn kb_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            // SAFETY : pour HC_ACTION, lParam pointe sur un KBDLLHOOKSTRUCT valide pendant l'appel.
            let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
            if ours(k.dwExtraInfo) {
                if let Some(key) = key_from_hook(k.vkCode, k.scanCode, k.flags.contains(LLKHF_EXTENDED)) {
                    let (swallow, neutral) = with(|c| c.key(key, !k.flags.contains(LLKHF_UP))).unwrap_or_default();
                    if neutral {
                        neutral_key();
                    }
                    if swallow {
                        return LRESULT(1);
                    }
                }
            }
        }
        unsafe { CallNextHookEx(None, code, wp, lp) }
    }

    unsafe extern "system" fn mouse_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // Un déplacement de souris repart tout de suite : seuls les deux boutons latéraux sont regardés.
        if code == HC_ACTION as i32 && matches!(wp.0 as u32, WM_XBUTTONDOWN | WM_XBUTTONUP) {
            // SAFETY : pour HC_ACTION, lParam pointe sur un MSLLHOOKSTRUCT valide pendant l'appel.
            let m = unsafe { &*(lp.0 as *const MSLLHOOKSTRUCT) };
            let n = (m.mouseData >> 16) as u8;
            if ours(m.dwExtraInfo) && matches!(n, 1 | 2) {
                let (swallow, neutral) = with(|c| c.key(Key::Mouse(3 + n), wp.0 as u32 == WM_XBUTTONDOWN)).unwrap_or_default();
                if neutral {
                    neutral_key();
                }
                if swallow {
                    return LRESULT(1);
                }
            }
        }
        unsafe { CallNextHookEx(None, code, wp, lp) }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_INPUT => {
                with(|c| c.raw_input(lp));
                return unsafe { DefWindowProcW(hwnd, msg, wp, lp) }; // libère le rapport
            }
            WM_INPUT_DEVICE_CHANGE => {
                with(|c| {
                    c.devices.clear();
                    c.publish();
                });
            }
            WM_HOTKEY => {
                with(|c| {
                    let Mode::Listen { fired, .. } = &c.mode else { return };
                    let Some(a) = Action::from_id(wp.0) else { return };
                    let twice = fired.is_some_and(|(f, at)| f == a && at.elapsed() < Duration::from_millis(250));
                    if !twice && !capturing() {
                        c.fire(a);
                    }
                });
            }
            WM_TIMER => {
                with(|c| c.on_timer(wp.0));
            }
            WM_CMD => {
                with(Ctx::commands);
            }
            _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        }
        LRESULT(0)
    }

    fn window() -> windows::core::Result<HWND> {
        // SAFETY : classe et fenêtre privées à ce processus ; la procédure ne touche qu'à CTX.
        unsafe {
            let inst = GetModuleHandleW(None)?.into();
            let class = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst, lpszClassName: w!("LiveSetupKeys"), ..Default::default() };
            RegisterClassW(&class);
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("LiveSetupKeys"), w!("LiveSetup"), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, inst, None)
        }
    }

    /// Boucle de messages jusqu'à `PostQuitMessage`. Priorité haute : le clavier de tout le PC attend la
    /// réponse du crochet, même quand un jeu prend tout le processeur.
    fn pump() {
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                DispatchMessageW(&msg);
            }
        }
    }

    fn post(hwnd: isize) {
        let _ = unsafe { PostMessageW(HWND(hwnd as *mut c_void), WM_CMD, WPARAM(0), LPARAM(0)) };
    }

    /// Écoute du daemon, dans son propre thread. Aucun crochet tant que [`Listener::set`] n'a rien demandé.
    pub struct Listener {
        hwnd: isize,
        tx: Sender<Cmd>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Listener {
        pub fn start(out: impl Fn(Signal) + Send + 'static) -> crate::Result<Listener> {
            let fail = |e: String| crate::Error::Config(format!("écoute du clavier impossible : {e}"));
            let (tx, rx) = channel();
            let (ready, wait) = channel();
            let thread = std::thread::Builder::new()
                .name("touches".into())
                .stack_size(256 * 1024)
                .spawn(move || {
                    let hwnd = match window() {
                        Ok(h) => h,
                        Err(e) => return drop(ready.send(Err(e.to_string()))),
                    };
                    let mode = Mode::Listen { m: Matcher::default(), w: Watch::default(), rx, out: Box::new(out), backups: Vec::new(), fired: None };
                    CTX.with(|c| *c.borrow_mut() = Some(Ctx { hwnd, kb: None, mouse: None, raw: Vec::new(), devices: HashMap::new(), mode }));
                    let _ = ready.send(Ok(hwnd.0 as isize));
                    pump();
                    if let Some(c) = CTX.with(|c| c.borrow_mut().take()) {
                        c.close();
                    }
                })
                .map_err(|e| fail(e.to_string()))?;
            let hwnd = wait.recv().map_err(|e| fail(e.to_string()))?.map_err(fail)?;
            Ok(Listener { hwnd, tx, thread: Some(thread) })
        }

        fn send(&self, c: Cmd) {
            if self.tx.send(c).is_ok() {
                post(self.hwnd);
            }
        }

        pub fn set(&self, w: Watch) {
            self.send(Cmd::Watch(w));
        }

        /// Renouvelle les crochets posés (Windows peut les avoir retirés sans prévenir).
        pub fn refresh(&self) {
            self.send(Cmd::Refresh);
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            self.send(Cmd::Quit);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    static BUSY: AtomicBool = AtomicBool::new(false);
    static STOP: AtomicBool = AtomicBool::new(false);
    static WINDOW: AtomicIsize = AtomicIsize::new(0);

    /// Annule la capture en cours (fenêtre quittée, panneau fermé…).
    pub fn cancel_capture() {
        STOP.store(true, Ordering::SeqCst);
        let h = WINDOW.load(Ordering::SeqCst);
        if h != 0 {
            post(h);
        }
    }

    /// Attend une touche : clavier, souris et HID en même temps. Bloquant ; une seule capture à la fois.
    /// La touche n'atteint aucune autre application, et le daemon l'ignore.
    pub fn capture() -> crate::Result<Captured> {
        if BUSY.swap(true, Ordering::SeqCst) {
            return Err(crate::Error::Config("une touche est déjà attendue".into()));
        }
        // STOP n'est remis à zéro qu'à la fin : une annulation arrivée juste avant compte.
        let r = std::thread::Builder::new().name("capture".into()).spawn(capture_thread).map(|t| t.join());
        WINDOW.store(0, Ordering::SeqCst);
        STOP.store(false, Ordering::SeqCst);
        BUSY.store(false, Ordering::SeqCst);
        match r {
            Ok(Ok(Ok(c))) => Ok(c),
            Ok(Ok(Err(e))) => Err(crate::Error::Config(format!("écoute du clavier impossible : {e}"))),
            _ => Err(crate::Error::Config("écoute du clavier impossible".into())),
        }
    }

    fn capture_thread() -> windows::core::Result<Captured> {
        let hwnd = window()?;
        let flag = unsafe { CreateMutexW(None, false, CAPTURING) };
        let mode = Mode::Capture { learn: Learner::default(), hid: None, got: None, end: None };
        let mut c = Ctx { hwnd, kb: None, mouse: None, raw: Vec::new(), devices: HashMap::new(), mode };
        c.hooks(true, true, false);
        let mut raw: Vec<(u16, u16)> = devices().iter().filter(|d| d.page >= VENDOR || (d.page, d.usage) == (CONSUMER, 1)).map(|d| (d.page, d.usage)).collect();
        raw.sort_unstable();
        raw.dedup();
        c.listen_raw(raw);
        let ok = c.kb.is_some();
        CTX.with(|x| *x.borrow_mut() = Some(c));
        WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);
        if STOP.load(Ordering::SeqCst) {
            post(hwnd.0 as isize);
        }
        timer(hwnd, TIMER_LIMIT, Some(CAPTURE_TIMEOUT));
        if ok {
            pump();
        }
        let mode = CTX.with(|x| x.borrow_mut().take()).map(Ctx::close);
        if let Ok(h) = flag {
            let _ = unsafe { CloseHandle(h) };
        }
        match mode {
            Some(Mode::Capture { end: Some(e), .. }) => Ok(e),
            _ => Err(windows::core::Error::from_win32()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkeys::{parse, Hotkeys, MOD_ALT};

    const K95: Device = Device { vid: CORSAIR_VID, pid: 0x1B2D, page: 0xFFC0, usage: 2 };

    /// Rapport Corsair 0x03 avec ces touches enfoncées.
    fn corsair(keys: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; 64];
        r[0] = 3;
        for k in keys {
            r[1 + *k as usize / 8] |= 1 << (k % 8);
        }
        r
    }

    fn matcher(pairs: &[(Action, &str)], consume: bool) -> Matcher {
        Matcher::new(pairs.iter().map(|(a, t)| (*a, parse(t).unwrap())).collect(), consume)
    }

    #[test]
    fn captured_keys_survive_the_trip_between_processes() {
        for t in ["Num4", "Ctrl+Shift+M", "AltGr+E", "G1", "F13", "Mouse4", "NumPlus", "MediaPlayPause", "VkE8", "OemDE"] {
            let c = Captured::Key(parse(t).unwrap());
            assert_eq!(Captured::from_line(&format!("{}\r\n", c.line())), Some(c), "{t}");
        }
        for spot in [Spot::Usage(0x192), Spot::Bit { report: 3, byte: 16, mask: 2 }] {
            let c = Captured::Key(Binding { mods: MOD_ALT, key: Key::Hid(HidKey { vid: 0x46D, pid: 0xC33F, page: 0xFF00, usage: 1, spot }) });
            assert_eq!(Captured::from_line(&c.line()), Some(c));
        }
        for c in [Captured::Cancelled, Captured::TimedOut] {
            assert_eq!(Captured::from_line(&c.line()), Some(c));
        }
        assert_eq!(Captured::from_line(""), None);
        assert_eq!(Captured::from_line("key "), None);
    }

    #[test]
    fn one_press_fires_once_and_is_swallowed_whole() {
        let mut m = matcher(&[(Action::Game, "Num4"), (Action::PauseScene, "F4")], true);
        let (k, t) = (Key::Vk(0x64), Instant::now());
        assert_eq!(m.down(k, 0, t, || false), (Some(Action::Game), true));
        for i in 1..40 {
            assert_eq!(m.down(k, 0, t + Duration::from_millis(500 + 30 * i), || false), (None, true), "répétition");
        }
        assert!(m.up(k) && !m.up(k));
        assert_eq!(m.down(k, 0, t + Duration::from_secs(2), || false).0, Some(Action::Game), "nouvel appui immédiat");
        assert_eq!(m.down(k, 0, t + Duration::from_secs(9), || false).0, Some(Action::Game), "relâchement jamais vu");
        assert_eq!(m.down(Key::Vk(0x41), 0, t, || false), (None, false), "autre touche : jamais touchée");
        assert!(!m.up(Key::Vk(0x41)));
        // Alt+F4, puis Alt lâché avant F4 : la répétition de F4 ne doit rien lancer.
        let f4 = Key::Vk(0x73);
        assert_eq!(m.down(f4, MOD_ALT, t, || false), (None, false));
        assert_eq!(m.down(f4, 0, t + Duration::from_millis(500), || false), (None, false));
        assert!(!m.up(f4));
    }

    #[test]
    fn keys_reach_the_game_when_asked_and_the_capture_first() {
        let mut m = matcher(&[(Action::Game, "F2")], false);
        let (k, t) = (Key::Vk(0x71), Instant::now());
        assert_eq!(m.down(k, 0, t, || false), (Some(Action::Game), false), "laissée passer");
        assert!(!m.up(k));
        let mut m = matcher(&[(Action::Game, "F2")], true);
        assert_eq!(m.down(k, 0, t, || true), (None, false), "capture en cours : la touche lui revient");
    }

    #[test]
    fn corsair_g_keys_fire_on_press_only() {
        let keys: Vec<String> = (1..=6).map(|i| format!("G{i}")).collect();
        let list: Vec<(Action, &str)> = Action::ALL.into_iter().zip(keys.iter().map(String::as_str)).collect();
        let mut m = matcher(&list, true);
        for (i, (a, _)) in list.iter().enumerate() {
            let k = 120 + i as u8;
            assert_eq!(m.report(&K95, &corsair(&[k]), None, 0, || false), [*a], "G{}", i + 1);
            assert!(m.report(&K95, &corsair(&[k, 30]), None, 0, || false).is_empty(), "G tenue, autre touche pressée");
            assert!(m.report(&K95, &corsair(&[]), None, 0, || false).is_empty());
        }
        assert_eq!(m.report(&K95, &corsair(&[120, 121]), None, 0, || false).len(), 2);
        m.report(&K95, &corsair(&[]), None, 0, || false);
        assert!(m.report(&K95, &corsair(&[120]), None, 0, || true).is_empty(), "capture en cours");
        assert!(m.report(&K95, &corsair(&[120]), None, 0, || false).is_empty(), "toujours le même appui");
        let logitech = Device { vid: 0x046D, ..K95 };
        assert!(m.report(&logitech, &corsair(&[121]), None, 0, || false).is_empty());
        assert!(m.report(&K95, &[3, 0], None, 0, || false).is_empty(), "rapport court");
        assert!(m.report(&K95, &[], None, 0, || false).is_empty());
    }

    #[test]
    fn capture_learns_corsair_keys_but_not_the_typing_ones() {
        for i in 0..6u8 {
            let mut l = Learner::default();
            assert_eq!(l.feed(1, &K95, &corsair(&[120 + i]), None, Instant::now()), Some(Key::Corsair(120 + i)));
            assert_eq!(l.feed(1, &K95, &corsair(&[120 + i]), None, Instant::now()), None, "même appui");
        }
        let mut l = Learner::default();
        assert_eq!(l.feed(1, &K95, &corsair(&[]), None, Instant::now()), None);
        assert_eq!(l.feed(1, &K95, &[3; 64], None, Instant::now()), None, "rapport d'état : plusieurs « touches » à la fois");
    }

    #[test]
    fn capture_learns_an_unknown_vendor_key() {
        let d = Device { vid: 0x373B, pid: 0x101B, page: 0xFF02, usage: 1 };
        let (mut l, t) = (Learner::default(), Instant::now());
        assert_eq!(l.feed(7, &d, &[2, 0, 0x10, 0], None, t), None, "attend le relâchement");
        let key = l.feed(7, &d, &[2, 0, 0, 0], None, t + Duration::from_millis(90)).unwrap();
        assert_eq!(key, Key::Hid(HidKey { vid: 0x373B, pid: 0x101B, page: 0xFF02, usage: 1, spot: Spot::Bit { report: 2, byte: 2, mask: 0x10 } }));
        // La touche apprise fonctionne, seule ou avec une autre, et seulement sur ce rapport.
        let mut m = Matcher::new(vec![(Action::Mute, Binding { mods: 0, key })], true);
        assert_eq!(m.report(&d, &[2, 1, 0x10, 0], None, 0, || false), [Action::Mute]);
        assert!(m.report(&d, &[9, 0, 0, 0], None, 0, || false).is_empty() && m.report(&d, &[2, 0, 0x30, 0], None, 0, || false).is_empty());
        m.report(&d, &[2, 0, 0, 0], None, 0, || false);
        assert!(m.report(&d, &[9, 0, 0x10, 0], None, 0, || false).is_empty());
        // Compteur, batterie, changement sur plusieurs octets, flux continu : pas une touche.
        let ms = Duration::from_millis;
        assert_eq!(l.feed(7, &d, &[4, 8, 0, 0], None, t), None);
        assert_eq!(l.feed(7, &d, &[4, 9, 0, 0], None, t + ms(50)), None, "compteur");
        assert_eq!(l.feed(7, &d, &[4, 1, 0, 0], None, t + Duration::from_secs(9)), None, "9 s plus tard");
        assert_eq!(l.feed(7, &d, &[5, 3, 3, 0], None, t), None);
        assert_eq!(l.feed(7, &d, &[5, 1, 1, 0], None, t + ms(50)), None, "deux octets");
        for i in 0..STREAM {
            l.feed(7, &d, &[6, 1, 1, i as u8], None, t);
        }
        l.feed(7, &d, &[6, 0x10, 0, 0], None, t + ms(20));
        assert_eq!(l.feed(7, &d, &[6, 0, 0, 0], None, t + ms(60)), None, "flux");
    }

    #[test]
    fn capture_learns_a_consumer_control_key() {
        let d = Device { page: CONSUMER, usage: 1, ..K95 };
        let mut l = Learner::default();
        let key = l.feed(1, &d, &[2, 0x83, 1], Some(&[0x183]), Instant::now()).unwrap();
        assert_eq!(l.feed(1, &d, &[2, 0, 0], Some(&[]), Instant::now()), None);
        let mut m = Matcher::new(vec![(Action::Ending, Binding { mods: 0, key })], true);
        assert_eq!(m.report(&d, &[2, 0x83, 1], Some(&[0x183]), 0, || false), [Action::Ending]);
        assert!(m.report(&d, &[2, 0, 0], Some(&[]), 0, || false).is_empty());
        assert!(m.report(&d, &[2, 0x84, 1], Some(&[0x184]), 0, || false).is_empty());
    }

    /// Vrai crochet Windows, avec des touches envoyées par le test. Les touches de l'utilisateur sont
    /// ignorées. À lancer à la main : `cargo test -p livesetup-core -- --ignored --test-threads=1 real_`.
    #[cfg(windows)]
    mod real {
        use super::*;
        use std::sync::atomic::Ordering;
        use std::sync::mpsc::channel;
        use windows::Win32::UI::Input::KeyboardAndMouse::*;

        const MARK: usize = 0x7E57;

        fn send(vk: u16, scan: u16, ext: bool, up: bool) {
            let mut f = KEYBD_EVENT_FLAGS(0);
            if ext {
                f |= KEYEVENTF_EXTENDEDKEY;
            }
            if up {
                f |= KEYEVENTF_KEYUP;
            }
            let i = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: f, time: 0, dwExtraInfo: MARK } } };
            unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
        }

        fn tap(vk: u16, scan: u16, ext: bool) {
            send(vk, scan, ext, false);
            std::thread::sleep(Duration::from_millis(30));
            send(vk, scan, ext, true);
        }

        #[test]
        #[ignore = "envoie de vraies touches à Windows"]
        fn real_hook_sees_every_kind_of_key() {
            super::super::win::ONLY.store(MARK, Ordering::SeqCst);
            let h = Hotkeys { starting: "F13".into(), game: "Num4".into(), just_chatting: "F24".into(), pause_scene: "NumEnter".into(), ending: "NumPlus".into(), camera: "Pause".into(), mute: "ScrollLock".into(), ..Default::default() };
            let (tx, rx) = channel();
            let l = Listener::start(move |s| drop(tx.send(s))).unwrap();
            let next = || rx.recv_timeout(Duration::from_millis(400)).ok();
            // OBS fermé : rien n'est écouté.
            l.set(Watch { keys: h.bindings(), consume: true, armed: false });
            assert!(matches!(next(), Some(Signal::Status(s)) if s.len() == 7 && s.iter().all(|x| x.1 == "standby")));
            tap(0x7C, 0x64, false);
            assert_eq!(next(), None);
            l.set(Watch { keys: h.bindings(), consume: true, armed: true });
            let Some(Signal::Status(s)) = next() else { panic!("état attendu") };
            assert!(s.iter().all(|x| x.1 == "ok" || x.1 == "shared"), "{s:?}");
            let mut slowest = Duration::ZERO;
            for (vk, scan, ext, a) in [
                (0x7C, 0x64, false, Action::Starting),
                (0x64, 0x4B, false, Action::Game),
                (0x25, 0x4B, false, Action::Game), // Num4, Verr Num éteint
                (0x87, 0x76, false, Action::JustChatting),
                (0x0D, 0x1C, true, Action::PauseScene),
                (0x6B, 0x4E, false, Action::Ending),
                (0x13, 0x45, false, Action::Camera),
                (0x91, 0x46, false, Action::Mute),
            ] {
                let t = Instant::now();
                send(vk, scan, ext, false);
                assert_eq!(next(), Some(Signal::Press(a)), "touche {vk:02X}");
                slowest = slowest.max(t.elapsed());
                send(vk, scan, ext, false); // répétition
                send(vk, scan, ext, true);
            }
            assert_eq!(next(), None, "une action par appui");
            l.refresh();
            std::thread::sleep(Duration::from_millis(50));
            tap(0x7C, 0x64, false);
            assert_eq!(next(), Some(Signal::Press(Action::Starting)), "crochet renouvelé");
            println!("délai maximum : {slowest:?}");
            // Réservée : Windows et le jeu ne voient pas la touche. Partagée : ils la voient.
            let seen = |consume| {
                l.set(Watch { keys: h.bindings(), consume, armed: true });
                assert!(matches!(next(), Some(Signal::Status(_))));
                send(0x7C, 0x64, false, false);
                assert_eq!(next(), Some(Signal::Press(Action::Starting)));
                let down = unsafe { GetAsyncKeyState(0x7C) } < 0;
                send(0x7C, 0x64, false, true);
                down
            };
            assert_eq!((seen(true), seen(false), seen(true)), (false, true, false));
            // Pendant une capture, la touche revient à la capture et rien n'est lancé.
            let cap = std::thread::spawn(capture);
            std::thread::sleep(Duration::from_millis(300));
            tap(0x64, 0x4B, false);
            assert_eq!(cap.join().unwrap().unwrap(), Captured::Key(parse("Num4").unwrap()));
            assert_eq!(next(), None);
            drop(l);
            tap(0x7C, 0x64, false);
            assert!(rx.try_recv().is_err(), "plus rien après l'arrêt");
        }

        #[test]
        #[ignore = "envoie de vraies touches à Windows"]
        fn real_capture_combinations_and_cancel() {
            super::super::win::ONLY.store(MARK, Ordering::SeqCst);
            let run = |f: fn()| {
                let cap = std::thread::spawn(capture);
                std::thread::sleep(Duration::from_millis(300));
                f();
                cap.join().unwrap().unwrap()
            };
            assert_eq!(run(|| tap(0x1B, 0x01, false)), Captured::Cancelled, "Échap");
            assert_eq!(run(cancel_capture), Captured::Cancelled);
            let shift_f14 = run(|| {
                send(0xA0, 0x2A, false, false);
                tap(0x7D, 0x65, false);
                send(0xA0, 0x2A, false, true);
            });
            assert_eq!(shift_f14, Captured::Key(parse("Shift+F14").unwrap()));
            assert_eq!(run(|| tap(0xB3, 0, true)), Captured::Key(parse("MediaPlayPause").unwrap()));
            let side_button = run(|| {
                for f in [MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP] {
                    let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { mouseData: 1, dwFlags: f, dwExtraInfo: MARK, ..Default::default() } } };
                    unsafe { SendInput(&[i], std::mem::size_of::<INPUT>() as i32) };
                }
            });
            assert_eq!(side_button, Captured::Key(parse("Mouse4").unwrap()));
        }
    }
}
