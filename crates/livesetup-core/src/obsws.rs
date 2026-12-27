//! Client obs-websocket **v5** minimal, synchrone (aucun runtime async ⇒ RAM minimale).
//!
//! Protocole (https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md) :
//! - Serveur → `Hello` (op 0) : `{obsWebSocketVersion, rpcVersion, authentication?:{challenge, salt}}`
//! - Client → `Identify` (op 1) : `{rpcVersion: 1, authentication?, eventSubscriptions}`
//!   authentication = base64(sha256( base64(sha256(password + salt)) + challenge ))
//! - Serveur → `Identified` (op 2)
//! - Client → `Request` (op 6) `{requestType, requestId, requestData}` ;
//!   Serveur → `RequestResponse` (op 7) `{requestType, requestId, requestStatus:{result, code, comment?}, responseData?}`
//! - Événements : op 5. On s'abonne à **aucun** (`eventSubscriptions = 0`) : le daemon ne
//!   reçoit que les réponses à ses propres requêtes ⇒ zéro réveil quand rien ne se passe.
//!
//! Sous-protocole WebSocket : `obswebsocket.json`.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};
use tungstenite::client::IntoClientRequest;
use tungstenite::{Message, WebSocket};

pub const RPC_VERSION: u64 = 1;

/// `RequestStatus::NotReady` ✅ (protocole v5) : OBS accepte la connexion avant d'avoir fini de
/// charger, ou change de collection. La même requête passe quelques instants plus tard.
pub const NOT_READY: i64 = 207;

/// Méthodes du contrat `window.LiveSetupOverlay` (v2) appelables depuis OBS : liste fermée,
/// sous-ensemble de `CALLABLE` dans `templates/overlays/_base/overlay-api.js`. `setPaused` en est
/// exclu volontairement : réservé aux aperçus de l'application, il figerait les overlays à l'antenne.
pub const OVERLAY_METHODS: &[&str] = &["setState", "setTheme", "configure", "setCountdown", "triggerAlert", "setGoal", "setSafeZones"];

#[derive(Debug)]
pub enum WsError {
    Connect(String),
    Protocol(String),
    /// Échec d'authentification (code de fermeture 4009) : inutile de réessayer en boucle.
    Auth,
    Request { request_type: String, code: i64, comment: String },
}

impl std::fmt::Display for WsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WsError::Connect(e) => write!(f, "connexion impossible : {e}"),
            WsError::Protocol(e) => write!(f, "protocole : {e}"),
            WsError::Auth => write!(f, "authentification obs-websocket refusée (mot de passe ?)"),
            WsError::Request { request_type, code, comment } => write!(f, "{request_type} → code {code} {comment}"),
        }
    }
}

pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = B64.encode(Sha256::digest(format!("{password}{salt}").as_bytes()));
    B64.encode(Sha256::digest(format!("{secret}{challenge}").as_bytes()))
}

pub struct ObsClient {
    ws: WebSocket<TcpStream>,
    next_id: u64,
    pub obs_version: String,
    pub ws_version: String,
}

impl ObsClient {
    pub fn connect(port: u16, password: Option<&str>, timeout: Duration) -> Result<Self, WsError> {
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let stream = TcpStream::connect_timeout(&addr, timeout).map_err(|e| WsError::Connect(e.to_string()))?;
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
        stream.set_write_timeout(Some(Duration::from_secs(5))).ok();
        let mut req = format!("ws://127.0.0.1:{port}").into_client_request().map_err(|e| WsError::Protocol(e.to_string()))?;
        req.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
        let (ws, _) = tungstenite::client(req, stream).map_err(|e| WsError::Connect(e.to_string()))?;
        let mut c = ObsClient { ws, next_id: 1, obs_version: String::new(), ws_version: String::new() };

        let hello = c.read_op(0)?;
        let d = &hello["d"];
        c.ws_version = d["obsWebSocketVersion"].as_str().unwrap_or_default().to_string();
        let mut identify = json!({ "rpcVersion": RPC_VERSION, "eventSubscriptions": 0 });
        if let Some(auth) = d.get("authentication") {
            let pw = password.ok_or(WsError::Auth)?;
            let (salt, challenge) = (auth["salt"].as_str().unwrap_or_default(), auth["challenge"].as_str().unwrap_or_default());
            identify["authentication"] = json!(auth_string(pw, salt, challenge));
        }
        c.send(json!({ "op": 1, "d": identify }))?;
        c.read_op(2)?;
        if let Ok(v) = c.request("GetVersion", json!({})) {
            c.obs_version = v["obsVersion"].as_str().unwrap_or_default().to_string();
        }
        Ok(c)
    }

