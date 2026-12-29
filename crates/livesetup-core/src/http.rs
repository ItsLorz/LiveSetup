//! Petit client HTTPS bloquant, par WinHTTP (fourni par Windows) : aucune dépendance réseau ajoutée,
//! certificats et proxy gérés par le système. Sert à l'API Twitch ([`crate::twitch`]) et aux mises à
//! jour ([`crate::update`]).
//!
//! Garde-fous : HTTPS obligatoire (sauf 127.0.0.1, pour les tests), aucune redirection suivie avec un
//! jeton, délais courts, taille limitée. [`download`] suit les redirections, sans en-tête, vers les
//! seules adresses acceptées par l'appelant.

use crate::error::{Error, Result};

pub struct Response {
    pub status: u16,
    pub body: String,
    /// En-tête `Location` d'une redirection (jamais suivie ici).
    pub location: Option<String>,
}

/// Avancement d'un téléchargement : (octets reçus, total annoncé ou 0).
pub type Progress<'a> = &'a mut dyn FnMut(usize, usize);

struct Raw {
    status: u16,
    location: Option<String>,
    bytes: Vec<u8>,
}

const MAX_BODY: usize = 512 * 1024;

/// `https://hôte[:port]/chemin` → (sécurisé, hôte, port, chemin).
pub(crate) fn split(url: &str) -> Option<(bool, &str, u16, String)> {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(r) => (true, r),
        None => (false, url.strip_prefix("http://")?),
    };
    let cut = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(cut);
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    let clean = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') && path.chars().all(|c| c.is_ascii_graphic());
    (clean && (secure || host == "127.0.0.1")).then(|| (secure, host, port, if path.starts_with('/') { path.to_string() } else { format!("/{path}") }))
}

