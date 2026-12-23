//! Utilitaires : écriture atomique, copie avec empreinte SHA-256, horodatage sans dépendance.

use crate::error::{IoCtx, Result};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Verrous passagers de Windows (antivirus, indexation, OBS qui finit d'écrire) : accès refusé (5),
/// violation de partage (32), violation de verrou (33).
fn is_transient(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Rejoue une opération disque tant que l'échec est un verrou passager (≈ 1,3 s au total).
pub fn retry_io<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for wait_ms in [20u64, 50, 100, 200, 400, 500] {
        match f() {
            Err(e) if is_transient(&e) => std::thread::sleep(std::time::Duration::from_millis(wait_ms)),
            r => return r,
        }
    }
    f()
}

/// Renommage avec reprise sur verrou passager.
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    retry_io(|| fs::rename(from, to))
}

/// Texte d'un fichier d'OBS pour la **détection** : un octet non UTF-8 (fichier ancien, édité à la
/// main) ne fait pas ignorer tout le fichier. Ne jamais réécrire un fichier à partir de ce texte.
pub fn read_text_lossy(path: &Path) -> std::io::Result<String> {
    retry_io(|| fs::read(path)).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Écrit `bytes` dans `path` de façon atomique : fichier temporaire dans le **même dossier**
/// (même volume ⇒ rename atomique), `fsync`, puis `rename` (MoveFileExW REPLACE_EXISTING
/// sous Windows). Un crash laisse soit l'ancien fichier, soit le nouveau — jamais un mélange.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir).ctx(dir)?;
    let tmp = dir.join(format!(
        ".{}.ls-tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        short_id()
    ));
    let written = (|| -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp); // disque plein : pas de fichier temporaire oublié
        return Err(e).ctx(&tmp);
    }
    if let Err(e) = rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e).ctx(path);
    }
    Ok(())
}

/// Remplace le **dossier** `dest` par un dossier contenant exactement `files` (nom → contenu).
pub fn write_dir_atomic(dest: &Path, files: &[(String, String)]) -> Result<()> {
    write_dir_atomic_with(dest, files, &[], &[])
}

/// Comme [`write_dir_atomic`], avec des fichiers binaires en plus (images de masque) ; ceux de `keep`
/// déjà présents dans `dest` sont recopiés tels quels.
pub fn write_dir_atomic_with(dest: &Path, files: &[(String, String)], binaries: &[(String, Vec<u8>)], keep: &[&str]) -> Result<()> {
    replace_dir(dest, |staging| {
        for name in keep.iter().filter(|n| dest.join(n).is_file()) {
            copy_hashed(&dest.join(name), &staging.join(name))?;
        }
        write_flat(staging, files)?;
        write_flat(staging, binaries)
    })
}

/// Idem, mais les fichiers de `dest` absents de `files` sont **conservés** octet pour octet, sans
/// être lus ni interprétés : dans un profil OBS, ce sont `service.json` (service et clé de stream)
/// et les réglages d'encodeur, qui appartiennent à l'utilisateur.
pub fn write_dir_atomic_keep(dest: &Path, files: &[(String, String)]) -> Result<()> {
    replace_dir(dest, |staging| {
        for rel in walk_files(dest)? {
            let name = rel_to_slash(&rel);
            if !files.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name)) {
                copy_hashed(&dest.join(&rel), &staging.join(&rel))?;
            }
        }
        write_flat(staging, files)
    })
}

fn write_flat<B: AsRef<[u8]>>(dir: &Path, files: &[(String, B)]) -> Result<()> {
    for (name, content) in files {
        if name.contains("..") || name.contains(['/', '\\', ':']) {
            return Err(crate::Error::Other(format!("nom de fichier refusé : {name}")));
        }
        write_atomic(&dir.join(name), content.as_ref())?;
    }
    Ok(())
}

