//! Réseau minimal, synchrone, sans dépendance : test de connexion aux serveurs d'ingestion,
//! ports locaux, et un GET HTTP/1.1 pour l'API de MediaMTX (127.0.0.1 uniquement).

use serde::Serialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ConnTest {
    pub host: String,
    pub port: u16,
    /// Latence TCP médiane (ms) sur 3 connexions.
    pub latency_ms: Option<u32>,
    /// Le serveur a répondu à la poignée de main RTMP (C0/C1 → S0 version 3). `None` : non
    /// testé (rtmps:// chiffré, srt:// en UDP).
    pub rtmp_handshake: Option<bool>,
    pub error: Option<String>,
}

/// Hôte et port d'une URL d'ingestion (`rtmp` 1935, `rtmps` 443, `srt` : port obligatoire).
pub fn host_port(url: &str) -> Option<(String, u16, &'static str)> {
    let (scheme, rest, def) = if let Some(r) = url.trim().strip_prefix("rtmps://") {
        ("rtmps", r, Some(443))
    } else if let Some(r) = url.trim().strip_prefix("rtmp://") {
        ("rtmp", r, Some(1935))
    } else {
        let r = url.trim().strip_prefix("srt://")?;
        ("srt", r, None)
    };
    let auth = rest.split(['/', '?', '#']).next()?;
    let (host, port) = match auth.rsplit_once(':') {
        Some((h, p)) if !h.contains(']') || h.ends_with(']') => (h.trim_matches(['[', ']']).to_string(), p.parse().ok()?),
        _ => (auth.to_string(), def?),
    };
    if host.is_empty() {
        return None;
    }
    Some((host, port, scheme))
}

fn resolve(host: &str, port: u16) -> Result<SocketAddr, String> {
    (host, port).to_socket_addrs().map_err(|e| format!("DNS : {e}"))?.next().ok_or_else(|| "DNS : aucune adresse".into())
}

/// Teste la joignabilité d'un serveur d'ingestion **sans publier** (aucune clé envoyée).
pub fn test_ingest(url: &str) -> ConnTest {
    let Some((host, port, scheme)) = host_port(url) else {
        return ConnTest { host: String::new(), port: 0, latency_ms: None, rtmp_handshake: None, error: Some("URL illisible".into()) };
    };
    let mut t = ConnTest { host: host.clone(), port, latency_ms: None, rtmp_handshake: None, error: None };
    if scheme == "srt" {
        t.error = Some("SRT (UDP) : non testable sans publier ; test au démarrage du relais".into());
        return t;
    }
    let addr = match resolve(&host, port) {
        Ok(a) => a,
        Err(e) => {
            t.error = Some(e);
            return t;
        }
    };
    let mut samples = Vec::new();
    for _ in 0..3 {
        let t0 = Instant::now();
        match TcpStream::connect_timeout(&addr, Duration::from_secs(4)) {
            Ok(s) => {
                samples.push(t0.elapsed().as_millis() as u32);
                if scheme == "rtmp" && t.rtmp_handshake.is_none() {
                    t.rtmp_handshake = Some(rtmp_handshake(s));
                }
            }
            Err(e) => t.error = Some(format!("connexion : {e}")),
        }
    }
    samples.sort_unstable();
    t.latency_ms = samples.get(samples.len() / 2).copied();
    if t.latency_ms.is_some() {
        t.error = None;
    }
    t
}

/// RTMP : C0 (version 3) + C1 (1536 octets) → le serveur doit renvoyer S0 = 3.
fn rtmp_handshake(mut s: TcpStream) -> bool {
    s.set_read_timeout(Some(Duration::from_secs(4))).ok();
    s.set_write_timeout(Some(Duration::from_secs(4))).ok();
    let mut c = vec![0u8; 1537];
    c[0] = 3;
    if s.write_all(&c).is_err() {
        return false;
    }
    let mut s0 = [0u8; 1];
    s.read_exact(&mut s0).is_ok() && s0[0] == 3
}

/// Un port local est-il libre (127.0.0.1) ?
pub fn port_free(port: u16) -> bool {
    TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))).is_ok()
}

