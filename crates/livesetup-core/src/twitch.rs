//! Compte Twitch lié, **facultatif** : clé de stream, titre et catégorie du live, alertes de follow et vrai
//! nombre de followers. Twitch n'annonce pas les follows sur le chat (IRC), il faut l'autorisation du
//! streamer. Le chat, les subs, les raids et les bits marchent sans compte.
//!
//! - Autorisation par code (« Device Code Grant Flow », client public) : LiveSetup ne voit jamais le
//!   mot de passe et n'a aucun secret d'application.
//!   <https://dev.twitch.tv/docs/authentication/getting-tokens-oauth/#device-code-grant-flow>
//! - Trois permissions, rien d'autre ([`SCOPES`]) : lire les followers, lire la clé de stream, changer le
//!   titre et la catégorie. Un compte lié avant la version 2.0 n'a que la première : tout ce qu'il faisait
//!   continue, le reste attend une nouvelle autorisation ([`Session::can_manage`]).
//! - La clé de stream va droit au stockage chiffré : ni page, ni journal.
//! - Les jetons sont chiffrés (DPAPI, [`crate::secrets`]) : ni config.toml, ni preset, ni journal, ni page.
//! - Le daemon relit la liste des derniers follows ([`Watch`]) et envoie l'alerte aux overlays. Quand il
//!   ne surveille pas (OBS fermé), l'interface relit elle-même le total ([`refresh_total`]). Un jeton de
//!   renouvellement ne sert qu'une fois : un verrou ([`lock`]) empêche les deux de le faire ensemble.
//!
//! VERIFY(Twitch) : enchaînement écrit d'après la documentation et testé sur un faux serveur.

use crate::error::{Error, IoCtx, Result};
use crate::http::{self, encode, Response};
use crate::paths::AppPaths;
use crate::{secrets, util};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

/// Identifiant public de l'application (« Client ID »), créé sur dev.twitch.tv. Ce n'est pas un
/// secret. Fichier vide : la connexion Twitch n'est pas proposée.
const CLIENT_ID: &str = include_str!("../twitch-client-id.txt");
pub const SCOPES: [&str; 3] = ["moderator:read:followers", READ_KEY, MANAGE];
const READ_KEY: &str = "channel:read:stream_key";
const MANAGE: &str = "channel:manage:broadcast";
const SECRET: &str = "twitch-login";

/// Adresses de l'API : fixes en usage réel, un faux serveur dans les tests.
#[derive(Clone)]
pub struct Api {
    pub id: String,
    pub helix: String,
    pub client_id: String,
}