/// Échange atomique d'un dossier : `build` remplit un dossier voisin, puis deux renames. Si le
/// second échoue, l'ancien dossier est remis en place. Une fois l'échange fait, l'opération a
/// réussi : un reste impossible à supprimer est laissé à [`sweep_leftovers`].
pub fn replace_dir(dest: &Path, build: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let parent = dest.parent().ok_or_else(|| crate::Error::Other(format!("{} sans parent", dest.display())))?;
    fs::create_dir_all(parent).ctx(parent)?;
    let leaf = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let staging = parent.join(format!(".ls-staging-{leaf}-{}", short_id()));
    fs::create_dir_all(&staging).ctx(&staging)?;
    if let Err(e) = build(&staging) {
        let _ = remove_dir_all_if_exists(&staging);
        return Err(e);
    }
    let old = parent.join(format!(".ls-old-{leaf}-{}", short_id()));
    if dest.exists() {
        if let Err(e) = rename(dest, &old) {
            let _ = remove_dir_all_if_exists(&staging);
            return Err(e).ctx(dest);
        }
    }
    if let Err(e) = rename(&staging, dest) {
        if old.exists() {
            let _ = rename(&old, dest);
        }
        let _ = remove_dir_all_if_exists(&staging);
        return Err(e).ctx(dest);
    }
    discard(&old);
    Ok(())
}

/// Supprime sans jamais échouer. Le nom passe d'abord à `.ls-trash-…` : même si la suppression est
/// bloquée, le reste ne peut plus être pris pour une version à restaurer.
pub fn discard(p: &Path) {
    if !p.exists() {
        return;
    }
    let trash = p.with_file_name(format!(".ls-trash-{}", short_id()));
    let p = if rename(p, &trash).is_ok() { trash.as_path() } else { p };
    let _ = if p.is_dir() { retry_io(|| fs::remove_dir_all(p)) } else { retry_io(|| fs::remove_file(p)) };
}

/// Répare et nettoie les restes d'une écriture interrompue dans `dir` (OBS affiche tout dossier de
/// `profiles\` comme un profil, y compris ces restes) :
/// - `.ls-old-<nom>-<id>` : si `<nom>` a disparu (arrêt entre les deux renames), il est **remis en
///   place** ; sinon c'est l'ancienne version d'un échange réussi, supprimée ;
/// - `.ls-staging-…`, `.ls-restore-…`, `.ls-trash-…` : jamais actifs, supprimés ;
/// - `….ls-tmp-<id>` de plus de 10 minutes : supprimé.
///
/// À n'appeler que sans restauration en attente (voir [`crate::backup`]).
pub fn sweep_leftovers(dir: &Path) -> Vec<String> {
    let mut repaired = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if let Some(rest) = name.strip_prefix(".ls-old-") {
            let Some((leaf, _)) = rest.rsplit_once('-').filter(|(l, _)| !l.is_empty()) else { continue };
            let target = dir.join(leaf);
            if target.exists() {
                discard(&p);
            } else if rename(&p, &target).is_ok() {
                repaired.push(format!("{} remis en place", target.display()));
            }
        } else if [".ls-staging-", ".ls-restore-", ".ls-trash-"].iter().any(|t| name.starts_with(t)) {
            discard(&p);
        } else if name.starts_with('.') && name.contains(".ls-tmp-") {
            let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a.as_secs() > 600) {
                let _ = fs::remove_file(&p);
            }
        }
    }
    repaired
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Copie un fichier en calculant son SHA-256 au passage (une seule lecture).
pub fn copy_hashed(src: &Path, dst: &Path) -> Result<(u64, String)> {
    let mut input = retry_io(|| fs::File::open(src)).ctx(src)?;
    if let Some(p) = dst.parent() {
        fs::create_dir_all(p).ctx(p)?;
    }
    let mut out = retry_io(|| fs::File::create(dst)).ctx(dst)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = input.read(&mut buf).ctx(src)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).ctx(dst)?;
        total += n as u64;
    }
    out.sync_all().ctx(dst)?;
    Ok((total, hex(&hasher.finalize())))
}

pub fn hash_file(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path).ctx(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ctx(path)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Liste récursive des fichiers d'un dossier (chemins relatifs, séparateur `/`), triée.
pub fn walk_files(root: &Path) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    fn rec(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        for entry in fs::read_dir(dir).ctx(dir)? {
            let entry = entry.ctx(dir)?;
            let p = entry.path();
            let ft = entry.file_type().ctx(&p)?;
            if ft.is_dir() {
                rec(root, &p, out)?;
            } else if ft.is_file() {
                out.push(p.strip_prefix(root).unwrap().to_path_buf());
            }
            // Les liens symboliques/jonctions sont volontairement ignorés.
        }
        Ok(())
    }
    if root.is_dir() {
        rec(root, root, &mut out)?;
    }
    out.sort();
    Ok(out)
}

