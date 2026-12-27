//! Programmes de Windows lancés par LiveSetup : toujours par leur chemin complet.
//!
//! Lancé par son seul nom, `explorer.exe` est d'abord cherché dans le dossier de l'application : un
//! fichier du même nom déposé là (dossier Téléchargements, archive piégée) serait exécuté à sa place.
//! Le dossier de Windows vient de l'API système, jamais d'une variable d'environnement (`SystemRoot`)
//! que le programme qui lance LiveSetup peut changer.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Dossier de Windows (`GetSystemWindowsDirectoryW`).
#[cfg(windows)]
pub fn windows_dir() -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY : appel Win32 documenté ; la taille du tampon est transmise par la tranche.
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return PathBuf::from(r"C:\Windows");
    }
    PathBuf::from(String::from_utf16_lossy(&buf[..n]))
}
#[cfg(not(windows))]
pub fn windows_dir() -> PathBuf {
    PathBuf::from("/")
}

/// Outil de `System32` (ex. `curl.exe`).
pub fn system32(exe: &str) -> PathBuf {
    windows_dir().join("System32").join(exe)
}

fn explorer() -> Command {
    Command::new(windows_dir().join("explorer.exe"))
}

/// Adresse acceptée par [`open_url`] : `https://` avec un nom d'hôte, ou une page des Paramètres de
/// Windows. Ni guillemet, ni espace, ni caractère de contrôle (aucun argument supplémentaire possible).
pub fn is_safe_url(url: &str) -> bool {
    let clean = url.chars().all(|c| c.is_ascii_graphic() && !matches!(c, '"' | '\'' | '<' | '>' | '\\' | '`' | '^' | '|'));
    let host = |r: &str| r.split(['/', '?', '#']).next().is_some_and(|h| h.contains('.') && !h.contains('@') && !h.starts_with('.'));
    clean && (url.strip_prefix("https://").is_some_and(host) || url.strip_prefix("ms-settings:").is_some_and(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')))
}

/// Ouvre une adresse dans le navigateur par défaut de l'utilisateur (jamais dans la fenêtre de
/// LiveSetup). Pas par `explorer.exe` : une adresse qui contient `=` (page d'autorisation de Twitch)
/// lui fait ouvrir le dossier Documents.
pub fn open_url(url: &str) -> io::Result<()> {
    if !is_safe_url(url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "adresse refusée"));
    }
    shell_open(url.as_ref())
}

/// Lance une application installée. Windows affiche sa demande d'autorisation si le programme en veut une
/// (`CreateProcess` échouerait).
pub fn open_app(exe: &Path) -> io::Result<()> {
    if !exe.is_absolute() || !exe.is_file() || !exe.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "programme introuvable"));
    }
    shell_open(exe.as_os_str())
}

/// `ShellExecuteExW` (verbe « open ») sur une adresse contrôlée par [`is_safe_url`] ou un programme
/// contrôlé par [`open_app`].
#[cfg(windows)]
fn shell_open(target: &std::ffi::OsStr) -> io::Result<()> {
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(target);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC : le fil d'exécution peut se terminer juste après l'appel.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY : appels Win32 documentés ; `file` et `info` vivent jusqu'à la fin de l'appel, et COM
    // n'est libéré que si cet appel l'a initialisé.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let r = ShellExecuteExW(&mut info);
        if com {
            CoUninitialize();
        }
        r.map_err(|_| io::Error::other("Windows n'a pas pu l'ouvrir"))
    }
}
#[cfg(not(windows))]
fn shell_open(_: &std::ffi::OsStr) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "disponible sous Windows uniquement"))
}

/// Ouvre un dossier existant dans l'Explorateur. Refuse tout ce qui n'est pas un dossier :
/// l'Explorateur exécuterait un fichier.
pub fn open_folder(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "dossier introuvable"));
    }
    explorer().arg(dir).spawn().map(|_| ())
}

/// Ouvre le dossier d'un fichier avec ce fichier sélectionné.
pub fn show_file(file: &Path) -> io::Result<()> {
    if !file.is_absolute() || !file.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "fichier introuvable"));
    }
    explorer().arg(format!("/select,{}", file.display())).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_and_settings_pages_are_opened() {
        for ok in ["https://discord.gg/p2cSqDW8uQ", "https://streamlabs.com/dashboard#/alertbox", "https://a.b/?x=1&y=2", "ms-settings:apps-volume"] {
            assert!(is_safe_url(ok), "{ok}");
        }
        for bad in [
            "http://exemple.fr",
            "file:///C:/Windows/System32/calc.exe",
            r"C:\Windows\System32\calc.exe",
            "javascript:alert(1)",
            "https://",
            "https://localhost",
            "https://user@evil.example/",
            "https://a.b/ /select,C:",
            "https://a.b/\"x",
            "https://a.b\\c",
            "https://a.b/\n",
            "ms-settings:x/../y",
            "ms-msdt:/id",
            "",
        ] {
            assert!(!is_safe_url(bad), "{bad}");
            assert!(open_url(bad).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn system_tools_are_found_by_full_path() {
        let d = windows_dir();
        assert!(d.is_absolute() && d.join("explorer.exe").is_file(), "{}", d.display());
        assert!(system32("cmd.exe").is_file());
    }

    /// Ouvre vraiment une page (`cargo test -- --ignored real_browser`, adresse dans `LIVESETUP_TEST_URL`).
    #[test]
    #[ignore = "ouvre le navigateur"]
    fn real_browser_opens_an_address_with_parameters() {
        let url = std::env::var("LIVESETUP_TEST_URL").unwrap_or("https://www.twitch.tv/activate?public=true&device-code=TESTTEST".into());
        std::thread::spawn(move || open_url(&url).unwrap()).join().unwrap();
    }

    #[test]
    fn explorer_never_receives_a_program() {
        assert!(open_folder(&system32("cmd.exe")).is_err());
        assert!(open_folder(Path::new(".")).is_err());
        assert!(show_file(Path::new("absent.txt")).is_err());
    }
}
