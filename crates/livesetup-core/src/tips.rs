//! Alertes de dons : StreamElements et Streamlabs préviennent LiveSetup, qui affiche le don avec le look
//! choisi (alerte `tip` des overlays), sans lien de widget à fabriquer.
//!
//! Pourquoi pas un vrai « Se connecter avec… » : l'OAuth des deux services exige un secret d'application
//! (et Streamlabs, une validation au-delà de quelques comptes). Un secret livré dans un logiciel public
//! n'est plus un secret. La connexion passe donc par le jeton que chaque service affiche à son
//! utilisateur ; LiveSetup le reconnaît dès qu'il est copié ([`recognize`]), le vérifie, et le garde
//! chiffré (DPAPI). Il ne part que vers le service qui l'a donné.
//!
//! Protocoles :
//! - StreamElements « Astro » (docs.streamelements.com/websockets) : `subscribe` au sujet `channel.tips` ;
//! - Streamlabs « Socket API » (dev.streamlabs.com) : Socket.IO v2, événement `event` de type `donation`.

use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::ws::Socket;
use crate::{secrets, util};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    StreamElements,
    Streamlabs,
}

impl Provider {
    pub const ALL: [Provider; 2] = [Provider::StreamElements, Provider::Streamlabs];
    pub fn id(self) -> &'static str {
        match self {
            Provider::StreamElements => "streamelements",
            Provider::Streamlabs => "streamlabs",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Provider::StreamElements => "StreamElements",
            Provider::Streamlabs => "Streamlabs",
        }
    }
    pub fn parse(s: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == s)
    }
    fn secret(self) -> String {
        format!("tips-{}", self.id())
    }
    fn state_file(self, app: &AppPaths, what: &str) -> std::path::PathBuf {
        app.state_dir.join(format!("tips-{}.{what}", self.id()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub id: String,
    pub name: String,
    /// Montant prêt à afficher : « 5,00 € ».
    pub amount: String,
    pub message: String,
}

#[derive(Debug)]
pub enum Fail {
    /// Jeton refusé : il faut se reconnecter.
    Denied,
    Other(Error),
}
impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail::Other(e)
    }
}

// ── Jeton ───────────────────────────────────────────────────────────────────

/// Contenu d'un JWT (non vérifié : seul le service peut le faire). `None` : autre chose.
fn jwt_payload(token: &str) -> Option<Value> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    let parts: Vec<&str> = token.split('.').collect();
    let clean = |p: &&str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if parts.len() != 3 || token.len() > 4096 || !parts.iter().all(clean) {
        return None;
    }
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).ok()?).ok()
}

/// Reconnaît un jeton copié depuis l'un des deux sites. Tout autre texte est ignoré : un mot de passe
/// ou un message copié pendant l'attente ne peut pas être pris pour un jeton.
pub fn recognize(text: &str) -> Option<Provider> {
    let v = jwt_payload(text.trim())?;
    if v["read_only"].is_boolean() && v["token"].is_string() {
        return Some(Provider::Streamlabs);
    }
    v["channel"].is_string().then_some(Provider::StreamElements)
}

/// Jeton collé à la main : JWT du bon service, ou « Overlay Token » de StreamElements.
pub fn check_form(p: Provider, token: &str) -> std::result::Result<(), String> {
    let t = token.trim();
    match recognize(t) {
        Some(found) if found == p => return Ok(()),
        Some(found) => return Err(format!("C'est un jeton {}, pas {} : colle-le dans l'autre case.", found.label(), p.label())),
        None => {}
    }
    if p == Provider::StreamElements && (16..=64).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Ok(());
    }
    Err(format!("Ce n'est pas un jeton {} : utilise le bouton « Copier » de la page.", p.label()))
}