/// L'API réelle, ou `None` si cette version de LiveSetup n'a pas d'identifiant d'application.
pub fn api() -> Option<Api> {
    let c = CLIENT_ID.trim();
    let ok = (20..=40).contains(&c.len()) && c.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    ok.then(|| Api { id: "https://id.twitch.tv/oauth2".into(), helix: "https://api.twitch.tv/helix".into(), client_id: c.into() })
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Session {
    pub client_id: String,
    access: String,
    refresh: String,
    pub user_id: String,
    pub login: String,
    /// Permissions accordées. Vide : compte lié avant la version 2.0.
    #[serde(default)]
    pub scopes: Vec<String>,
    /// Autorisation retirée ou périmée (30 jours sans utilisation) : il faut se reconnecter.
    #[serde(default)]
    pub expired: bool,
}

impl Session {
    /// Clé de stream, titre et catégorie autorisés.
    pub fn can_manage(&self) -> bool {
        !self.expired && [READ_KEY, MANAGE].iter().all(|w| self.scopes.iter().any(|s| s == w))
    }
}

/// Titre et catégorie du live, tels que Twitch les affiche.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Channel {
    pub title: String,
    pub category: Category,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Category {
    pub id: String,
    pub name: String,
}

pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

pub enum Poll {
    Pending,
    Done(Box<Session>),
}

/// Refus de Twitch (jeton mort) ou simple panne (à retenter).
pub enum Fail {
    Denied,
    Other(Error),
}
impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail::Other(e)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Follower {
    pub id: String,
    pub name: String,
    pub at: String,
}

fn parse(r: &Response) -> Result<Value> {
    serde_json::from_str(&r.body).map_err(|_| Error::Other(format!("Twitch : réponse illisible (code {})", r.status)))
}
fn text(v: &Value, k: &str) -> Result<String> {
    v[k].as_str().filter(|s| !s.is_empty()).map(str::to_string).ok_or_else(|| Error::Other(format!("Twitch : champ « {k} » absent")))
}
/// Message d'erreur de Twitch, sans jamais recopier la réponse entière (elle peut contenir un jeton).
fn refused(r: &Response) -> Error {
    let msg = parse(r).ok().and_then(|v| v["message"].as_str().map(|s| s.chars().take(120).collect::<String>())).unwrap_or_default();
    Error::Other(format!("Twitch a refusé la demande (code {}) {msg}", r.status))
}

impl Api {
    /// Étape 1 : demande un code à saisir sur twitch.tv/activate.
    pub fn start(&self) -> Result<DeviceCode> {
        let r = http::request("POST", &format!("{}/device", self.id), &[], Some(&[("client_id", &self.client_id), ("scopes", &SCOPES.join(" "))]))?;
        if r.status != 200 {
            return Err(refused(&r));
        }
        let v = parse(&r)?;
        let url = text(&v, "verification_uri")?;
        if !url.starts_with("https://www.twitch.tv/") {
            return Err(Error::Other("Twitch : adresse d'autorisation inattendue".into()));
        }
        Ok(DeviceCode {
            device_code: text(&v, "device_code")?,
            user_code: text(&v, "user_code")?,
            url,
            interval: v["interval"].as_u64().unwrap_or(5).clamp(2, 30),
            expires_in: v["expires_in"].as_u64().unwrap_or(1800).min(3600),
        })
    }

    /// Étape 2 : l'utilisateur a-t-il accepté ?
    pub fn poll(&self, device_code: &str) -> Result<Poll> {
        let scopes = SCOPES.join(" ");
        let form = [("client_id", self.client_id.as_str()), ("scopes", &scopes), ("device_code", device_code), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code")];
        let r = http::request("POST", &format!("{}/token", self.id), &[], Some(&form))?;
        if r.status == 400 && parse(&r)?["message"] == "authorization_pending" {
            return Ok(Poll::Pending);
        }
        if r.status != 200 {
            return Err(refused(&r));
        }
        let v = parse(&r)?;
        let mut s = Session { client_id: self.client_id.clone(), access: text(&v, "access_token")?, refresh: text(&v, "refresh_token")?, user_id: String::new(), login: String::new(), scopes: Vec::new(), expired: false };
        (s.user_id, s.login, s.scopes) = self.validate(&s).map_err(|f| match f {
            Fail::Denied => Error::Other("Twitch n'a pas confirmé la connexion : réessaie.".into()),
            Fail::Other(e) => e,
        })?;
        Ok(Poll::Done(Box::new(s)))
    }

    /// Jeton encore bon ? → (identifiant, nom de la chaîne, permissions accordées). Twitch demande cette vérification au
    /// démarrage puis toutes les heures.
    pub fn validate(&self, s: &Session) -> std::result::Result<(String, String, Vec<String>), Fail> {
        let r = http::request("GET", &format!("{}/validate", self.id), &[("Authorization", &format!("OAuth {}", s.access))], None)?;
        match r.status {
            200 => {
                let v = parse(&r)?;
                let scopes = v["scopes"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                Ok((text(&v, "user_id")?, text(&v, "login")?, scopes))
            }
            401 => Err(Fail::Denied),
            _ => Err(refused(&r).into()),
        }
    }

    pub fn refresh(&self, s: &Session) -> std::result::Result<Session, Fail> {
        let form = [("client_id", self.client_id.as_str()), ("grant_type", "refresh_token"), ("refresh_token", s.refresh.as_str())];
        let r = http::request("POST", &format!("{}/token", self.id), &[], Some(&form))?;
        match r.status {
            200 => {
                let v = parse(&r)?;
                Ok(Session { access: text(&v, "access_token")?, refresh: text(&v, "refresh_token")?, ..s.clone() })
            }
            400 | 401 => Err(Fail::Denied),
            _ => Err(refused(&r).into()),
        }
    }

    /// Derniers follows, du plus récent au plus ancien, et nombre total de followers.
    pub fn followers(&self, s: &Session) -> std::result::Result<(Vec<Follower>, Option<u64>), Fail> {
        let url = format!("{}/channels/followers?broadcaster_id={}&first=40", self.helix, encode(&s.user_id));
        let r = http::request("GET", &url, &[("Authorization", &format!("Bearer {}", s.access)), ("Client-Id", &self.client_id)], None)?;
        match r.status {
            200 => {
                let v = parse(&r)?;
                let list = v["data"].as_array().ok_or_else(|| Error::Other("Twitch : liste des follows absente".into()))?;
                let list = list
                    .iter()
                    .filter_map(|f| {
                        let name = f["user_name"].as_str().filter(|n| !n.is_empty()).or(f["user_login"].as_str())?;
                        Some(Follower { id: f["user_id"].as_str()?.into(), name: name.into(), at: f["followed_at"].as_str()?.into() })
                    })
                    .collect();
                Ok((list, v["total"].as_u64()))
            }
            401 => Err(Fail::Denied),
            _ => Err(refused(&r).into()),
        }
    }

    /// Appel Helix au nom du compte. Seuls les codes de réussite passent.
    fn helix(&self, method: &str, path: &str, s: &Session, body: Option<&Value>) -> std::result::Result<Value, Fail> {
        let url = format!("{}{path}", self.helix);
        let bearer = format!("Bearer {}", s.access);
        let head = [("Authorization", bearer.as_str()), ("Client-Id", self.client_id.as_str())];
        let r = match body {
            Some(b) => http::request_json(method, &url, &head, b)?,
            None => http::request(method, &url, &head, None)?,
        };
        match r.status {
            200 => Ok(parse(&r)?),
            204 => Ok(Value::Null),
            401 => Err(Fail::Denied),
            _ => Err(refused(&r).into()),
        }
    }

    /// Clé de stream du compte lié (`channel:read:stream_key`).
    /// <https://dev.twitch.tv/docs/api/reference/#get-stream-key>
    pub fn stream_key(&self, s: &Session) -> std::result::Result<String, Fail> {
        let v = self.helix("GET", &format!("/streams/key?broadcaster_id={}", encode(&s.user_id)), s, None)?;
        Ok(text(&v["data"][0], "stream_key")?)
    }

    /// Titre et catégorie en place. <https://dev.twitch.tv/docs/api/reference/#get-channel-information>
    pub fn channel(&self, s: &Session) -> std::result::Result<Channel, Fail> {
        let v = self.helix("GET", &format!("/channels?broadcaster_id={}", encode(&s.user_id)), s, None)?;
        let d = &v["data"][0];
        let get = |k: &str| d[k].as_str().unwrap_or_default().to_string();
        Ok(Channel { title: get("title"), category: Category { id: get("game_id"), name: get("game_name") } })
    }

    /// Change le titre et la catégorie. <https://dev.twitch.tv/docs/api/reference/#modify-channel-information>
    pub fn set_channel(&self, s: &Session, title: &str, category: &str) -> std::result::Result<(), Fail> {
        let body = serde_json::json!({ "title": title, "game_id": category });
        self.helix("PATCH", &format!("/channels?broadcaster_id={}", encode(&s.user_id)), s, Some(&body)).map(|_| ())
    }

    /// Catégories dont le nom ressemble à `q`. <https://dev.twitch.tv/docs/api/reference/#search-categories>
    pub fn categories(&self, s: &Session, q: &str) -> std::result::Result<Vec<Category>, Fail> {
        let v = self.helix("GET", &format!("/search/categories?first=8&query={}", encode(q)), s, None)?;
        let list = v["data"].as_array().cloned().unwrap_or_default();
        Ok(list.iter().filter_map(|c| Some(Category { id: c["id"].as_str()?.into(), name: c["name"].as_str()?.into() })).collect())
    }

    /// Nom affiché et adresse de la photo du compte lié. Aucune permission en plus.
    pub fn me(&self, s: &Session) -> std::result::Result<(String, String), Fail> {
        let r = http::request("GET", &format!("{}/users", self.helix), &[("Authorization", &format!("Bearer {}", s.access)), ("Client-Id", &self.client_id)], None)?;
        match r.status {
            200 => {
                let v = parse(&r)?;
                Ok((text(&v["data"][0], "display_name")?, text(&v["data"][0], "profile_image_url")?))
            }
            401 => Err(Fail::Denied),
            _ => Err(refused(&r).into()),
        }
    }

    pub fn revoke(&self, s: &Session) {
        let _ = http::request("POST", &format!("{}/revoke", self.id), &[], Some(&[("client_id", &self.client_id), ("token", &s.access)]));
    }
}

/// Session enregistrée. Illisible, ou faite pour un autre identifiant d'application : ignorée.
pub fn load(app: &AppPaths, client_id: &str) -> Option<Session> {
    let s = secrets::load(&secrets::dir(app), SECRET).ok().flatten()?;
    serde_json::from_str::<Session>(&s).ok().filter(|s| s.client_id == client_id)
}
pub fn save(app: &AppPaths, s: &Session) -> Result<()> {
    secrets::store(&secrets::dir(app), SECRET, &serde_json::to_string(s).map_err(|e| Error::Other(e.to_string()))?)
}
pub fn forget(app: &AppPaths) -> Result<()> {
    let _ = std::fs::remove_file(total_file(app));
    secrets::remove(&secrets::dir(app), SECRET)
}

/// Un seul programme à la fois lit et renouvelle la session. Libéré avec la valeur, ou avec le processus.
fn lock(app: &AppPaths) -> Result<std::fs::File> {
    let p = app.state_dir.join("twitch.lock");
    let f = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&p).ctx(&p)?;
    f.lock().ctx(&p)?;
    Ok(f)
}

/// Renouvelle un jeton refusé et l'enregistre. `None` : autorisation perdue (notée comme telle), ou compte
/// changé pendant l'appel. À appeler sous [`lock`].
fn renew(app: &AppPaths, api: &Api, s: &Session) -> Result<Option<Session>> {
    let next = match api.refresh(s) {
        Ok(n) => n,
        Err(Fail::Denied) => Session { expired: true, access: String::new(), refresh: String::new(), ..s.clone() },
        Err(Fail::Other(e)) => return Err(e),
    };
    // Déconnecté ou reconnecté depuis l'interface pendant l'appel : ne pas écraser ce choix.
    if load(app, &api.client_id).as_ref() != Some(s) {
        return Ok(None);
    }
    save(app, &next)?;
    Ok((!next.expired).then_some(next))
}

/// Appel au nom du compte lié qui demande les permissions de la version 2.0, jeton renouvelé au besoin.
pub fn manage<T>(app: &AppPaths, api: &Api, call: impl Fn(&Session) -> std::result::Result<T, Fail>) -> Result<T> {
    const AGAIN: &str = "Twitch demande de reconnecter ton compte.";
    let _one = lock(app)?;
    let mut s = load(app, &api.client_id).filter(Session::can_manage).ok_or_else(|| Error::Other(AGAIN.into()))?;
    for last in [false, true] {
        match call(&s) {
            Ok(v) => return Ok(v),
            Err(Fail::Other(e)) => return Err(e),
            Err(Fail::Denied) if last => break,
            Err(Fail::Denied) => s = renew(app, api, &s)?.ok_or_else(|| Error::Other(AGAIN.into()))?,
        }
    }
    Err(Error::Other(AGAIN.into()))
}

/// Dernier total lu, avec le compte auquel il appartient. Pas un secret : il est affiché en live.
fn total_file(app: &AppPaths) -> std::path::PathBuf {
    app.state_dir.join("twitch-followers.json")
}
fn store_total(app: &AppPaths, user_id: &str, n: u64) {
    let _ = util::write_atomic(&total_file(app), serde_json::json!({ "user_id": user_id, "followers": n }).to_string().as_bytes());
}
pub fn total(app: &AppPaths, s: &Session) -> Option<u64> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(total_file(app)).ok()?).ok()?;
    (v["user_id"] == s.user_id.as_str()).then(|| v["followers"].as_u64()).flatten()
}

