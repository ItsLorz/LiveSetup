//! WebSocket sortant (`wss://`), par WinHTTP comme [`crate::http`] : aucune dépendance TLS ajoutée.
//! Sert aux alertes de dons ([`crate::tips`]). `ws://` n'est accepté que vers 127.0.0.1 (tests).
//!
//! Appels synchrones : un fil lit, un autre peut écrire ou fermer (WinHTTP l'autorise). Les réponses
//! aux PING du serveur sont envoyées par Windows.

use crate::error::{Error, Result};

const MAX_MESSAGE: usize = 256 * 1024;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY : poignée WinHTTP valide, fermée une seule fois.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }

    /// Fermé dans l'ordre des champs : la connexion WebSocket d'abord, la session en dernier.
    pub struct Socket {
        ws: Handle,
        _conn: Handle,
        _session: Handle,
    }
    // SAFETY : les poignées WinHTTP peuvent servir depuis plusieurs fils ; un seul lit, les écritures
    // sont courtes, et la fermeture attend la fin des emprunts (`&self`).
    unsafe impl Send for Socket {}
    unsafe impl Sync for Socket {}

    fn net(what: &str) -> Error {
        Error::Other(format!("réseau : {what}"))
    }

    impl Socket {
        pub fn connect(url: &str, handshake_ms: i32) -> Result<Socket> {
            let http = match url.strip_prefix("wss://") {
                Some(r) => format!("https://{r}"),
                None => format!("http://{}", url.strip_prefix("ws://").ok_or_else(|| net("adresse refusée"))?),
            };
            let (secure, host, port, path) = crate::http::split(&http).ok_or_else(|| net("adresse refusée"))?;
            let open = |h: *mut c_void, what: &str| if h.is_null() { Err(net(what)) } else { Ok(Handle(h)) };
            // SAFETY : appels synchrones, tampons vivants pendant chaque appel.
            unsafe {
                let session = open(WinHttpOpen(w!("LiveSetup"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "session")?;
                WinHttpSetTimeouts(session.0, 5000, 5000, 8000, handshake_ms)?;
                let conn = open(WinHttpConnect(session.0, &HSTRING::from(host), port, 0), "adresse")?;
                let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
                let req = open(WinHttpOpenRequest(conn.0, w!("GET"), &HSTRING::from(path.as_str()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags), "requête")?;
                WinHttpSetOption(Some(req.0 as *const _), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None)?;
                WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(|_| net("pas de connexion à Internet, ou service injoignable"))?;
                WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| net("pas de réponse"))?;
                // Un service de dons peut rester muet des heures : la lecture attend sans limite. À régler sur
                // la requête, la connexion WebSocket en hérite.
                WinHttpSetOption(Some(req.0 as *const _), WINHTTP_OPTION_RECEIVE_TIMEOUT, Some(&u32::MAX.to_ne_bytes()))?;
                // Refus de WebSocket (jeton refusé, service en panne) : pas de poignée.
                let ws = open(WinHttpWebSocketCompleteUpgrade(req.0, 0), "connexion refusée par le service")?;
                Ok(Socket { ws, _conn: conn, _session: session })
            }
        }

        pub fn send(&self, text: &str) -> Result<()> {
            // SAFETY : tampon valide pendant l'appel synchrone.
            match unsafe { WinHttpWebSocketSend(self.ws.0, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, Some(text.as_bytes())) } {
                0 => Ok(()),
                _ => Err(net("envoi impossible")),
            }
        }

        /// Prochain message texte ; `None` : connexion fermée par l'un des deux côtés.
        pub fn receive(&self) -> Result<Option<String>> {
            let (mut out, mut buf) = (Vec::new(), vec![0u8; 16 * 1024]);
            loop {
                let (mut n, mut kind) = (0u32, WINHTTP_WEB_SOCKET_BUFFER_TYPE::default());
                // SAFETY : tampon de la taille annoncée, vivant pendant l'appel synchrone.
                if unsafe { WinHttpWebSocketReceive(self.ws.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n, &mut kind) } != 0 {
                    return Err(net("connexion interrompue"));
                }
                if kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
                    return Ok(None);
                }
                out.extend_from_slice(&buf[..(n as usize).min(buf.len())]);
                if out.len() > MAX_MESSAGE {
                    return Err(net("message trop long"));
                }
                if kind == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE || kind == WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE {
                    return Ok(Some(String::from_utf8_lossy(&out).into_owned()));
                }
            }
        }

        /// Demande la fermeture : la lecture en cours se termine à la réponse du serveur.
        pub fn shutdown(&self) {
            // SAFETY : 1000 = fermeture normale, sans motif.
            unsafe {
                WinHttpWebSocketShutdown(self.ws.0, 1000, None, 0);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub struct Socket;
    impl Socket {
        pub fn connect(_: &str, _: i32) -> Result<Socket> {
            Err(Error::Other("réseau indisponible hors Windows".into()))
        }
        pub fn send(&self, _: &str) -> Result<()> {
            Ok(())
        }
        pub fn receive(&self) -> Result<Option<String>> {
            Ok(None)
        }
        pub fn shutdown(&self) {}
    }
}

pub use imp::Socket;

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::Duration;
    use tungstenite::Message;

    /// Un long silence (au-delà du délai de la poignée de main) ne coupe pas la connexion, un message
    /// plus gros que le tampon arrive entier, et `shutdown` débloque la lecture depuis un autre fil.
    #[test]
    fn stays_open_in_silence_and_stops_on_demand() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let mut s = tungstenite::accept(l.accept().unwrap().0).unwrap();
            assert_eq!(s.read().unwrap().to_text().unwrap(), "bonjour");
            std::thread::sleep(Duration::from_millis(2500));
            s.send(Message::text("é".repeat(20_000))).unwrap();
            while s.read().is_ok() {}
        });
        let ws = Socket::connect(&format!("ws://127.0.0.1:{port}/x"), 1000).unwrap();
        ws.send("bonjour").unwrap();
        assert_eq!(ws.receive().unwrap().unwrap().chars().count(), 20_000);
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(200));
                ws.shutdown();
            });
            assert!(matches!(ws.receive(), Ok(None) | Err(_)));
        });
        drop(ws);
        server.join().unwrap();
        for bad in ["http://a.b/", "ws://exemple.fr/", "wss://"] {
            assert!(Socket::connect(bad, 1000).is_err(), "{bad}");
        }
    }
}