    fn send(&mut self, v: Value) -> Result<(), WsError> {
        self.ws.send(Message::Text(v.to_string())).map_err(|e| WsError::Protocol(e.to_string()))
    }

    fn read_json(&mut self) -> Result<Value, WsError> {
        loop {
            match self.ws.read() {
                Ok(Message::Text(t)) => return serde_json::from_str(&t).map_err(|e| WsError::Protocol(e.to_string())),
                Ok(Message::Close(frame)) => {
                    if frame.as_ref().map(|f| u16::from(f.code)) == Some(4009) {
                        return Err(WsError::Auth);
                    }
                    return Err(WsError::Protocol(format!("fermé par OBS : {frame:?}")));
                }
                Ok(_) => continue, // ping/pong gérés par tungstenite, binaire ignoré
                Err(e) => return Err(WsError::Protocol(e.to_string())),
            }
        }
    }

    /// `false` : OBS ferme la connexion, le client est à abandonner. À appeler régulièrement sur une
    /// connexion gardée ouverte : en se fermant, OBS attend la réponse puis la coupure de chaque client.
    /// ✅ Constaté : 5 s à chaque fermeture, jusqu'à 1 min 48 avec un client inactif ; OBS rouvert entre-temps
    /// n'affiche plus aucun overlay (« CEF failed to initialize »).
    pub fn alive(&mut self) -> bool {
        if self.ws.get_ref().set_nonblocking(true).is_err() {
            return false;
        }
        let open = loop {
            match self.ws.read() {
                Ok(Message::Close(_)) => break false, // la réponse part avec `flush`
                Ok(_) => continue,
                Err(tungstenite::Error::Io(e)) if e.kind() == std::io::ErrorKind::WouldBlock => break true,
                Err(_) => break false,
            }
        };
        let blocking = self.ws.get_ref().set_nonblocking(false).is_ok();
        if !open {
            let _ = self.ws.flush();
        }
        open && blocking
    }

    fn read_op(&mut self, op: u64) -> Result<Value, WsError> {
        loop {
            let v = self.read_json()?;
            if v["op"].as_u64() == Some(op) {
                return Ok(v);
            }
        }
    }

    /// Requête synchrone : renvoie `responseData` (ou `null`).
    pub fn request(&mut self, request_type: &str, data: Value) -> Result<Value, WsError> {
        let id = self.next_id.to_string();
        self.next_id += 1;
        self.send(json!({ "op": 6, "d": { "requestType": request_type, "requestId": id, "requestData": data } }))?;
        loop {
            let v = self.read_json()?;
            if v["op"].as_u64() != Some(7) || v["d"]["requestId"].as_str() != Some(id.as_str()) {
                continue; // événement ou réponse obsolète
            }
            let st = &v["d"]["requestStatus"];
            if st["result"].as_bool() == Some(true) {
                return Ok(v["d"].get("responseData").cloned().unwrap_or(Value::Null));
            }
            return Err(WsError::Request {
                request_type: request_type.into(),
                code: st["code"].as_i64().unwrap_or(0),
                comment: st["comment"].as_str().unwrap_or_default().into(),
            });
        }
    }