/// Relit le total maintenant (interface, quand le daemon ne surveille pas). `None` : compte non lié.
pub fn refresh_total(app: &AppPaths, api: &Api) -> Result<Option<u64>> {
    let mut w = Watch::default();
    check(app, api, &mut w, false)?;
    Ok(w.total)
}

/// Adresse acceptée pour la photo du compte : le serveur d'images de Twitch, rien d'autre.
pub fn is_picture(url: &str) -> bool {
    url.starts_with("https://static-cdn.jtvnw.net/")
}

/// Nom affiché et photo du compte lié, pour le profil LiveSetup.
pub fn identity(app: &AppPaths, api: &Api) -> Result<(String, Vec<u8>)> {
    let s = load(app, &api.client_id).filter(|s| !s.expired).ok_or_else(|| Error::Other("aucun compte Twitch lié".into()))?;
    let (name, url) = api.me(&s).map_err(|f| match f {
        Fail::Denied => Error::Other("Twitch demande de reconnecter le compte".into()),
        Fail::Other(e) => e,
    })?;
    let bytes = http::download(&url, 4 * 1024 * 1024, &is_picture, &mut |_, _| {})?;
    Ok((name, bytes))
}

/// Repère les nouveaux follows entre deux relevés. Le premier relevé sert de point de départ : les
/// anciens follows ne sont jamais annoncés. Une personne n'est annoncée qu'une fois par session.
#[derive(Default)]
pub struct Watch {
    since: Option<String>,
    seen: HashSet<String>,
    /// Nombre total de followers au dernier relevé (barre d'objectif).
    pub total: Option<u64>,
}