pub fn token(app: &AppPaths, p: Provider) -> Option<String> {
    secrets::load(&secrets::dir(app), &p.secret()).ok().flatten()
}
/// Enregistré ? Sans rien déchiffrer.
pub fn connected(app: &AppPaths, p: Provider) -> bool {
    secrets::dir(app).join(format!("{}.dpapi", p.secret())).exists()
}
pub fn save(app: &AppPaths, p: Provider, token: &str) -> Result<()> {
    secrets::store(&secrets::dir(app), &p.secret(), token.trim())?;
    let _ = std::fs::remove_file(p.state_file(app, "denied"));
    Ok(())
}
pub fn forget(app: &AppPaths, p: Provider) -> Result<()> {
    for f in ["ok", "denied"] {
        let _ = std::fs::remove_file(p.state_file(app, f));
    }
    secrets::remove(&secrets::dir(app), &p.secret())
}
pub fn mark_ok(app: &AppPaths, p: Provider) {
    let _ = util::write_atomic(&p.state_file(app, "ok"), util::now_unix().to_string().as_bytes());
}
pub fn last_ok(app: &AppPaths, p: Provider) -> Option<u64> {
    std::fs::read_to_string(p.state_file(app, "ok")).ok()?.trim().parse().ok()
}
/// Jeton refusé par le service : plus aucun essai jusqu'à la reconnexion.
pub fn mark_denied(app: &AppPaths, p: Provider) {
    let _ = util::write_atomic(&p.state_file(app, "denied"), b"1");
}
pub fn denied(app: &AppPaths, p: Provider) -> bool {
    p.state_file(app, "denied").exists()
}

// ── Messages ────────────────────────────────────────────────────────────────

#[derive(Debug, PartialEq)]
enum Msg {
    Ready,
    Reply(String),
    Tip(Tip),
    Denied,
    /// Le service demande de revenir (maintenance) ou ferme.
    Bye,
}

fn endpoint(p: Provider, token: &str) -> String {
    match p {
        Provider::StreamElements => "wss://astro.streamelements.com/".into(),
        Provider::Streamlabs => format!("wss://sockets.streamlabs.com/socket.io/?EIO=3&transport=websocket&token={}", crate::http::encode(token)),
    }
}

fn hello(p: Provider, token: &str) -> Option<String> {
    let kind = if jwt_payload(token).is_some() { "jwt" } else { "apikey" };
    (p == Provider::StreamElements).then(|| json!({ "type": "subscribe", "nonce": util::uuid_v4(), "data": { "topic": "channel.tips", "token": token, "token_type": kind } }).to_string())
}

/// Texte court affichable : sans caractère de contrôle, `max` caractères au plus.
fn short(s: &str, max: usize) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim();
    if clean.chars().count() <= max {
        return clean.into();
    }
    clean.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…"
}

/// `5` + `EUR` → « 5,00 € », comme on l'écrit en français.
fn amount(v: &Value, currency: &str) -> Option<String> {
    let n = v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| n.is_finite() && *n > 0.0 && *n < 1e9)?;
    let cur = currency.trim().to_ascii_uppercase();
    let sign = match cur.as_str() {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "CAD" => "$ CA",
        other if other.len() == 3 && other.chars().all(|c| c.is_ascii_uppercase()) => other,
        _ => "",
    };
    let digits = if cur == "JPY" { format!("{n:.0}") } else { format!("{n:.2}").replace('.', ",") };
    Some(format!("{digits} {sign}").trim_end().to_string())
}

fn name(v: &Value) -> String {
    let n = short(v.as_str().unwrap_or_default(), 40);
    if n.is_empty() || n.eq_ignore_ascii_case("anonymous") {
        "Anonyme".into()
    } else {
        n
    }
}

fn parse(p: Provider, text: &str) -> Vec<Msg> {
    match p {
        Provider::StreamElements => parse_astro(text).into_iter().collect(),
        Provider::Streamlabs => parse_socketio(text),
    }
}