/// GET http://127.0.0.1:<port><path> → corps (réponse 200 uniquement).
/// `auth` : (utilisateur, mot de passe), envoyés en authentification HTTP « Basic ».
pub fn http_get_local(port: u16, path: &str, auth: Option<(&str, &str)>) -> Result<String, String> {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(800)).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok();
    let auth = auth.map(|(u, p)| format!("Authorization: Basic {}\r\n", livesetup_core::util::base64(format!("{u}:{p}").as_bytes()))).unwrap_or_default();
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n{auth}\r\n");
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) if buf.len() + n <= 4 * 1024 * 1024 => buf.extend_from_slice(&chunk[..n]),
            Ok(_) => return Err("réponse trop grande".into()),
            // Fermeture brutale après envoi complet : garder ce qui a été reçu.
            Err(_) if !buf.is_empty() => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n").ok_or("réponse HTTP invalide")?;
    if !head.starts_with("HTTP/1.1 200") && !head.starts_with("HTTP/1.0 200") {
        return Err(head.lines().next().unwrap_or("HTTP ?").to_string());
    }
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        return Ok(dechunk(body));
    }
    Ok(body.to_string())
}

fn dechunk(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some((size, after)) = rest.split_once("\r\n") {
        let n = usize::from_str_radix(size.trim(), 16).unwrap_or(0);
        if n == 0 || after.len() < n {
            break;
        }
        out.push_str(&after[..n]);
        rest = after[n..].trim_start_matches("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hosts_and_ports() {
        assert_eq!(host_port("rtmp://live.twitch.tv/app"), Some(("live.twitch.tv".into(), 1935, "rtmp")));
        assert_eq!(host_port("rtmps://a.b:443/app"), Some(("a.b".into(), 443, "rtmps")));
        assert_eq!(host_port("rtmps://a.b/app"), Some(("a.b".into(), 443, "rtmps")));
        assert_eq!(host_port("srt://h:9000?x=1"), Some(("h".into(), 9000, "srt")));
        assert_eq!(host_port("srt://h"), None);
        assert_eq!(host_port("http://h"), None);
    }

    #[test]
    fn handshake_against_fake_rtmp_server_and_dead_port() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming().take(3) {
                let mut s = s.unwrap();
                let mut c = vec![0u8; 1537];
                if s.read_exact(&mut c).is_ok() {
                    let _ = s.write_all(&[3u8]);
                }
            }
        });
        let t = test_ingest(&format!("rtmp://127.0.0.1:{port}/app"));
        assert_eq!(t.rtmp_handshake, Some(true), "{t:?}");
        assert!(t.latency_ms.is_some() && t.error.is_none());
        // Port fermé : erreur explicite, pas de latence.
        let dead = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let t = test_ingest(&format!("rtmp://127.0.0.1:{dead}/app"));
        assert!(t.latency_ms.is_none() && t.error.is_some());
        let busy = TcpListener::bind("127.0.0.1:0").unwrap();
        assert!(!port_free(busy.local_addr().unwrap().port()));
    }

    #[test]
    fn http_get_handles_plain_and_chunked() {
        for (resp, want) in [
            ("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}", "{}"),
            ("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n{\"a\"\r\n3\r\n:1}\r\n0\r\n\r\n", "{\"a\":1}"),
        ] {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let port = l.local_addr().unwrap().port();
            let r = resp.to_string();
            let server = std::thread::spawn(move || {
                let (mut s, _) = l.accept().unwrap();
                let mut req = Vec::new();
                let mut b = [0u8; 512];
                while !req.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut b) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => req.extend_from_slice(&b[..n]),
                    }
                }
                s.write_all(r.as_bytes()).unwrap();
                String::from_utf8(req).unwrap()
            });
            assert_eq!(http_get_local(port, "/v3/paths/list", Some(("u", "p"))).unwrap(), want);
            assert!(server.join().unwrap().contains("\r\nAuthorization: Basic dTpw\r\n"), "API du relais : mot de passe envoyé");
        }
    }
}