pub fn rel_to_slash(p: &Path) -> String {
    p.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

pub fn remove_dir_all_if_exists(p: &Path) -> Result<()> {
    if p.exists() {
        retry_io(|| fs::remove_dir_all(p)).ctx(p)?;
    }
    Ok(())
}

/// 128 bits pseudo-aléatoires (SipHash à clés aléatoires d'OS via `RandomState`, compteur,
/// horloge). Suffisant pour des identifiants uniques (UUID de sources OBS, noms temporaires) ;
/// **pas** destiné à de la cryptographie. Évite la dépendance `uuid`/`getrandom` récente.
fn random_u128() -> u128 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let s = RandomState::new();
    let mut h1 = s.build_hasher();
    h1.write_u64(n);
    h1.write_u128(t);
    let a = h1.finish();
    let mut h2 = s.build_hasher();
    h2.write_u64(a);
    h2.write_u64(n.rotate_left(17) ^ 0x9E37_79B9_7F4A_7C15);
    let b = h2.finish();
    ((a as u128) << 64) | b as u128
}

/// UUID v4 au format OBS (`8-4-4-4-12`, minuscules).
pub fn uuid_v4() -> String {
    let mut v = random_u128().to_be_bytes();
    v[6] = (v[6] & 0x0f) | 0x40; // version 4
    v[8] = (v[8] & 0x3f) | 0x80; // variante RFC 4122
    let h = hex(&v);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn short_id() -> String {
    hex(&random_u128().to_be_bytes())[..8].to_string()
}

/// Octets aléatoires cryptographiques (BCryptGenRandom, RNG système Windows).
pub fn secure_random(buf: &mut [u8]) {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
        if unsafe { BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok() {
            return;
        }
    }
    for chunk in buf.chunks_mut(16) {
        let r = random_u128().to_be_bytes();
        chunk.copy_from_slice(&r[..chunk.len()]);
    }
}

pub fn base64(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Port local libre, aussi bien pour un serveur limité à ce PC que pour un serveur qui écoute partout.
pub fn port_free(port: u16) -> bool {
    ["127.0.0.1", "0.0.0.0"].iter().all(|h| std::net::TcpListener::bind((*h, port)).is_ok())
}

/// Mot de passe alphanumérique (serveur obs-websocket local, API du relais).
pub fn random_password(len: usize) -> String {
    const ALPHA: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789";
    let mut buf = vec![0u8; len];
    secure_random(&mut buf);
    buf.iter().map(|b| ALPHA[*b as usize % ALPHA.len()] as char).collect()
}

/// Translittère en ASCII (`Compétitif` → `Competitif`).
///
/// Indispensable pour les noms passés à OBS en ligne de commande : OBS lit `argv` dans la
/// page de code ANSI, un `é` y devient illisible et `--profile` / `--collection` ne
/// correspondent plus à rien — OBS retombe alors silencieusement sur le profil précédent.
/// Constaté sur OBS 33.0.3 (journal : `--profile LiveSetup - FPS Comp�titif`).
pub fn ascii_fold(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        let rep = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => "a",
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => "A",
            'æ' => "ae",
            'Æ' => "AE",
            'ç' => "c",
            'Ç' => "C",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'È' | 'É' | 'Ê' | 'Ë' => "E",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'Ì' | 'Í' | 'Î' | 'Ï' => "I",
            'ñ' => "n",
            'Ñ' => "N",
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => "o",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' => "O",
            'œ' => "oe",
            'Œ' => "OE",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'Ù' | 'Ú' | 'Û' | 'Ü' => "U",
            'ý' | 'ÿ' => "y",
            'Ý' => "Y",
            'ß' => "ss",
            '’' | '‘' => "'",
            '–' | '—' => "-",
            c if c.is_ascii() && !c.is_ascii_control() => {
                o.push(c);
                continue;
            }
            _ => "",
        };
        o.push_str(rep);
    }
    o
}

pub fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// (année, mois, jour, h, m, s) UTC — algorithme « days from civil » de H. Hinnant.
pub fn utc_parts(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, (rem / 3600) as u32, ((rem % 3600) / 60) as u32, (rem % 60) as u32)
}

/// `20261221-143005Z` — triable lexicographiquement, valide comme nom de dossier.
pub fn utc_stamp(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(secs);
    format!("{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}Z")
}