impl Watch {
    /// → nouveaux follows, du plus ancien au plus récent.
    pub fn feed(&mut self, list: &[Follower]) -> Vec<Follower> {
        // Dates UTC au même format (AAAA-MM-JJThh:mm:ssZ) : l'ordre alphabétique est l'ordre du temps.
        let newest = list.iter().map(|f| f.at.clone()).max().unwrap_or_default();
        let Some(since) = self.since.clone() else {
            self.since = Some(newest);
            self.seen.extend(list.iter().map(|f| f.id.clone()));
            return Vec::new();
        };
        // Quelqu'un s'est désabonné : un ancien follow remonte dans la liste, sans être nouveau.
        let mut new: Vec<Follower> = list.iter().filter(|f| f.at >= since && !self.seen.contains(&f.id)).cloned().collect();
        new.reverse();
        self.seen.extend(list.iter().map(|f| f.id.clone()));
        new
    }
}

/// Un relevé complet : follows, avec renouvellement du jeton au besoin. `force` : vérification horaire.
/// `Ok(None)` : pas de connexion Twitch (jamais faite, retirée, ou périmée).
pub fn check(app: &AppPaths, api: &Api, watch: &mut Watch, force: bool) -> Result<Option<Vec<Follower>>> {
    let _one = lock(app)?;
    let Some(mut s) = load(app, &api.client_id).filter(|s| !s.expired) else {
        *watch = Watch::default();
        return Ok(None);
    };
    let mut denied = force && matches!(api.validate(&s), Err(Fail::Denied));
    for _ in 0..2 {
        if denied {
            let Some(next) = renew(app, api, &s)? else {
                *watch = Watch::default();
                return Ok(None);
            };
            s = next;
        }
        match api.followers(&s) {
            Ok((list, total)) => {
                if let Some(n) = total.filter(|_| total != watch.total) {
                    store_total(app, &s.user_id, n);
                }
                watch.total = total.or(watch.total);
                return Ok(Some(watch.feed(&list)));
            }
            Err(Fail::Denied) => denied = true,
            Err(Fail::Other(e)) => return Err(e),
        }
    }
    Err(Error::Other("Twitch refuse la liste des follows".into()))
}

