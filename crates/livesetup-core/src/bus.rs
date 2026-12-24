//! Bus local des overlays : diffuse les appels du contrat `window.LiveSetupOverlay` à **toutes**
//! les pages abonnées, quelle que soit l'instance d'OBS qui les affiche (OBS principal, 2e
//! instance « OBS Vertical », dock vertical).
//!
//! Pourquoi : deux instances d'OBS partagent la même configuration obs-websocket, donc le même
//! port ; seule la première écoute (VERIFY(OBS)). obs-websocket ne peut alors pas joindre les
//! sources de l'instance verticale. Le bus, hébergé par `livesetup-daemon`, le peut.
//!
//! Protocole (WebSocket texte, 127.0.0.1 uniquement) :
//! - `ws://127.0.0.1:4466/overlay` : abonnement (pages d'overlay, lecture seule). Origines
//!   acceptées : absente, `null`, `file://`, `http://absolute` (pages locales d'OBS). Un site web
//!   ouvert dans un navigateur est refusé. VERIFY(OBS) : origine envoyée par CEF pour `local_file`.
//! - `ws://127.0.0.1:4466/publish?token=…` : publication (LiveSetup uniquement : jeton aléatoire
//!   dans `state/bus.token`, aucune origine navigateur acceptée).
//! - Message : `{ "method": "triggerAlert", "args": [ … ], "id": "…" }`, méthodes limitées à
//!   [`crate::obsws::OVERLAY_METHODS`], 8 Kio max. `id` permet aux pages d'ignorer le doublon
//!   quand le même appel arrive aussi par obs-websocket.
//! - Le bus garde le dernier état durable (micro, live) et l'envoie à chaque nouvelle page : un
//!   overlay chargé entre deux relevés affiche tout de suite le bon état.

use crate::obsws::OVERLAY_METHODS;
use serde_json::{json, Map, Value};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::{Message, WebSocket};

pub const BUS_PORT: u16 = 4466;
const MAX_MSG: usize = 8 * 1024;

/// Valide et normalise un appel (ajoute un `id` s'il manque).
pub fn normalize(raw: &str) -> Option<String> {
    if raw.len() > MAX_MSG {
        return None;
    }
    let mut v: Value = serde_json::from_str(raw).ok()?;
    let m = v.get("method")?.as_str()?;
    if !OVERLAY_METHODS.contains(&m) || !v.get("args")?.is_array() {
        return None;
    }
    if !v.get("id").map(Value::is_string).unwrap_or(false) {
        v["id"] = json!(crate::util::short_id());
    }
    let obj = json!({ "method": v["method"], "args": v["args"], "id": v["id"] });
    Some(obj.to_string())
}

fn origin_ok_for_overlay(origin: Option<&str>) -> bool {
    match origin {
        None => true,
        Some(o) => {
            let o = o.trim().to_ascii_lowercase();
            o == "null" || o.starts_with("file://") || o == "http://absolute"
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Overlay,
    Publisher,
}

/// Champs de `setState` rejoués aux nouvelles pages. Pas `scene` ni `phase` : ils déclenchent une
/// animation de sortie.
const STICKY: [&str; 3] = ["mic", "live", "streamStart"];
/// Derniers totaux (`setGoal`) : followers Twitch et TikTok, pour la barre d'objectif. Rejoués aux nouvelles
/// pages par un **vrai** `setGoal` : glissés dans `setState`, la barre ne les verrait pas.
const FOLLOWERS: &str = "followers";
const TIKTOK: &str = "tiktok";
const MAX_CLIENTS: usize = 64;

#[derive(Default)]
struct Inner {
    list: Vec<WebSocket<TcpStream>>,
    state: Map<String, Value>,
}

type Clients = Arc<Mutex<Inner>>;

/// Serveur du bus (thread d'acceptation + un thread par publieur). Pas de runtime async.
pub struct Bus {
    clients: Clients,
    pub port: u16,
}

impl Bus {
    /// Écoute sur 127.0.0.1:`port` (0 = port libre, pour les tests).
    pub fn start(port: u16, token: String) -> std::io::Result<Bus> {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))?;
        let port = listener.local_addr()?.port();
        let clients: Clients = Arc::default();
        let c = clients.clone();
        std::thread::Builder::new().name("bus-accept".into()).stack_size(128 * 1024).spawn(move || {
            for stream in listener.incoming().flatten() {
                let (c, token) = (c.clone(), token.clone());
                let _ = std::thread::Builder::new().name("bus-conn".into()).stack_size(128 * 1024).spawn(move || handle(stream, c, &token));
            }
        })?;
        Ok(Bus { clients, port })
    }

    /// Publication depuis le processus hôte (daemon).
    pub fn publish(&self, method: &str, args: Value) -> bool {
        self.publish_id(method, args, None)
    }

    pub fn publish_id(&self, method: &str, args: Value, id: Option<&str>) -> bool {
        let mut m = json!({ "method": method, "args": args });
        if let Some(id) = id {
            m["id"] = json!(id);
        }
        match normalize(&m.to_string()) {
            Some(msg) => {
                broadcast(&self.clients, &msg);
                true
            }
            None => false,
        }
    }

    pub fn subscribers(&self) -> usize {
        self.clients.lock().map(|c| c.list.len()).unwrap_or(0)
    }

    /// OBS fermé : le dernier état connu ne vaut plus rien pour les prochaines pages. Le total Twitch
    /// reste vrai : il ne vient pas d'OBS.
    pub fn forget_state(&self) {
        if let Ok(mut c) = self.clients.lock() {
            c.state.retain(|k, _| k == FOLLOWERS);
        }
    }
}