    /// Comme [`Self::request`], en patientant tant qu'OBS répond « pas encore prêt ».
    pub fn request_ready(&mut self, request_type: &str, data: Value, deadline: Instant) -> Result<Value, WsError> {
        loop {
            match self.request(request_type, data.clone()) {
                Err(WsError::Request { code: NOT_READY, .. }) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(400)),
                r => return r,
            }
        }
    }

    /// Lit une sélection d'OBS et la corrige si besoin. Renvoie (valeur active, corrigée ?).
    fn select(&mut self, [list, key, set, arg]: [&str; 4], wanted: &str, deadline: Instant) -> Result<(String, bool), WsError> {
        let read = |c: &mut Self| c.request_ready(list, json!({}), deadline).map(|v| v[key].as_str().unwrap_or_default().to_string());
        let mut current = read(self)?;
        if current == wanted {
            return Ok((current, false));
        }
        match self.request_ready(set, json!({ arg: wanted }), deadline) {
            Ok(_) => {}
            Err(WsError::Request { .. }) => return Ok((current, false)), // inconnu d'OBS
            Err(e) => return Err(e),
        }
        let until = deadline.min(Instant::now() + Duration::from_secs(10));
        loop {
            current = read(self)?;
            if current == wanted || Instant::now() >= until {
                let fixed = current == wanted;
                return Ok((current, fixed));
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }
    /// ✅ `GetProfileList` / `SetCurrentProfile`.
    pub fn select_profile(&mut self, name: &str, deadline: Instant) -> Result<(String, bool), WsError> {
        self.select(["GetProfileList", "currentProfileName", "SetCurrentProfile", "profileName"], name, deadline)
    }
    /// ✅ `GetSceneCollectionList` / `SetCurrentSceneCollection`.
    pub fn select_collection(&mut self, name: &str, deadline: Instant) -> Result<(String, bool), WsError> {
        self.select(["GetSceneCollectionList", "currentSceneCollectionName", "SetCurrentSceneCollection", "sceneCollectionName"], name, deadline)
    }
    /// Profil actif dans OBS (lecture seule).
    pub fn current_profile(&mut self, deadline: Instant) -> Result<String, WsError> {
        Ok(self.request_ready("GetProfileList", json!({}), deadline)?["currentProfileName"].as_str().unwrap_or_default().to_string())
    }

    // ── Requêtes utilisées (noms exacts du protocole v5) ─────────────────────
    pub fn set_program_scene(&mut self, scene: &str) -> Result<(), WsError> {
        self.request("SetCurrentProgramScene", json!({ "sceneName": scene })).map(|_| ())
    }
    pub fn current_program_scene(&mut self) -> Result<String, WsError> {
        // `currentProgramSceneName` (v5.0+) ; `sceneName` en 5.3+.
        let v = self.request("GetCurrentProgramScene", json!({}))?;
        Ok(v["currentProgramSceneName"].as_str().or(v["sceneName"].as_str()).unwrap_or_default().to_string())
    }
    pub fn current_collection(&mut self) -> Result<String, WsError> {
        let v = self.request("GetSceneCollectionList", json!({}))?;
        Ok(v["currentSceneCollectionName"].as_str().unwrap_or_default().to_string())
    }
    pub fn set_input_mute(&mut self, input: &str, muted: bool) -> Result<(), WsError> {
        self.request("SetInputMute", json!({ "inputName": input, "inputMuted": muted })).map(|_| ())
    }
    pub fn set_input_volume_db(&mut self, input: &str, db: f64) -> Result<(), WsError> {
        self.request("SetInputVolume", json!({ "inputName": input, "inputVolumeDb": db })).map(|_| ())
    }
    pub fn stream_status(&mut self) -> Result<Value, WsError> {
        self.request("GetStreamStatus", json!({}))
    }
    pub fn stats(&mut self) -> Result<Value, WsError> {
        self.request("GetStats", json!({}))
    }

    /// Service de diffusion du profil courant : `{ streamServiceType, streamServiceSettings }`.
    /// ✅ requêtes obs-websocket v5 `GetStreamServiceSettings` / `SetStreamServiceSettings`.
    /// Le résultat contient la clé de stream : ne jamais l'afficher ni le journaliser.
    pub fn stream_service(&mut self) -> Result<Value, WsError> {
        self.request("GetStreamServiceSettings", json!({}))
    }
    /// OBS persiste lui-même le service dans `service.json` du profil courant. Refusé par OBS
    /// pendant un live (on vérifie aussi `GetStreamStatus` avant d'appeler).
    pub fn set_stream_service(&mut self, service_type: &str, settings: Value) -> Result<(), WsError> {
        let deadline = Instant::now() + Duration::from_secs(8);
        self.request_ready("SetStreamServiceSettings", json!({ "streamServiceType": service_type, "streamServiceSettings": settings }), deadline).map(|_| ())
    }
    // ── Streamdeck (requêtes v5 ✅ : GetSceneList, GetSpecialInputs, GetInputMute,
    //    ToggleInputMute, StartStream, StopStream) ─────────────────────────────
    /// Noms des scènes dans l'ordre affiché par OBS (en haut de la liste = premier).
    /// `GetSceneList.scenes` est rangé par `sceneIndex` croissant = bas de la liste OBS.
    pub fn scene_names(&mut self) -> Result<Vec<String>, WsError> {
        let v = self.request("GetSceneList", json!({}))?;
        let mut scenes: Vec<(i64, String)> = v["scenes"]
            .as_array()
            .map(|a| a.iter().filter_map(|s| Some((s["sceneIndex"].as_i64().unwrap_or(0), s["sceneName"].as_str()?.to_string()))).collect())
            .unwrap_or_default();
        scenes.sort_by_key(|s| std::cmp::Reverse(s.0));
        Ok(scenes.into_iter().map(|s| s.1).collect())
    }
    /// Nom de la source « Micro/Aux » globale (`mic1`), celle que LiveSetup crée pour le micro.
    pub fn mic_input(&mut self) -> Result<Option<String>, WsError> {
        let v = self.request("GetSpecialInputs", json!({}))?;
        Ok(v["mic1"].as_str().filter(|s| !s.is_empty()).map(str::to_string))
    }
    pub fn input_muted(&mut self, input: &str) -> Result<bool, WsError> {
        Ok(self.request("GetInputMute", json!({ "inputName": input }))?["inputMuted"].as_bool().unwrap_or(false))
    }
    /// Bascule et renvoie le nouvel état (`true` = coupé).
    pub fn toggle_mute(&mut self, input: &str) -> Result<bool, WsError> {
        Ok(self.request("ToggleInputMute", json!({ "inputName": input }))?["inputMuted"].as_bool().unwrap_or(false))
    }
    pub fn start_stream(&mut self) -> Result<(), WsError> {
        self.request("StartStream", json!({})).map(|_| ())
    }
    pub fn stop_stream(&mut self) -> Result<(), WsError> {
        self.request("StopStream", json!({})).map(|_| ())
    }

    pub fn is_streaming(&mut self) -> Result<bool, WsError> {
        Ok(self.stream_status()?["outputActive"].as_bool().unwrap_or(false))
    }

    /// Appelle le contrat des overlays dans **toutes** les sources Navigateur d'OBS : requête
    /// vendor d'obs-browser `emit_event` → `CustomEvent("livesetup", { detail })` dans chaque page
    /// (les sources arrêtées car masquées ne le reçoivent pas).
    /// VERIFY(OBS) : vendor `obs-browser`, requête `emit_event` (`event_name`, `event_data`), OBS 28+.
    pub fn overlay_call(&mut self, method: &str, args: Value) -> Result<(), WsError> {
        self.overlay_call_id(method, args, None)
    }

    /// Idem avec un identifiant d'appel : les pages ignorent un même `id` reçu deux fois
    /// (obs-websocket + bus local du daemon).
    pub fn overlay_call_id(&mut self, method: &str, args: Value, id: Option<&str>) -> Result<(), WsError> {
        if !OVERLAY_METHODS.contains(&method) || !args.is_array() {
            return Err(WsError::Protocol(format!("appel d'overlay refusé : {method}")));
        }
        self.request("CallVendorRequest", vendor_event(method, &args, id)).map(|_| ())
    }
}

/// Requête `emit_event` d'obs-browser. obs-browser convertit `event_data` en `obs_data`, qui ne
/// garde que les tableaux d'objets : `[true]` ou `[300]` y seraient perdus. Les arguments partent
/// donc aussi en texte JSON (`argsJson`), que `overlay-api.js` relit en priorité.
fn vendor_event(method: &str, args: &Value, id: Option<&str>) -> Value {
    let mut ev = json!({ "method": method, "args": args, "argsJson": args.to_string() });
    if let Some(id) = id {
        ev["id"] = json!(id);
    }
    json!({
        "vendorName": "obs-browser",
        "requestType": "emit_event",
        "requestData": { "event_name": "livesetup", "event_data": ev }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use tungstenite::handshake::server::{Request, Response};

    #[test]
    fn vendor_event_carries_primitive_args_as_json_text() {
        let v = vendor_event("setSafeZones", &json!([true]), Some("x1"));
        let ev = &v["requestData"]["event_data"];
        assert_eq!(ev["argsJson"], "[true]");
        assert_eq!(ev["id"], "x1");
        assert_eq!(v["requestData"]["event_name"], "livesetup");
        let v = vendor_event("setCountdown", &json!([300]), None);
        assert_eq!(v["requestData"]["event_data"]["argsJson"], "[300]");
    }

    /// La liste Rust et le contrat JS ne doivent pas diverger : toute méthode appelable depuis OBS
    /// existe dans `CALLABLE`, et seule `setPaused` (aperçus de l'application) en est exclue.
    #[test]
    fn overlay_methods_match_the_js_contract() {
        let js = include_str!("../../../templates/overlays/_base/overlay-api.js");
        let line = js.lines().find(|l| l.contains("var CALLABLE")).expect("CALLABLE introuvable");
        let callable: Vec<&str> = line.split('\'').skip(1).step_by(2).collect();
        for m in OVERLAY_METHODS {
            assert!(callable.contains(m), "{m} absent de CALLABLE");
        }
        let excluded: Vec<&str> = callable.iter().copied().filter(|m| !OVERLAY_METHODS.contains(m)).collect();
        assert_eq!(excluded, ["setPaused"]);
    }

    /// OBS se ferme : le client inactif le voit, répond, et OBS n'attend plus.
    #[test]
    fn an_idle_client_answers_when_obs_closes() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (close, wait) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let mut ws = tungstenite::accept_hdr(listener.accept().unwrap().0, |_: &Request, mut resp: Response| {
                resp.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
                Ok(resp)
            })
            .unwrap();
            ws.send(Message::Text(json!({"op":0,"d":{"obsWebSocketVersion":"5.6.0","rpcVersion":1}}).to_string())).unwrap();
            ws.read().unwrap();
            ws.send(Message::Text(json!({"op":2,"d":{"negotiatedRpcVersion":1}}).to_string())).unwrap();
            for _ in 0..2 {
                let r: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
                ws.send(Message::Text(json!({"op":7,"d":{"requestId":r["d"]["requestId"],"requestStatus":{"result":true,"code":100},"responseData":{"outputActive":true}}}).to_string())).unwrap();
            }
            wait.recv().unwrap();
            ws.close(None).unwrap();
            ws.get_ref().set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            assert!(matches!(ws.read(), Ok(Message::Close(_))), "le client répond à la fermeture");
        });
        let mut c = ObsClient::connect(port, None, Duration::from_secs(2)).unwrap();
        assert!(c.alive() && c.alive(), "rien à lire : toujours ouvert");
        assert!(c.is_streaming().unwrap(), "une requête passe encore après la vérification");
        close.send(()).unwrap();
        let until = Instant::now() + Duration::from_secs(3);
        while c.alive() {
            assert!(Instant::now() < until, "fermeture jamais vue");
            std::thread::sleep(Duration::from_millis(20));
        }
        server.join().unwrap();
    }

    #[test]
    fn auth_is_deterministic_base64_sha256() {
        let a = auth_string("supersecretpassword", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=");
        assert_eq!(a, auth_string("supersecretpassword", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="));
        assert_eq!(B64.decode(&a).unwrap().len(), 32);
        assert_ne!(a, auth_string("autre", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="));
    }

    /// OBS encore en chargement (207) puis ouvert sur un profil personnel : on patiente, on corrige,
    /// et on ne renvoie jamais un nom vide.
    #[test]
    fn selection_waits_for_obs_and_is_verified() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut ws = tungstenite::accept_hdr(listener.accept().unwrap().0, |_: &Request, mut resp: Response| {
                resp.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
                Ok(resp)
            })
            .unwrap();
            ws.send(Message::Text(json!({"op":0,"d":{"obsWebSocketVersion":"5.6.0","rpcVersion":1}}).to_string())).unwrap();
            ws.read().unwrap();
            ws.send(Message::Text(json!({"op":2,"d":{"negotiatedRpcVersion":1}}).to_string())).unwrap();
            let (mut profile, mut busy) = ("Perso".to_string(), 1);
            while let Ok(Message::Text(t)) = ws.read() {
                let r: Value = serde_json::from_str(&t).unwrap();
                let (ty, id) = (r["d"]["requestType"].as_str().unwrap().to_string(), r["d"]["requestId"].clone());
                let (code, data) = match ty.as_str() {
                    "GetProfileList" if busy > 0 => {
                        busy -= 1;
                        (207, json!({}))
                    }
                    "GetProfileList" => (100, json!({ "currentProfileName": profile })),
                    "SetCurrentProfile" if r["d"]["requestData"]["profileName"] == "LiveSetup" => {
                        profile = "LiveSetup".into();
                        (100, json!({}))
                    }
                    "GetVersion" => (100, json!({ "obsVersion": "33.0.3" })),
                    _ => (600, json!({})),
                };
                ws.send(Message::Text(json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":code == 100,"code":code},"responseData":data}}).to_string())).unwrap();
            }
        });
        let mut c = ObsClient::connect(port, None, Duration::from_secs(2)).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        assert_eq!(c.current_profile(deadline).unwrap(), "Perso", "207 puis réponse");
        assert_eq!(c.select_profile("Inconnu", deadline).unwrap(), ("Perso".to_string(), false));
        assert_eq!(c.select_profile("LiveSetup", deadline).unwrap(), ("LiveSetup".to_string(), true));
        assert_eq!(c.select_profile("LiveSetup", deadline).unwrap(), ("LiveSetup".to_string(), false));
        drop(c);
        server.join().unwrap();
    }

    /// Faux serveur obs-websocket : vérifie la poignée de main, l'auth et le routage requête/réponse.
    #[test]
    fn handshake_auth_and_requests_against_fake_server() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept_hdr(stream, |req: &Request, mut resp: Response| {
                assert_eq!(req.headers().get("Sec-WebSocket-Protocol").unwrap(), "obswebsocket.json");
                resp.headers_mut().insert("Sec-WebSocket-Protocol", "obswebsocket.json".parse().unwrap());
                Ok(resp)
            })
            .unwrap();
            let (salt, challenge) = ("c2FsdA==", "Y2hhbGxlbmdl");
            ws.send(Message::Text(json!({"op":0,"d":{"obsWebSocketVersion":"5.6.0","rpcVersion":1,"authentication":{"salt":salt,"challenge":challenge}}}).to_string())).unwrap();
            let ident: Value = serde_json::from_str(&ws.read().unwrap().into_text().unwrap()).unwrap();
            assert_eq!(ident["op"], 1);
            assert_eq!(ident["d"]["eventSubscriptions"], 0);
            assert_eq!(ident["d"]["authentication"], auth_string("pw", salt, challenge));
            ws.send(Message::Text(json!({"op":2,"d":{"negotiatedRpcVersion":1}}).to_string())).unwrap();
            loop {
                let Ok(msg) = ws.read() else { break };
                let Ok(t) = msg.into_text() else { break };
                let Ok(r) = serde_json::from_str::<Value>(&t) else { break };
                let (ty, id) = (r["d"]["requestType"].as_str().unwrap().to_string(), r["d"]["requestId"].clone());
                // Un événement parasite avant la réponse : le client doit l'ignorer.
                ws.send(Message::Text(json!({"op":5,"d":{"eventType":"Noise"}}).to_string())).unwrap();
                let resp = match ty.as_str() {
                    "GetVersion" => json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":true,"code":100},"responseData":{"obsVersion":"33.0.3"}}}),
                    "SetCurrentProgramScene" if r["d"]["requestData"]["sceneName"] == "Jeu" => json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":true,"code":100}}}),
                    "CallVendorRequest" => {
                        let q = &r["d"]["requestData"];
                        assert_eq!(q["vendorName"], "obs-browser");
                        assert_eq!(q["requestType"], "emit_event");
                        assert_eq!(q["requestData"]["event_name"], "livesetup");
                        assert_eq!(q["requestData"]["event_data"]["method"], "triggerAlert");
                        assert_eq!(q["requestData"]["event_data"]["args"][0]["kind"], "raid");
                        json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":true,"code":100},"responseData":{"vendorName":"obs-browser","requestType":"emit_event","responseData":{}}}})
                    }
                    _ => json!({"op":7,"d":{"requestType":ty,"requestId":id,"requestStatus":{"result":false,"code":600,"comment":"No source was found"}}}),
                };
                ws.send(Message::Text(resp.to_string())).unwrap();
            }
        });
        let mut c = ObsClient::connect(port, Some("pw"), Duration::from_secs(2)).unwrap();
        assert_eq!(c.obs_version, "33.0.3");
        assert_eq!(c.ws_version, "5.6.0");
        c.set_program_scene("Jeu").unwrap();
        c.overlay_call("triggerAlert", json!([{ "kind": "raid", "name": "Lorzkr" }])).unwrap();
        // Hors contrat : refusé localement, rien n'est envoyé.
        assert!(c.overlay_call("eval", json!(["alert(1)"])).is_err());
        assert!(c.overlay_call("setState", json!({ "scene": "x" })).is_err());
        match c.set_program_scene("Inconnue") {
            Err(WsError::Request { code, .. }) => assert_eq!(code, 600),
            other => panic!("{other:?}"),
        }
        drop(c);
        server.join().unwrap();
    }
}