/// Encode une valeur de formulaire ou de paramètre d'adresse.
pub fn encode(v: &str) -> String {
    v.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn request(method: &str, url: &str, headers: &[(&str, &str)], form: Option<&[(&str, &str)]>) -> Result<Response> {
    let body = form.map(|f| (FORM, f.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")));
    text(method, url, headers, body)
}

/// Même chose avec un corps JSON.
pub fn request_json(method: &str, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<Response> {
    text(method, url, headers, Some(("application/json", body.to_string())))
}

const FORM: &str = "application/x-www-form-urlencoded";
/// Type de contenu et corps d'une requête.
type Body = Option<(&'static str, String)>;

fn text(method: &str, url: &str, headers: &[(&str, &str)], body: Body) -> Result<Response> {
    let r = send(method, url, headers, body, MAX_BODY, &mut |_, _| {})?;
    Ok(Response { status: r.status, body: String::from_utf8_lossy(&r.bytes).into_owned(), location: r.location })
}

/// Télécharge un fichier en mémoire. Chaque adresse, redirections comprises, doit passer `trusted`.
pub fn download(url: &str, max: usize, trusted: &dyn Fn(&str) -> bool, progress: Progress) -> Result<Vec<u8>> {
    let mut url = url.to_string();
    for _ in 0..5 {
        if !trusted(&url) {
            return Err(Error::Other("adresse de téléchargement refusée".into()));
        }
        let r = send("GET", &url, &[], None, max, progress)?;
        match (r.status, r.location) {
            (200, _) => return Ok(r.bytes),
            (301 | 302 | 303 | 307 | 308, Some(l)) => url = l,
            (code, _) => return Err(Error::Other(format!("téléchargement impossible (code {code})"))),
        }
    }
    Err(Error::Other("téléchargement impossible (trop de redirections)".into()))
}

#[cfg(windows)]
fn send(method: &str, url: &str, headers: &[(&str, &str)], body: Body, max: usize, progress: Progress) -> Result<Raw> {
    use std::ffi::c_void;
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Networking::WinHttp::*;

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY : poignée WinHTTP ouverte ici, fermée une seule fois.
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let net = |what: &str| Error::Other(format!("réseau : {what} ({})", windows::core::Error::from_win32().code()));
    let open = |h: *mut c_void, what: &str| if h.is_null() { Err(net(what)) } else { Ok(Handle(h)) };

    let (secure, host, port, path) = split(url).ok_or_else(|| Error::Other("adresse réseau refusée".into()))?;
    let mut head = String::new();
    for (k, v) in headers {
        // Un retour à la ligne permettrait d'ajouter un autre en-tête.
        if v.chars().chain(k.chars()).any(|c| c.is_control()) {
            return Err(Error::Other("en-tête refusé".into()));
        }
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    if let Some((kind, _)) = &body {
        head.push_str(&format!("Content-Type: {kind}\r\n"));
    }
    let body = body.map(|(_, b)| b).unwrap_or_default();
    let head: Vec<u16> = head.encode_utf16().collect();

    // SAFETY : appels WinHTTP synchrones ; les tampons vivent plus longtemps que les appels, et les
    // poignées sont fermées dans l'ordre inverse de leur ouverture.
    unsafe {
        let session = open(WinHttpOpen(w!("LiveSetup"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0), "session")?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 8000, 8000)?;
        let conn = open(WinHttpConnect(session.0, &HSTRING::from(host), port, 0), "adresse")?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let req = open(WinHttpOpenRequest(conn.0, &HSTRING::from(method), &HSTRING::from(path.as_str()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags), "requête")?;
        WinHttpSetOption(Some(req.0 as *const _), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()))?;
        let data = (!body.is_empty()).then_some(body.as_ptr() as *const c_void);
        WinHttpSendRequest(req.0, (!head.is_empty()).then_some(&head[..]), data, body.len() as u32, body.len() as u32, 0).map_err(|_| net("pas de connexion à Internet, ou service injoignable"))?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(|_| net("pas de réponse"))?;

        let (mut status, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut c_void), &mut len, std::ptr::null_mut())?;
        let header = |what: u32| {
            let mut buf = [0u16; 4096];
            let mut len = std::mem::size_of_val(&buf) as u32;
            WinHttpQueryHeaders(req.0, what, PCWSTR::null(), Some(buf.as_mut_ptr() as *mut c_void), &mut len, std::ptr::null_mut()).ok()?;
            Some(String::from_utf16_lossy(&buf[..(len as usize / 2).min(buf.len())]))
        };
        let location = header(WINHTTP_QUERY_LOCATION);
        let total = if status == 200 { header(WINHTTP_QUERY_CONTENT_LENGTH).and_then(|l| l.parse().ok()).unwrap_or(0) } else { 0 };
        let (mut out, mut buf) = (Vec::new(), [0u8; 16384]);
        loop {
            let mut n = 0u32;
            WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut n).map_err(|_| net("réponse interrompue"))?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max {
                return Err(Error::Other("réseau : réponse trop longue".into()));
            }
            if status == 200 {
                progress(out.len(), total);
            }
        }
        // Coupure en cours de route : WinHTTP peut finir sans erreur.
        if total > 0 && out.len() != total {
            return Err(Error::Other("réseau : réponse interrompue".into()));
        }
        Ok(Raw { status: status as u16, location, bytes: out })
    }
}

#[cfg(not(windows))]
fn send(_: &str, _: &str, _: &[(&str, &str)], _: Body, _: usize, _: Progress) -> Result<Raw> {
    Err(Error::Other("réseau indisponible hors Windows".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_loopback() {
        assert_eq!(split("https://id.twitch.tv/oauth2/token"), Some((true, "id.twitch.tv", 443, "/oauth2/token".into())));
        assert_eq!(split("https://api.twitch.tv?x=1").unwrap().3, "/?x=1");
        assert!(split("http://127.0.0.1:8080/x").is_some());
        for bad in ["http://id.twitch.tv/", "ftp://a.b/", "https://", "https://a@b.c/", "https://a.b/x y", "https://a.b/\r\nX: y"] {
            assert!(split(bad).is_none(), "{bad}");
        }
        assert_eq!(encode("moderator:read:followers a&b"), "moderator%3Aread%3Afollowers%20a%26b");
    }
}