fn broadcast(clients: &Clients, msg: &str) {
    let Ok(mut c) = clients.lock() else { return };
    remember(&mut c.state, msg);
    c.list.retain_mut(|ws| ws.send(Message::Text(msg.to_string())).is_ok());
}

fn remember(state: &mut Map<String, Value>, msg: &str) {
    let Ok(v) = serde_json::from_str::<Value>(msg) else { return };
    if v["method"] == "setGoal" {
        for k in [FOLLOWERS, TIKTOK] {
            if let Some(n) = v["args"][0][k].as_u64() {
                state.insert(k.into(), json!(n));
            }
        }
    }
    let Some(o) = v["args"][0].as_object().filter(|_| v["method"] == "setState") else { return };
    for k in STICKY {
        if let Some(x) = o.get(k) {
            state.insert(k.into(), x.clone());
        }
    }
    if o.get("live") == Some(&Value::Bool(false)) {
        state.remove("streamStart");
    }
}

/// Ce qu'une page qui vient d'arriver doit savoir : état durable, puis totaux de la barre d'objectif.
fn hello(state: &Map<String, Value>) -> Vec<String> {
    let pick = |keys: &[&str]| -> Map<String, Value> { state.iter().filter(|(k, _)| keys.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect() };
    [("setState", pick(&STICKY)), ("setGoal", pick(&[FOLLOWERS, TIKTOK]))]
        .into_iter()
        .filter(|(_, o)| !o.is_empty())
        .map(|(m, o)| json!({ "method": m, "args": [o], "id": crate::util::short_id() }).to_string())
        .collect()
}

/// La page est-elle encore là ? Les pages n'envoient rien : une fin de flux ou une trame de
/// fermeture (opcode 8) signifie qu'elle est partie. Lecture non bloquante, sans rien consommer.
fn alive(ws: &WebSocket<TcpStream>) -> bool {
    let s = ws.get_ref();
    if s.set_nonblocking(true).is_err() {
        return false;
    }
    let mut b = [0u8; 1];
    let ok = match s.peek(&mut b) {
        Ok(0) => false,
        Ok(_) => b[0] & 0x0F != 0x8,
        Err(e) => e.kind() == std::io::ErrorKind::WouldBlock,
    };
    ok && s.set_nonblocking(false).is_ok()
}

fn handle(stream: TcpStream, clients: Clients, token: &str) {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    let mut role = None;
    let cb = |req: &Request, resp: Response| -> Result<Response, ErrorResponse> {
        let origin = req.headers().get("Origin").and_then(|o| o.to_str().ok());
        let path = req.uri().path();
        let query = req.uri().query().unwrap_or_default();
        let deny = |code: u16| {
            let mut r = ErrorResponse::new(None);
            *r.status_mut() = tungstenite::http::StatusCode::from_u16(code).unwrap();
            r
        };
        match path {
            "/overlay" if origin_ok_for_overlay(origin) => role = Some(Role::Overlay),
            "/publish" if origin.is_none() && query.split('&').any(|kv| kv.strip_prefix("token=").map(|t| !token.is_empty() && ct_eq(t, token)).unwrap_or(false)) => {
                role = Some(Role::Publisher)
            }
            "/overlay" | "/publish" => return Err(deny(403)),
            _ => return Err(deny(404)),
        }
        Ok(resp)
    };
    let Ok(mut ws) = tungstenite::accept_hdr(stream, cb) else { return };
    match role {
        Some(Role::Overlay) => {
            // Aucune lecture attendue : l'abonné est retiré à la première écriture en échec, ou ici
            // quand une nouvelle page arrive.
            if let Ok(mut c) = clients.lock() {
                c.list.retain(alive);
                if c.list.len() < MAX_CLIENTS && hello(&c.state).into_iter().all(|m| ws.send(Message::Text(m)).is_ok()) {
                    c.list.push(ws);
                }
            }
        }
        Some(Role::Publisher) => {
            ws.get_mut().set_read_timeout(Some(Duration::from_secs(10))).ok();
            while let Ok(m) = ws.read() {
                let Message::Text(t) = m else { continue };
                let reply = match normalize(&t) {
                    Some(msg) => {
                        broadcast(&clients, &msg);
                        "ok"
                    }
                    None => "refusé",
                };
                if ws.send(Message::Text(reply.into())).is_err() {
                    break;
                }
            }
        }
        None => {}
    }
}

/// Comparaison à temps constant (jeton).
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Jeton de publication : créé au premier usage (`state/bus.token`, 32 caractères aléatoires).
pub fn token(app: &crate::paths::AppPaths) -> crate::Result<String> {
    let p = app.state_dir.join("bus.token");
    if let Ok(t) = std::fs::read_to_string(&p) {
        let t = t.trim().to_string();
        if t.len() >= 24 {
            return Ok(t);
        }
    }
    let t = crate::util::random_password(32);
    crate::util::write_atomic(&p, t.as_bytes())?;
    Ok(t)
}

/// Publie un appel sur le bus du daemon (client). `Err` si le daemon n'écoute pas.
pub fn publish(port: u16, token: &str, method: &str, args: Value) -> Result<(), String> {
    publish_raw(port, token, &json!({ "method": method, "args": args }).to_string())
}

fn publish_raw(port: u16, token: &str, raw: &str) -> Result<(), String> {
    let msg = normalize(raw).ok_or("appel d'overlay refusé")?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let stream = TcpStream::connect_timeout(&addr, Duration::from_millis(400)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    let url = format!("ws://127.0.0.1:{port}/publish?token={token}");
    let (mut ws, _) = tungstenite::client(url.as_str(), stream).map_err(|e| e.to_string())?;
    ws.send(Message::Text(msg)).map_err(|e| e.to_string())?;
    let reply = ws.read().map_err(|e| e.to_string())?;
    let _ = ws.close(None);
    match reply {
        Message::Text(t) if t == "ok" => Ok(()),
        other => Err(format!("bus : {other}")),
    }
}

/// Envoie un appel d'overlay par **tous** les chemins disponibles, avec le même `id` :
/// bus du daemon (toutes les instances d'OBS) et obs-websocket (instance principale, utile si
/// le daemon est arrêté). Renvoie les chemins qui ont accepté l'appel.
pub fn dispatch(app: &crate::paths::AppPaths, client: Option<&mut crate::obsws::ObsClient>, method: &str, args: Value) -> Result<Vec<&'static str>, String> {
    if !OVERLAY_METHODS.contains(&method) || !args.is_array() {
        return Err(format!("appel d'overlay refusé : {method}"));
    }
    let id = crate::util::short_id();
    let mut ok = Vec::new();
    let mut errs = Vec::new();
    let msg = json!({ "method": method, "args": args, "id": id });
    match token(app) {
        Ok(t) => match publish_raw(BUS_PORT, &t, &msg.to_string()) {
            Ok(()) => ok.push("bus"),
            Err(e) => errs.push(format!("bus : {e}")),
        },
        Err(e) => errs.push(format!("bus : {e}")),
    }
    if let Some(c) = client {
        match c.overlay_call_id(method, args, Some(&id)) {
            Ok(()) => ok.push("obs-websocket"),
            Err(e) => errs.push(format!("obs-websocket : {e}")),
        }
    }
    if ok.is_empty() {
        Err(errs.join(" ; "))
    } else {
        Ok(ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscribe(port: u16, origin: Option<&str>) -> Result<WebSocket<TcpStream>, String> {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
        let mut req = tungstenite::client::IntoClientRequest::into_client_request(format!("ws://127.0.0.1:{port}/overlay")).unwrap();
        if let Some(o) = origin {
            req.headers_mut().insert("Origin", o.parse().unwrap());
        }
        tungstenite::client(req, stream).map(|(ws, _)| ws).map_err(|e| e.to_string())
    }

    #[test]
    fn normalize_filters_methods_and_adds_id() {
        let m = normalize(r#"{"method":"triggerAlert","args":[{"kind":"raid"}]}"#).unwrap();
        let v: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(v["method"], "triggerAlert");
        assert!(v["id"].as_str().unwrap().len() >= 6);
        assert!(normalize(r#"{"method":"eval","args":[]}"#).is_none());
        assert!(normalize(r#"{"method":"setState","args":{}}"#).is_none());
        assert!(normalize(&format!(r#"{{"method":"setState","args":["{}"]}}"#, "x".repeat(9000))).is_none());
        // champs inconnus retirés
        let m = normalize(r#"{"method":"setCountdown","args":[60],"id":"a1","extra":"<script>"}"#).unwrap();
        assert!(!m.contains("extra"));
    }

    #[test]
    fn overlays_receive_published_calls_and_intruders_are_refused() {
        let bus = Bus::start(0, "jeton-de-test-0123456789abcdef".into()).unwrap();
        let mut obs_page = subscribe(bus.port, Some("null")).unwrap();
        let mut obs_page2 = subscribe(bus.port, None).unwrap();
        // Un site web ouvert dans un navigateur ne peut pas s'abonner.
        assert!(subscribe(bus.port, Some("https://exemple.invalid")).is_err());
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(bus.subscribers(), 2);

        // Publication externe avec jeton (LiveSetup) → reçue par les deux pages.
        publish(bus.port, "jeton-de-test-0123456789abcdef", "triggerAlert", json!([{ "kind": "sub", "name": "A" }])).unwrap();
        for ws in [&mut obs_page, &mut obs_page2] {
            let Message::Text(t) = ws.read().unwrap() else { panic!() };
            assert!(t.contains("\"triggerAlert\""));
        }
        // Mauvais jeton / méthode hors contrat : refusés.
        assert!(publish(bus.port, "mauvais", "triggerAlert", json!([{}])).is_err());
        assert!(publish(bus.port, "jeton-de-test-0123456789abcdef", "eval", json!([])).is_err());
        // Publication interne (daemon).
        assert!(bus.publish("setState", json!([{ "live": true }])));
        let Message::Text(t) = obs_page.read().unwrap() else { panic!() };
        assert!(t.contains("\"live\":true"));
    }

    #[test]
    fn late_pages_get_the_last_state_and_dead_ones_are_purged() {
        let bus = Bus::start(0, "jeton-de-test-0123456789abcdef".into()).unwrap();
        let wait = |n: usize| {
            for _ in 0..40 {
                if bus.subscribers() == n {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            false
        };
        bus.publish("setState", json!([{ "mic": false, "scene": "Jeu" }]));
        bus.publish("setState", json!([{ "live": true, "streamStart": 42 }]));
        let mut late = subscribe(bus.port, None).unwrap();
        let Message::Text(t) = late.read().unwrap() else { panic!() };
        assert_eq!(serde_json::from_str::<Value>(&t).unwrap()["args"], json!([{ "mic": false, "live": true, "streamStart": 42 }]), "ni scène ni animation");
        assert!(wait(1));
        // Page fermée brutalement : retirée dès l'arrivée de la suivante, sans attendre une écriture.
        drop(late);
        std::thread::sleep(Duration::from_millis(50));
        let _next = subscribe(bus.port, None).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(wait(1), "{} abonnés", bus.subscribers());
        // Total déjà envoyé : une page ouverte ensuite le reçoit par `setGoal`, comme les autres.
        bus.publish("setGoal", json!([{ "followers": 12 }]));
        bus.publish("setGoal", json!([{ "tiktok": 340 }]));
        let mut goal = subscribe(bus.port, None).unwrap();
        let mut got = || { let Message::Text(t) = goal.read().unwrap() else { panic!() }; serde_json::from_str::<Value>(&t).unwrap() };
        let (state, totals) = (got(), got());
        assert_eq!((state["method"].as_str(), state["args"][0].get("followers")), (Some("setState"), None));
        assert_eq!((totals["method"].as_str(), &totals["args"]), (Some("setGoal"), &json!([{ "followers": 12, "tiktok": 340 }])));
        // Fin du live puis OBS fermé.
        bus.publish("setState", json!([{ "live": false }]));
        assert!(!bus.clients.lock().unwrap().state.contains_key("streamStart"));
        bus.forget_state();
        assert_eq!(bus.clients.lock().unwrap().state, json!({ "followers": 12 }).as_object().unwrap().clone(), "le total Twitch reste vrai");
    }
}