fn parse_astro(text: &str) -> Option<Msg> {
    let v: Value = serde_json::from_str(text).ok()?;
    match v["type"].as_str()? {
        "response" => match v["error"].as_str().filter(|e| !e.is_empty()) {
            None => Some(Msg::Ready),
            Some(e) if e.contains("unauthorized") || e.contains("forbidden") || e.contains("token") => Some(Msg::Denied),
            Some(_) => Some(Msg::Bye),
        },
        "reconnect" => Some(Msg::Bye),
        "message" if v["topic"] == "channel.tips" => {
            let d = &v["data"];
            // Don en attente de modération, refusé ou non abouti : pas encore à l'antenne.
            if d["approved"].as_str().is_some_and(|a| a != "allowed") || d["status"].as_str().is_some_and(|s| s != "success") {
                return None;
            }
            let don = &d["donation"];
            Some(Msg::Tip(Tip {
                id: d["_id"].as_str().or(v["id"].as_str()).unwrap_or_default().into(),
                name: name(&don["user"]["username"]),
                amount: amount(&don["amount"], don["currency"].as_str().unwrap_or_default())?,
                message: short(don["message"].as_str().unwrap_or_default(), 160),
            }))
        }
        _ => None,
    }
}

/// Socket.IO v2 : `0{…}` ouverture, `40` prêt, `2`/`3` ping/pong, `41` fermé, `42[nom, donnée]` événement.
fn parse_socketio(text: &str) -> Vec<Msg> {
    match text {
        "40" => return vec![Msg::Ready],
        "2" => return vec![Msg::Reply("3".into())],
        "1" | "41" => return vec![Msg::Bye],
        t if t.starts_with("44") => return vec![Msg::Denied],
        _ => {}
    }
    let Some(v) = text.strip_prefix("42").and_then(|j| serde_json::from_str::<Value>(j).ok()) else { return vec![] };
    if v[0] != "event" || v[1]["type"] != "donation" {
        return vec![];
    }
    // `message` : une liste, ou un seul don selon l'événement.
    let list = v[1]["message"].as_array().cloned().unwrap_or_else(|| vec![v[1]["message"].clone()]);
    list.iter()
        .filter_map(|m| {
            let id = m["_id"].as_str().map(str::to_string).or_else(|| m["id"].as_u64().map(|n| n.to_string())).or_else(|| v[1]["event_id"].as_str().map(str::to_string));
            Some(Msg::Tip(Tip { id: id.unwrap_or_default(), name: name(&m["name"]), amount: amount(&m["amount"], m["currency"].as_str().unwrap_or_default())?, message: short(m["message"].as_str().unwrap_or_default(), 160) }))
        })
        .collect()
}

/// Alerte d'overlay (`triggerAlert`) pour un don.
pub fn alert(t: &Tip) -> Value {
    json!([{ "kind": "tip", "kicker": "Nouveau don", "name": t.name, "detail": format!("{} · Merci !", t.amount), "msg": t.message }])
}

// ── Écoute ──────────────────────────────────────────────────────────────────

const HANDSHAKE_MS: i32 = 8000;
/// Socket.IO v2 : c'est au client d'envoyer le ping, au rythme annoncé par Streamlabs à l'ouverture.
const PING: Duration = Duration::from_secs(10);

pub enum Signal {
    /// Abonnement accepté.
    Alive,
    Tip(Tip),
}

/// Écoute les dons jusqu'à ce que `stop` réponde oui ou que la connexion tombe. `seen` : dons déjà
/// affichés, gardés d'une connexion à l'autre.
pub fn listen(p: Provider, token: &str, seen: &mut HashSet<String>, stop: &(dyn Fn() -> bool + Sync), on: &mut dyn FnMut(Signal)) -> std::result::Result<(), Fail> {
    listen_at(p, &endpoint(p, token), token, seen, stop, on)
}

