//! Mise à jour de LiveSetup depuis les Releases GitHub, à la demande (bouton du pied de page).
//!
//! - Dernière version : redirection de `/releases/latest` vers `/releases/tag/vX.Y.Z` (✅ GitHub).
//! - L'installateur n'est gardé que si son empreinte SHA-256 est celle de `SHA256SUMS.txt`, publié
//!   dans la même Release. Une version plus ancienne n'est jamais installée.
//! - L'installateur est lancé en mode mise à jour (`/P /UPDATE /R`, voir installer.nsi) : même
//!   dossier, réglages gardés, LiveSetup rouvert à la fin.

use crate::error::{Error, Result};
use crate::paths::AppPaths;
use crate::{http, util};
use std::path::{Path, PathBuf};

const REPO: &str = "https://github.com/ItsLorz/LiveSetup";
const SETUP: &str = "LiveSetup-Setup.exe";
const MAX_SETUP: usize = 80 * 1024 * 1024;
/// Options de l'installateur : barre de progression seule, mise à jour, puis réouverture.
pub const SETUP_ARGS: [&str; 3] = ["/P", "/UPDATE", "/R"];

pub type Version = (u32, u32, u32);

/// `v1.2.3` ou `1.2.3`, rien d'autre : une version d'essai (`-beta`) n'est jamais proposée.
pub fn parse(v: &str) -> Option<Version> {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|p| if p.len() <= 6 && p.bytes().all(|b| b.is_ascii_digit()) { p.parse::<u32>().ok() } else { None });
    let out = (it.next()??, it.next()??, it.next()??);
    it.next().is_none().then_some(out)
}

pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Adresse du dépôt. Version de développement seulement : faux serveur local pour les essais.
fn repo() -> String {
    #[cfg(debug_assertions)]
    if let Some(u) = std::env::var("LIVESETUP_TEST_REPO").ok().filter(|u| u.starts_with("http://127.0.0.1:")) {
        return u;
    }
    REPO.into()
}

pub fn latest() -> Result<Version> {
    latest_from(&repo())
}
fn latest_from(repo: &str) -> Result<Version> {
    let r = http::request("GET", &format!("{repo}/releases/latest"), &[], None)?;
    let tag = r.location.as_deref().and_then(|l| l.rsplit_once("/releases/tag/")).and_then(|(_, t)| parse(t));
    tag.filter(|_| r.status == 302).ok_or_else(|| Error::Other(format!("GitHub ne donne pas la dernière version (code {}). Réessaie plus tard.", r.status)))
}

/// Seules adresses d'où un fichier peut venir : GitHub et son hébergement de fichiers.
fn trusted(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?']).next()).unwrap_or_default();
    host == "github.com" || host.ends_with(".githubusercontent.com") || (cfg!(any(test, debug_assertions)) && url.starts_with("http://127.0.0.1:"))
}

fn dir(app: &AppPaths) -> PathBuf {
    app.state_dir.join("update")
}

/// Installateur d'une mise à jour précédente : plus utile une fois LiveSetup rouvert.
pub fn clean(app: &AppPaths) {
    let _ = util::remove_dir_all_if_exists(&dir(app));
}

/// Télécharge et vérifie l'installateur. `progress` reçoit (octets reçus, total ou 0).
pub fn download(app: &AppPaths, v: Version, progress: &mut dyn FnMut(usize, usize)) -> Result<PathBuf> {
    download_from(&repo(), app, v, progress)
}
fn download_from(repo: &str, app: &AppPaths, v: Version, progress: &mut dyn FnMut(usize, usize)) -> Result<PathBuf> {
    let base = format!("{repo}/releases/download/v{}", show(v));
    let sums = http::download(&format!("{base}/SHA256SUMS.txt"), 64 * 1024, &trusted, &mut |_, _| {})?;
    let sums = String::from_utf8_lossy(&sums);
    let want = sums
        .lines()
        .filter_map(|l| l.trim().split_once(char::is_whitespace))
        .find(|(_, n)| n.trim().trim_start_matches('*') == SETUP)
        .map(|(h, _)| h.to_ascii_lowercase())
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| Error::Other("L'empreinte de la nouvelle version est introuvable : rien n'a été installé.".into()))?;
    let bytes = http::download(&format!("{base}/{SETUP}"), MAX_SETUP, &trusted, progress)?;
    if util::sha256_hex(&bytes) != want {
        return Err(Error::Other("Le fichier reçu n'est pas celui publié (empreinte différente) : rien n'a été installé. Réessaie.".into()));
    }
    clean(app);
    let p = dir(app).join(SETUP);
    util::write_atomic(&p, &bytes)?;
    Ok(p)
}