/// Alerte d'overlay (`triggerAlert`) pour un follow.
pub fn alert(name: &str) -> Value {
    serde_json::json!([{ "kind": "follow", "kicker": "Nouveau follow", "name": name, "detail": "Merci pour le follow !" }])
}

/// Horodatage de la dernière vérification réussie, pour l'interface.
pub fn mark_ok(app: &AppPaths) {
    let _ = util::write_atomic(&app.state_dir.join("twitch-follows.ok"), util::now_unix().to_string().as_bytes());
}
pub fn last_ok(app: &AppPaths) -> Option<u64> {
    std::fs::read_to_string(app.state_dir.join("twitch-follows.ok")).ok()?.trim().parse().ok()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Script = Arc<Mutex<Vec<(&'static str, u16, String)>>>;

    /// Faux Twitch : répond dans l'ordre du scénario, et vérifie le début de chaque requête.
    fn fake(script: Vec<(&'static str, u16, String)>) -> (Api, Script, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let (script, seen): (Script, Arc<Mutex<Vec<String>>>) = (Arc::new(Mutex::new(script)), Arc::default());
        let (sc, se) = (script.clone(), seen.clone());
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let (mut req, mut b) = (Vec::new(), [0u8; 4096]);
                loop {
                    let n = s.read(&mut b).unwrap_or(0);
                    req.extend_from_slice(&b[..n]);
                    let t = String::from_utf8_lossy(&req).to_string();
                    let done = t.split_once("\r\n\r\n").is_some_and(|(h, body)| {
                        let len = h.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap())).unwrap_or(0);
                        body.len() >= len
                    });
                    if n == 0 || done {
                        break;
                    }
                }
                let t = String::from_utf8_lossy(&req).to_string();
                let mut g = sc.lock().unwrap();
                let (code, body) = if !g.is_empty() && t.starts_with(g[0].0) { let x = g.remove(0); (x.1, x.2) } else { (500, format!("{{\"message\":\"inattendu : {}\"}}", t.lines().next().unwrap_or_default())) };
                se.lock().unwrap().push(t);
                let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            }
        });
        (Api { id: base.clone(), helix: base, client_id: "clientdetest0123456789".into() }, script, seen)
    }
    fn tmp() -> AppPaths {
        let a = AppPaths::at(&std::env::temp_dir().join(format!("ls-tw-{}", util::short_id())));
        a.ensure().unwrap();
        a
    }
    fn list(v: &[(&str, &str)]) -> String {
        let d: Vec<Value> = v.iter().map(|(n, at)| serde_json::json!({ "user_id": format!("id-{n}"), "user_login": n, "user_name": n, "followed_at": at })).collect();
        serde_json::json!({ "total": 9, "data": d, "pagination": {} }).to_string()
    }
    const TOKEN: &str = r#"{"access_token":"acces1","refresh_token":"renouv1","expires_in":14400,"scope":["moderator:read:followers"],"token_type":"bearer"}"#;
    const WHO: &str = r#"{"client_id":"x","login":"machaine","user_id":"42","scopes":["moderator:read:followers","channel:read:stream_key","channel:manage:broadcast"],"expires_in":1}"#;

    #[test]
    fn device_flow_then_follow_alert_then_refresh() {
        let app = tmp();
        let (api, script, seen) = fake(vec![
            ("POST /device", 200, r#"{"device_code":"dev1","expires_in":1800,"interval":5,"user_code":"ABCDEFGH","verification_uri":"https://www.twitch.tv/activate?public=true&device-code=ABCDEFGH"}"#.into()),
            ("POST /token", 400, r#"{"status":400,"message":"authorization_pending"}"#.into()),
            ("POST /token", 200, TOKEN.into()),
            ("GET /validate", 200, WHO.into()),
            // départ, puis un nouveau follow
            ("GET /channels/followers?broadcaster_id=42", 200, list(&[("ancien", "2026-12-22T18:00:00Z")])),
            ("GET /channels/followers", 200, list(&[("Nouveau", "2026-12-22T18:19:00Z"), ("ancien", "2026-12-22T18:00:00Z")])),
            // jeton de 4 h périmé : renouvelé sans rien perdre
            ("GET /channels/followers", 401, r#"{"message":"Invalid OAuth token"}"#.into()),
            ("POST /token", 200, TOKEN.replace("acces1", "acces2").replace("renouv1", "renouv2")),
            ("GET /channels/followers", 200, list(&[("Encore", "2026-12-22T18:30:00Z"), ("Nouveau", "2026-12-22T18:19:00Z")])),
        ]);
        let d = api.start().unwrap();
        assert_eq!((d.user_code.as_str(), d.interval), ("ABCDEFGH", 5));
        assert!(matches!(api.poll(&d.device_code).unwrap(), Poll::Pending));
        let Poll::Done(s) = api.poll(&d.device_code).unwrap() else { panic!() };
        assert_eq!((s.login.as_str(), s.user_id.as_str()), ("machaine", "42"));
        save(&app, &s).unwrap();

        let mut w = Watch::default();
        assert!(check(&app, &api, &mut w, false).unwrap().unwrap().is_empty(), "les anciens follows ne sont pas annoncés");
        assert_eq!((w.total, total(&app, &s)), (Some(9), Some(9)), "total pour la barre d'objectif, gardé pour l'interface");
        assert_eq!(total(&app, &Session { user_id: "43".into(), ..(*s).clone() }), None, "jamais le total d'un autre compte");
        let new = check(&app, &api, &mut w, false).unwrap().unwrap();
        assert_eq!(new.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Nouveau"]);
        let new = check(&app, &api, &mut w, false).unwrap().unwrap();
        assert_eq!(new.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Encore"]);
        assert!(script.lock().unwrap().is_empty(), "scénario entièrement joué");

        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("scopes=moderator%3Aread%3Afollowers%20channel%3Aread%3Astream_key%20channel%3Amanage%3Abroadcast"));
        assert!(seen[4].contains("Bearer acces1") && seen[4].contains("Client-Id: clientdetest0123456789"));
        assert!(seen[7].contains("refresh_token=renouv1") && seen[8].contains("Bearer acces2"));
        // Jamais en clair sur le disque.
        for f in util::walk_files(&app.state_dir).unwrap() {
            let raw = std::fs::read(app.state_dir.join(&f)).unwrap();
            assert!(!raw.windows(5).any(|x| x == b"acces" || x == b"renou"), "{}", f.display());
        }
        assert_eq!(load(&app, &api.client_id).unwrap().refresh, "renouv2");
        assert!(load(&app, "autreidentifiant0123").is_none());
    }

    fn linked(scopes: &[&str]) -> Session {
        Session { client_id: "clientdetest0123456789".into(), access: "a".into(), refresh: "r".into(), user_id: "42".into(), login: "moi".into(), scopes: scopes.iter().map(|s| s.to_string()).collect(), expired: false }
    }

    /// Clé, titre et catégorie : jeton périmé renouvelé en route, corps JSON, permissions gardées.
    #[test]
    fn key_title_and_category() {
        let app = tmp();
        let (api, script, seen) = fake(vec![
            ("GET /streams/key?broadcaster_id=42", 401, "{}".into()),
            ("POST /token", 200, TOKEN.into()),
            ("GET /streams/key?broadcaster_id=42", 200, r#"{"data":[{"stream_key":"live_42_secrete"}]}"#.into()),
            ("GET /channels?broadcaster_id=42", 200, r#"{"data":[{"title":"Ranked !","game_id":"516575","game_name":"VALORANT"}]}"#.into()),
            ("GET /search/categories?first=8&query=l%C3%A9a%20%26", 200, r#"{"data":[{"id":"1","name":"Léa","box_art_url":"x"},{"id":"2"}]}"#.into()),
            ("PATCH /channels?broadcaster_id=42", 204, String::new()),
            ("PATCH /channels?broadcaster_id=42", 400, r#"{"message":"The title is invalid"}"#.into()),
        ]);
        save(&app, &linked(&SCOPES)).unwrap();
        assert_eq!(manage(&app, &api, |s| api.stream_key(s)).unwrap(), "live_42_secrete");
        assert!(load(&app, &api.client_id).unwrap().can_manage(), "permissions gardées après renouvellement");
        assert_eq!(manage(&app, &api, |s| api.channel(s)).unwrap(), Channel { title: "Ranked !".into(), category: Category { id: "516575".into(), name: "VALORANT".into() } });
        assert_eq!(manage(&app, &api, |s| api.categories(s, "léa &")).unwrap(), [Category { id: "1".into(), name: "Léa".into() }]);
        manage(&app, &api, |s| api.set_channel(s, "Été \"ranked\" 🔥", "516575")).unwrap();
        assert!(manage(&app, &api, |s| api.set_channel(s, "x", "")).unwrap_err().to_string().contains("400"));
        assert!(script.lock().unwrap().is_empty());
        let seen = seen.lock().unwrap();
        let (head, body) = seen[5].split_once("\r\n\r\n").unwrap();
        assert!(head.contains("Content-Type: application/json") && head.contains("Bearer acces1"));
        assert_eq!(serde_json::from_str::<Value>(body).unwrap(), serde_json::json!({ "title": "Été \"ranked\" 🔥", "game_id": "516575" }));
    }

    /// Compte lié avant la 2.0 : ses alertes continuent, et rien n'est demandé sans la permission.
    #[test]
    fn older_link_keeps_working_without_the_new_permissions() {
        let app = tmp();
        let (api, ..) = fake(vec![("GET /channels/followers", 200, list(&[]))]);
        let old = r#"{"client_id":"clientdetest0123456789","access":"a","refresh":"r","user_id":"42","login":"moi"}"#;
        secrets::store(&secrets::dir(&app), SECRET, old).unwrap();
        assert!(!load(&app, &api.client_id).unwrap().can_manage());
        assert!(manage(&app, &api, |s| api.stream_key(s)).unwrap_err().to_string().contains("reconnecter"));
        assert_eq!(refresh_total(&app, &api).unwrap(), Some(9));
    }

    #[test]
    fn revoked_access_asks_to_reconnect_and_outage_does_not() {
        let app = tmp();
        save(&app, &linked(&[])).unwrap();
        let (api, ..) = fake(vec![
            ("GET /validate", 401, "{}".into()),
            ("POST /token", 503, "{}".into()),
            ("GET /validate", 401, "{}".into()),
            ("POST /token", 400, r#"{"message":"Invalid refresh token"}"#.into()),
        ]);
        let mut w = Watch::default();
        assert!(check(&app, &api, &mut w, true).is_err());
        assert!(!load(&app, &api.client_id).unwrap().expired, "panne de Twitch : la connexion est gardée");
        assert!(check(&app, &api, &mut w, true).unwrap().is_none());
        assert!(load(&app, &api.client_id).unwrap().expired);
        assert!(check(&app, &api, &mut w, true).unwrap().is_none(), "périmée : plus aucun appel");
        forget(&app).unwrap();
        assert!(load(&app, &api.client_id).is_none());
    }

    /// L'interface relit le total elle-même, jeton périmé compris, sans déconnecter le compte.
    #[test]
    fn interface_refreshes_the_total_and_reads_the_profile() {
        let app = tmp();
        let s = linked(&[]);
        let (api, script, _) = fake(vec![
            ("GET /channels/followers", 401, "{}".into()),
            ("POST /token", 200, TOKEN.into()),
            ("GET /channels/followers", 200, list(&[])),
            ("GET /users", 200, r#"{"data":[{"display_name":"Moi","profile_image_url":"https://exemple.fr/photo.png"}]}"#.into()),
        ]);
        assert_eq!(refresh_total(&app, &api).unwrap(), None, "compte non lié : aucun appel");
        save(&app, &s).unwrap();
        assert_eq!(refresh_total(&app, &api).unwrap(), Some(9));
        let s = load(&app, &api.client_id).unwrap();
        assert_eq!((total(&app, &s), s.refresh.as_str()), (Some(9), "renouv1"));
        assert!(identity(&app, &api).is_err(), "photo hors de Twitch refusée");
        assert!(script.lock().unwrap().is_empty());
        assert!(is_picture("https://static-cdn.jtvnw.net/jtv_user_pictures/x.png") && !is_picture("https://static-cdn.jtvnw.net.pirate.tld/x.png"));
        forget(&app).unwrap();
        assert_eq!(total(&app, &s), None);
    }

    /// Vrai Twitch, sans compte (lancé à la main : `cargo test -- --ignored real_twitch`).
    #[test]
    #[ignore = "Internet"]
    fn real_twitch_answers_over_https() {
        let api = Api { id: "https://id.twitch.tv/oauth2".into(), helix: "https://api.twitch.tv/helix".into(), client_id: "identifiantinexistant00".into() };
        let err = api.start().err().unwrap().to_string();
        assert!(err.contains("400"), "{err}");
        let s = Session { access: "faux".into(), refresh: "faux".into(), ..linked(&SCOPES) };
        assert!(matches!(api.validate(&s), Err(Fail::Denied)) && matches!(api.followers(&s), Err(Fail::Denied)) && matches!(api.refresh(&s), Err(Fail::Denied)));
        assert!(matches!(api.stream_key(&s), Err(Fail::Denied)) && matches!(api.channel(&s), Err(Fail::Denied)) && matches!(api.categories(&s, "a"), Err(Fail::Denied)) && matches!(api.set_channel(&s, "a", ""), Err(Fail::Denied)));
    }

    #[test]
    fn watch_ignores_old_follows_and_unfollows() {
        let f = |n: &str, at: &str| Follower { id: n.into(), name: n.into(), at: at.into() };
        let mut w = Watch::default();
        assert!(w.feed(&[f("b", "2026-01-02T00:00:00Z"), f("a", "2026-01-01T00:00:00Z")]).is_empty());
        // « b » s'en va : « vieux » remonte dans la liste sans être annoncé.
        assert!(w.feed(&[f("a", "2026-01-01T00:00:00Z"), f("vieux", "2025-01-01T00:00:00Z")]).is_empty());
        let two = w.feed(&[f("d", "2026-01-04T00:00:00Z"), f("c", "2026-01-03T00:00:00Z")]);
        assert_eq!(two.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["c", "d"], "dans l'ordre d'arrivée");
        assert!(w.feed(&[f("d", "2026-01-05T00:00:00Z")]).is_empty(), "unfollow puis refollow : une seule annonce");
        // Chaîne sans aucun follow : le tout premier est annoncé.
        let mut w = Watch::default();
        assert!(w.feed(&[]).is_empty());
        assert_eq!(w.feed(&[f("premier", "2026-01-04T00:00:00Z")]).len(), 1);
    }
}