fn listen_at(p: Provider, url: &str, token: &str, seen: &mut HashSet<String>, stop: &(dyn Fn() -> bool + Sync), on: &mut dyn FnMut(Signal)) -> std::result::Result<(), Fail> {
    let ws = Socket::connect(url, HANDSHAKE_MS)?;
    if let Some(h) = hello(p, token) {
        ws.send(&h)?;
    }
    let done = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut ping = Instant::now();
            while !done.load(Ordering::Relaxed) {
                if stop() {
                    return ws.shutdown();
                }
                if p == Provider::Streamlabs && ping.elapsed() >= PING {
                    ping = Instant::now();
                    if ws.send("2").is_err() {
                        return ws.shutdown();
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        let r = (|| loop {
            let Some(text) = ws.receive()? else { return Ok(()) };
            for m in parse(p, &text) {
                match m {
                    _ if stop() => return Ok(()),
                    Msg::Ready => on(Signal::Alive),
                    Msg::Reply(r) => ws.send(&r)?,
                    Msg::Denied => return Err(Fail::Denied),
                    Msg::Bye => return Ok(()),
                    Msg::Tip(t) => {
                        if t.id.is_empty() || seen.insert(t.id.clone()) {
                            on(Signal::Tip(t));
                        }
                        if seen.len() > 500 {
                            seen.clear();
                        }
                    }
                }
            }
        })();
        done.store(true, Ordering::Relaxed);
        r
    })
}

/// Le service accepte-t-il ce jeton ? Se connecte, attend sa réponse, referme.
pub fn check(p: Provider, token: &str) -> std::result::Result<(), Fail> {
    let (start, ready) = (Instant::now(), AtomicBool::new(false));
    let stop = || ready.load(Ordering::Relaxed) || start.elapsed() > Duration::from_secs(15);
    let r = listen(p, token, &mut HashSet::new(), &stop, &mut |_| ready.store(true, Ordering::Relaxed));
    match r {
        _ if ready.load(Ordering::Relaxed) => Ok(()),
        Ok(()) => Err(Fail::Other(Error::Other(format!("{} n'a pas répondu", p.label())))),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jwt(payload: Value) -> String {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B, Engine};
        format!("{}.{}.{}", B.encode(r#"{"alg":"HS256"}"#), B.encode(payload.to_string()), B.encode("signature-factice"))
    }

    #[test]
    fn only_a_real_token_is_picked_from_the_clipboard() {
        let se = jwt(json!({ "channel": "603abc", "role": "owner" }));
        let sl = jwt(json!({ "token": "FACTICE", "read_only": true, "prevent_master": true, "twitch_id": "1" }));
        assert_eq!((recognize(&format!(" {se}\r\n")), recognize(&sl)), (Some(Provider::StreamElements), Some(Provider::Streamlabs)));
        for other in ["", "MonMotDePasse123", "https://streamelements.com/overlay/a/b", "a.b.c", &jwt(json!({ "sub": "autre site" })), "live_123_abc"] {
            assert_eq!(recognize(other), None, "{other}");
        }
        assert!(check_form(Provider::StreamElements, &se).is_ok() && check_form(Provider::StreamElements, "abcDEF123_-abcDEF123").is_ok());
        assert!(check_form(Provider::Streamlabs, &se).unwrap_err().contains("StreamElements"));
        assert!(check_form(Provider::Streamlabs, "abcDEF123_-abcDEF123").is_err() && check_form(Provider::StreamElements, "https://x.y/z").is_err());
    }

    #[test]
    fn both_services_give_the_same_alert() {
        let se = |approved: &str| json!({ "type": "message", "topic": "channel.tips", "id": "m", "data": { "_id": "t1", "approved": approved, "status": "success", "donation": { "user": { "username": "Marco" }, "amount": 5, "currency": "EUR", "message": "pour\nles croquettes" } } }).to_string();
        let want = Tip { id: "t1".into(), name: "Marco".into(), amount: "5,00 €".into(), message: "pour les croquettes".into() };
        assert_eq!(parse(Provider::StreamElements, &se("allowed")), [Msg::Tip(want.clone())]);
        assert!(parse(Provider::StreamElements, &se("pending")).is_empty(), "modération en attente");
        let sl = json!(["event", { "type": "donation", "message": [{ "_id": "t1", "name": "Marco", "amount": "5.00", "currency": "EUR", "message": "pour\nles croquettes" }] }]);
        assert_eq!(parse(Provider::Streamlabs, &format!("42{sl}")), [Msg::Tip(want.clone())]);
        assert!(parse(Provider::Streamlabs, r#"42["event",{"type":"follow","message":[{"name":"x"}]}]"#).is_empty());
        assert_eq!(alert(&want)[0]["detail"], "5,00 € · Merci !");
        assert_eq!((parse(Provider::Streamlabs, "40"), parse(Provider::Streamlabs, "2")), (vec![Msg::Ready], vec![Msg::Reply("3".into())]));
        assert_eq!(parse(Provider::StreamElements, r#"{"type":"response","error":"err_unauthorized","data":{}}"#), [Msg::Denied]);
        assert_eq!(parse(Provider::StreamElements, r#"{"type":"response","data":{"message":"ok"}}"#), [Msg::Ready]);
        // Entrées étranges : jamais de panique, jamais de montant absurde.
        for (a, c, out) in [(json!(1500), "JPY", Some("1500 JPY")), (json!("12.5"), "usd", Some("12,50 $")), (json!(-1), "EUR", None), (json!("x"), "EUR", None), (json!(3), "<b>", Some("3,00"))] {
            assert_eq!(amount(&a, c).as_deref(), out);
        }
        assert_eq!((name(&json!("Anonymous")), name(&Value::Null), short(&"é".repeat(300), 160).chars().count()), ("Anonyme".into(), "Anonyme".into(), 160));
    }

    /// Un faux serveur : abonnement, don reçu une seule fois même répété, arrêt sur demande.
    #[cfg(windows)]
    #[test]
    fn a_tip_travels_from_the_socket_once() {
        use tungstenite::Message;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("ws://127.0.0.1:{}/", l.local_addr().unwrap().port());
        let server = std::thread::spawn(move || {
            let mut s = tungstenite::accept(l.accept().unwrap().0).unwrap();
            let sub: Value = serde_json::from_str(s.read().unwrap().to_text().unwrap()).unwrap();
            assert_eq!((&sub["data"]["topic"], &sub["data"]["token_type"]), (&json!("channel.tips"), &json!("apikey")));
            s.send(Message::text(r#"{"type":"response","data":{}}"#)).unwrap();
            let don = json!({ "type": "message", "topic": "channel.tips", "data": { "_id": "a", "donation": { "user": { "username": "Marco" }, "amount": 5, "currency": "EUR" } } }).to_string();
            s.send(Message::text(don.clone())).unwrap();
            s.send(Message::text(don)).unwrap();
            while s.read().is_ok() {}
        });
        let (mut alive, mut tips) = (0, 0);
        let start = Instant::now();
        listen_at(Provider::StreamElements, &url, "FACTICE", &mut HashSet::new(), &|| start.elapsed() > Duration::from_millis(1500), &mut |s| match s {
            Signal::Alive => alive += 1,
            Signal::Tip(_) => tips += 1,
        })
        .ok();
        assert_eq!((alive, tips), (1, 1));
        server.join().unwrap();
    }

    /// Vrais serveurs, jeton factice : `cargo test -p livesetup-core real_services -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore = "nécessite Internet"]
    fn real_services_refuse_a_fake_token() {
        for p in Provider::ALL {
            let r = check(p, "FACTICE0123456789abcd");
            println!("{} : {r:?}", p.label());
            assert!(matches!(r, Err(Fail::Denied)), "{} : {r:?}", p.label());
        }
    }
}