pub fn utc_iso(secs: u64) -> String {
    let (y, mo, d, h, mi, s) = utc_parts(secs);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// Nom de dossier/fichier sûr (ASCII), utilisé pour ProfileDir et SceneCollectionFile.
pub fn sanitize_file_name(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    while out.contains("__") {
        out = out.replace("__", "_");
    }
    out.trim_matches('_').to_string()
}

/// `C:\a\b` → `C:/a/b` : OBS stocke les chemins de fichiers locaux avec des `/`.
pub fn to_obs_path(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(utc_iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc_iso(1_798_000_000), "2026-12-23T04:26:40Z");
        assert_eq!(utc_stamp(951_782_400), "20000229-000000Z"); // année bissextile
    }

    #[test]
    fn uuids_are_v4_and_unique() {
        let ids: std::collections::HashSet<String> = (0..10_000).map(|_| uuid_v4()).collect();
        assert_eq!(ids.len(), 10_000);
        let u = ids.iter().next().unwrap();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!(matches!(&u[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn sanitize() {
        assert_eq!(sanitize_file_name("LiveSetup - FPS Compétitif"), "LiveSetup_-_FPS_Comp_titif");
        assert_eq!(sanitize_file_name("fps-competitif"), "fps-competitif");
    }

    #[test]
    fn ascii_fold_keeps_names_readable_for_obs_argv() {
        assert_eq!(ascii_fold("LiveSetup - FPS Compétitif"), "LiveSetup - FPS Competitif");
        assert_eq!(ascii_fold("Let's Play — Œuvre à 100 %"), "Let's Play - OEuvre a 100 %");
        assert!(ascii_fold("Ça 🎮 marche").is_ascii());
    }

    #[test]
    fn passwords_are_random_and_alphanumeric() {
        let a = random_password(24);
        assert_eq!(a.len(), 24);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(a, random_password(24));
    }

    #[test]
    fn keep_variant_preserves_unmanaged_files() {
        let d = std::env::temp_dir().join(format!("ls-util-{}", short_id()));
        let prof = d.join("LiveSetup_x");
        fs::create_dir_all(prof.join("sub")).unwrap();
        fs::write(prof.join("basic.ini"), "vieux").unwrap();
        fs::write(prof.join("service.json"), [0u8, 159, 146, 150]).unwrap(); // octets quelconques
        fs::write(prof.join("sub/x.bin"), "x").unwrap();
        write_dir_atomic_keep(&prof, &[("basic.ini".into(), "neuf".into())]).unwrap();
        assert_eq!(fs::read_to_string(prof.join("basic.ini")).unwrap(), "neuf");
        assert_eq!(fs::read(prof.join("service.json")).unwrap(), [0u8, 159, 146, 150]);
        assert!(prof.join("sub/x.bin").exists());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "aucun reste à côté du profil");
        write_dir_atomic(&prof, &[("basic.ini".into(), "seul".into())]).unwrap();
        assert!(!prof.join("service.json").exists(), "la variante stricte ne garde rien");
        assert!(write_dir_atomic(&prof, &[("../x".into(), "".into())]).is_err());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn leftovers_are_repaired_or_removed() {
        let d = std::env::temp_dir().join(format!("ls-util-{}", short_id()));
        for n in [".ls-old-Perdu-ab12cd34", ".ls-old-Present-ab12cd34", "Present", ".ls-staging-Present-1", ".ls-trash-1", "Autre"] {
            fs::create_dir_all(d.join(n)).unwrap();
        }
        fs::write(d.join(".ls-old-Perdu-ab12cd34/basic.ini"), "a").unwrap();
        fs::write(d.join(".x.json.ls-tmp-0011"), "récent").unwrap();
        assert_eq!(sweep_leftovers(&d).len(), 1);
        let mut left: Vec<String> = fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, [".x.json.ls-tmp-0011", "Autre", "Perdu", "Present"]);
        assert!(d.join("Perdu/basic.ini").exists(), "la version d'avant est revenue");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn atomic_write_replaces() {
        let d = std::env::temp_dir().join(format!("ls-util-{}", short_id()));
        let f = d.join("a.txt");
        write_atomic(&f, b"one").unwrap();
        write_atomic(&f, b"two").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"two");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "aucun fichier temporaire résiduel");
        fs::remove_dir_all(d).unwrap();
    }
}