/// LiveSetup installé (et non la version portable en .zip) : le désinstallateur est à côté.
pub fn installed(exe_dir: &Path) -> bool {
    exe_dir.join("uninstall.exe").is_file()
}

/// Page de la Release, pour la version portable.
pub fn page() -> String {
    format!("{REPO}/releases/latest")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// Faux GitHub : `/latest` redirige vers `tag`, les fichiers passent par une redirection.
    fn fake(tag: &'static str, setup: &'static [u8], sums: String) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
        let b = base.clone();
        std::thread::spawn(move || {
            for mut s in l.incoming().flatten() {
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split(' ').nth(1).unwrap_or_default().to_string();
                let (code, loc, body): (u16, String, Vec<u8>) = match path.as_str() {
                    "/releases/latest" => (302, format!("{b}/releases/tag/{tag}"), vec![]),
                    "/releases/download/v1.2.0/SHA256SUMS.txt" => (302, format!("{b}/f/sums"), vec![]),
                    "/releases/download/v1.2.0/LiveSetup-Setup.exe" => (302, format!("{b}/f/setup"), vec![]),
                    "/releases/download/v6.6.6/SHA256SUMS.txt" => (302, "https://pirate.example/x".into(), vec![]),
                    "/f/sums" => (200, String::new(), sums.clone().into_bytes()),
                    "/f/setup" => (200, String::new(), setup.to_vec()),
                    _ => (404, String::new(), b"absent".to_vec()),
                };
                let loc = if loc.is_empty() { loc } else { format!("Location: {loc}\r\n") };
                let _ = write!(s, "HTTP/1.1 {code} X\r\n{loc}Content-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(&body);
            }
        });
        base
    }
    fn tmp() -> AppPaths {
        let a = AppPaths::at(&std::env::temp_dir().join(format!("ls-up-{}", util::short_id())));
        a.ensure().unwrap();
        a
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(parse("v1.0.10") > parse("1.0.9") && parse("v2.0.0") > parse("v1.99.99"));
        assert_eq!(parse(env!("CARGO_PKG_VERSION")).map(show).as_deref(), Some(env!("CARGO_PKG_VERSION")));
        for bad in ["", "v1.0", "v1.0.0.0", "v1.0.0-beta", "v1.a.0", "latest", "v1.0.+1"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn only_a_file_with_the_published_hash_is_kept() {
        let setup: &[u8] = b"MZ faux installateur";
        let app = tmp();
        let good = fake("v1.2.0", setup, format!("{}  LiveSetup-v1.2.0-windows-x64.zip\n{}  LiveSetup-Setup.exe\n", "0".repeat(64), util::sha256_hex(setup).to_uppercase()));
        assert_eq!(latest_from(&good).unwrap(), (1, 2, 0));
        let mut seen = (0, 0);
        let p = download_from(&good, &app, (1, 2, 0), &mut |n, t| seen = (n, t)).unwrap();
        assert_eq!((std::fs::read(&p).unwrap().as_slice(), seen), (setup, (setup.len(), setup.len())));
        clean(&app);
        assert!(!p.exists());

        let bad = fake("v1.2.0", setup, format!("{}  LiveSetup-Setup.exe\n", "a".repeat(64)));
        assert!(download_from(&bad, &app, (1, 2, 0), &mut |_, _| {}).unwrap_err().to_string().contains("empreinte"));
        let none = fake("pas-une-version", setup, "rien".into());
        assert!(latest_from(&none).is_err());
        assert!(download_from(&none, &app, (1, 2, 0), &mut |_, _| {}).is_err());
        assert!(download_from(&none, &app, (6, 6, 6), &mut |_, _| {}).unwrap_err().to_string().contains("refusée"), "redirection hors de GitHub");
        assert!(!p.exists(), "aucun fichier gardé après un échec");
        assert!(!trusted("https://github.com.pirate.example/x") && !trusted("https://github.com@pirate.example/x") && !trusted("http://github.com/x"));
        assert!(trusted("https://release-assets.githubusercontent.com/x?y"));
    }

    /// Vrai GitHub : version et liste des empreintes (`cargo test -- --ignored real_github`).
    #[test]
    #[ignore = "Internet"]
    fn real_github_gives_the_latest_release() {
        let v = latest_from(REPO).unwrap();
        let sums = http::download(&format!("{REPO}/releases/download/v{}/SHA256SUMS.txt", show(v)), 64 * 1024, &trusted, &mut |_, _| {}).unwrap();
        assert!(String::from_utf8(sums).unwrap().contains(SETUP));
        println!("dernière version : {}", show(v));
    }
}
