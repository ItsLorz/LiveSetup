//! Secrets de l'utilisateur (clés de stream Twitch / TikTok, liens de widgets, cibles du
//! multistream), chiffrés avec DPAPI (`CryptProtectData`, portée utilisateur Windows courant).
//!
//! - Jamais dans un preset, un fichier `.livesetup`, config.toml ou un journal.
//! - Le fichier `.dpapi` n'est déchiffrable que par le même compte Windows sur la même machine.
//! - Les sauvegardes d'OBS ([`crate::backup`]) chiffrent de la même façon les fichiers de profil
//!   qui contiennent une clé (`service.json`…).

use crate::error::{Error, IoCtx, Result};
use crate::util;
use std::path::Path;

#[cfg(windows)]
fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if protect {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)?;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(HLOCAL(out.pbData as _));
        Ok(v)
    }
}

#[cfg(not(windows))]
fn dpapi(_: &[u8], _: bool) -> Result<Vec<u8>> {
    Err(Error::Other("DPAPI indisponible hors Windows".into()))
}

/// Chiffre / déchiffre des octets pour le compte Windows courant.
pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
    dpapi(data, true)
}
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
    dpapi(data, false)
}

fn valid_name(name: &str) -> Result<()> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(Error::Other("nom de secret invalide".into()));
    }
    Ok(())
}

pub fn store(dir: &Path, name: &str, value: &str) -> Result<()> {
    valid_name(name)?;
    let enc = dpapi(value.as_bytes(), true)?;
    util::write_atomic(&dir.join(format!("{name}.dpapi")), &enc)
}

pub fn load(dir: &Path, name: &str) -> Result<Option<String>> {
    valid_name(name)?;
    let p = dir.join(format!("{name}.dpapi"));
    match std::fs::read(&p) {
        Ok(b) => Ok(Some(String::from_utf8(dpapi(&b, false)?).map_err(|_| Error::Other("secret corrompu".into()))?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).ctx(p),
    }
}

pub fn remove(dir: &Path, name: &str) -> Result<()> {
    valid_name(name)?;
    let p = dir.join(format!("{name}.dpapi"));
    match std::fs::remove_file(&p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).ctx(p),
        _ => Ok(()),
    }
}

/// URL de widget tiers (StreamElements, Streamlabs…) pour `chat` ou `alerts`. Ces URL
/// contiennent un jeton d'accès : elles ne vont **jamais** dans config.toml ni dans un preset,
/// seulement ici (DPAPI) puis dans la source navigateur de la collection OBS générée.
pub fn widget_name(element: &str) -> Option<&'static str> {
    match element {
        "chat" => Some("widget-chat"),
        "alerts" => Some("widget-alerts"),
        _ => None,
    }
}

pub fn dir(app: &crate::paths::AppPaths) -> std::path::PathBuf {
    app.state_dir.join("secrets")
}

/// élément (`chat`, `alerts`) → URL de widget tiers enregistrée. Une URL illisible
/// (autre compte Windows, fichier corrompu) est simplement ignorée : repli sur l'overlay local.
pub fn widget_urls(app: &crate::paths::AppPaths) -> std::collections::BTreeMap<String, String> {
    ["chat", "alerts"]
        .into_iter()
        .filter_map(|el| {
            let url = load(&dir(app), widget_name(el)?).ok().flatten()?;
            validate_widget_url(&url).ok()?;
            Some((el.to_string(), url.trim().to_string()))
        })
        .collect()
}

pub fn validate_widget_url(url: &str) -> Result<()> {
    let u = url.trim();
    let host = u.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
    if u.len() > 2048 || !public_host(host) || u.chars().any(|c| c.is_whitespace() || c.is_control() || "\"<>\\^`{}|".contains(c)) {
        return Err(Error::Config("Lien invalide : colle l'adresse https:// complète donnée par StreamElements, Streamlabs, etc.".into()));
    }
    Ok(())
}

/// Nom de domaine public : `a.b.tld`, sans identifiants (`user@`), sans port, ni adresse IP, ni nom
/// local. Un navigateur lit `https://streamlabs.com@pirate.tld` comme `pirate.tld`.
fn public_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| (1..=63).contains(&l.len()) && !l.starts_with('-') && !l.ends_with('-') && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let tld = labels.last().copied().unwrap_or_default();
    host.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(label_ok)
        && tld.len() >= 2
        && tld.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && !["localhost", "local", "lan", "internal", "home"].contains(&tld.to_ascii_lowercase().as_str())
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn widget_urls_must_be_public_https() {
        for ok in ["https://streamelements.com/overlay/abc/def-123", " https://streamlabs.com/alert-box/v3/ABC?x=1&y=%20 ", "https://a-b.example.co.uk/w#k"] {
            assert!(super::validate_widget_url(ok).is_ok(), "{ok}");
        }
        for bad in [
            "http://streamelements.com/x", "https://", "https://localhost/x", "https://127.0.0.1/x", "https://[::1]/x", "https://pc.local/x",
            "https://streamlabs.com@pirate.example/x", "https://streamlabs.com:8443/x", "https://streamlabs.com\\@pirate.example/", "https://a..com/", "https://-a.com/",
            "https://a.com/x y", "https://a.com/\"><script>", "javascript:alert(1)", "file:///C:/x",
        ] {
            assert!(super::validate_widget_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn dpapi_roundtrip_and_ciphertext_differs() {
        let d = std::env::temp_dir().join(format!("ls-sec-{}", crate::util::short_id()));
        super::store(&d, "stream", "live_abc123").unwrap();
        let raw = std::fs::read(d.join("stream.dpapi")).unwrap();
        assert!(!raw.windows(11).any(|w| w == b"live_abc123"), "jamais en clair sur disque");
        assert_eq!(super::load(&d, "stream").unwrap().as_deref(), Some("live_abc123"));
        assert!(super::store(&d, "../evil", "x").is_err());
        std::fs::remove_dir_all(d).unwrap();
    }
}
