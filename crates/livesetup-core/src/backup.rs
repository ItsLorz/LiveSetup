//! Snapshots horodatés + rollback atomique et journalisé.
//!
//! ## Création
//! 1. Copie de chaque cible dans `snapshots/.partial-<id>/<clé>` avec SHA-256 de chaque fichier.
//! 2. Écriture de `manifest.json` **en dernier**, `fsync`.
//! 3. `rename(.partial-<id>, <id>)` : un snapshot visible est forcément complet.
//!
//! ## Restauration (OBS fermé obligatoire)
//! 1. Vérification d'intégrité complète (tailles + SHA-256) **avant** de toucher à quoi que ce soit.
//! 2. Snapshot « pré-rollback » de l'état courant (le rollback est lui-même réversible).
//! 3. Pour chaque cible : copie du contenu sauvegardé dans un dossier *voisin* de la cible
//!    (même volume ⇒ rename atomique), puis échange `cible → .ls-old`, `staging → cible`.
//!    Chaque étape est consignée dans `restore-journal.json` avant d'être exécutée.
//! 4. Suppression des `.ls-old`, puis du journal.
//!
//! Si le processus meurt entre deux renames, [`SnapshotStore::recover`] (appelé avant toute
//! opération, OBS fermé) remet l'ancienne cible en place : l'état est soit « avant », soit
//! « après ». La reprise est elle-même interruptible : le journal est réduit étape par étape, et
//! une cible qui existait avant la restauration n'est jamais supprimée.
//!
//! ## Clés de stream
//! OBS et certains plugins rangent des clés dans le dossier du profil (`service.json`…), et les
//! collections de scènes contiennent les liens de widgets (StreamElements, Streamlabs…) avec leur
//! jeton. Dans un snapshot, ces fichiers sont chiffrés (DPAPI, compte Windows courant) : voir
//! [`is_sensitive`].
//!
//! ## Confiance
//! Un manifeste ou un journal est un simple fichier : il peut être abîmé, ou modifié. Rien de ce
//! qu'il contient ne devient un chemin sans contrôle (`Manifest::check`, `Journal::check`), et
//! [`SnapshotStore::with_targets`] n'accepte que les emplacements réels d'OBS et de LiveSetup.

use crate::error::{Error, IoCtx, Result};
use crate::paths::{AppPaths, ObsPaths};
use crate::{secrets, util};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Dir,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Target {
    /// Nom stable dans le snapshot (`profiles`, `scenes`, `global.ini`, …).
    pub key: String,
    pub path: PathBuf,
    pub kind: TargetKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHash {
    pub rel: String,
    /// Taille et empreinte du fichier **tel qu'il est stocké** dans le snapshot.
    pub size: u64,
    pub sha256: String,
    /// Stocké chiffré (DPAPI) sous `<rel>.dpapi`. Absent des snapshots antérieurs à la v1.0.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub protected: bool,
}

/// Fichiers qui peuvent contenir un secret. Profil OBS : tout sauf les réglages connus
/// (`service.json` d'OBS et sa copie `.bak`, fichiers de plugins de multidiffusion). Scènes : toutes
/// les collections, y compris celles de l'utilisateur (liens de widgets avec jeton, flux RTMP).
pub fn is_sensitive(target_key: &str, rel: &str) -> bool {
    if target_key == "scenes" {
        return true;
    }
    if target_key != "profiles" {
        return false;
    }
    let name = rel.rsplit('/').next().unwrap_or(rel).to_ascii_lowercase();
    !["basic.ini", "livesetup.json", "streamencoder.json", "recordencoder.json"].iter().any(|n| name.starts_with(n))
}

/// Copie `src` dans le snapshot (`dst`), chiffrée si le fichier est sensible.
fn store_file(src: &Path, dst: &Path, rel: String, sensitive: bool) -> Result<FileHash> {
    if !sensitive {
        let (size, sha256) = util::copy_hashed(src, dst)?;
        return Ok(FileHash { rel, size, sha256, protected: false });
    }
    let enc = secrets::protect(&util::retry_io(|| fs::read(src)).ctx(src)?)?;
    util::write_atomic(&protected_path(dst), &enc)?;
    Ok(FileHash { rel, size: enc.len() as u64, sha256: util::sha256_hex(&enc), protected: true })
}

fn protected_path(p: &Path) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(".dpapi");
    p.with_file_name(n)
}

/// Une seule opération d'écriture à la fois (deux fenêtres LiveSetup, CLI…). Le verrou est la
/// poignée du fichier : il disparaît avec le processus, même tué.
pub struct OpLock(#[allow(dead_code)] fs::File);

impl OpLock {
    pub fn acquire(app: &AppPaths) -> Result<OpLock> {
        Self::at(&app.journal_file().with_file_name("operation.lock"))
    }
    fn at(p: &Path) -> Result<OpLock> {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).ctx(d)?;
        }
        let mut o = fs::OpenOptions::new();
        o.create(true).write(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.share_mode(0);
        }
        match o.open(p) {
            Ok(f) => Ok(OpLock(f)),
            Err(e) if e.raw_os_error() == Some(32) => Err(Error::Other("LiveSetup prépare déjà OBS dans une autre fenêtre : attends la fin, puis réessaie".into())),
            Err(e) => Err(e).ctx(p),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntryManifest {
    pub target: Target,
    /// La cible existait-elle au moment du snapshot ? (sinon la restaurer = la supprimer)
    pub existed: bool,
    pub files: Vec<FileHash>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub id: String,
    pub created_utc: String,
    pub label: String,
    pub obs_version: Option<String>,
    pub total_bytes: u64,
    pub entries: Vec<EntryManifest>,
}

/// Nom simple : ni séparateur, ni lecteur, ni `..` (sert de dossier dans le snapshot).
fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && !s.contains(['/', '\\', ':'])
}

/// Chemin relatif sans échappée possible : ni `..`, ni racine, ni lecteur, ni flux NTFS.
fn safe_rel(rel: &str) -> bool {
    rel.is_empty() || (!rel.contains(':') && Path::new(rel).components().all(|c| matches!(c, Component::Normal(_))))
}

fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    norm(a) == norm(b)
}

impl Manifest {
    /// Refuse un manifeste dont un nom sortirait du dossier du snapshot ou de sa cible.
    fn check(&self, id: &str) -> Result<()> {
        let ok = self.id == id
            && self.entries.iter().all(|e| {
                let file = e.target.kind == TargetKind::File;
                safe_name(&e.target.key) && e.target.path.is_absolute() && e.files.iter().all(|f| safe_rel(&f.rel) && f.rel.is_empty() == file)
            });
        ok.then_some(()).ok_or_else(|| Error::Integrity(format!("manifeste de la sauvegarde {id} invalide")))
    }
}

/// Cibles sauvegardées avant toute injection. On sauvegarde des dossiers **entiers**
/// (profils, collections + .bak) : simple, sûr, et quelques Mo au plus en pratique.
pub fn obs_targets(obs: &ObsPaths, app: &AppPaths) -> Vec<Target> {
    vec![
        Target { key: "profiles".into(), path: obs.profiles_dir.clone(), kind: TargetKind::Dir },
        Target { key: "scenes".into(), path: obs.scenes_dir.clone(), kind: TargetKind::Dir },
        Target { key: "global.ini".into(), path: obs.global_ini.clone(), kind: TargetKind::File },
        Target { key: "user.ini".into(), path: obs.user_ini.clone(), kind: TargetKind::File },
        Target { key: "livesetup-overlays".into(), path: app.overlays_dir(), kind: TargetKind::Dir },
        Target { key: "livesetup-auto_context.json".into(), path: app.auto_context_file(), kind: TargetKind::File },
        Target { key: "livesetup-owned.json".into(), path: app.owned_registry(), kind: TargetKind::File },
        // Pas de `plugin_config/<plugin>` : ces dossiers contiennent des clés de stream (Aitum Vertical :
        // `config.json` → `stream_outputs` / `stream_key`). LiveSetup n'y ajoute qu'une sortie vide, et
        // seulement s'il n'y en a aucune (`obs::vertical::ensure_output`).
    ]
}

/// Entrées des snapshots v0.5.0 (préfixe `plugin-`) ignorées à la restauration : un snapshot pris
/// avant l'installation d'un plugin les note « absentes », et les restaurer supprimerait la
/// configuration du plugin (et ses clés) installée depuis.
pub fn is_retired_target(key: &str) -> bool {
    key.starts_with("plugin-")
}

#[cfg(test)]
mod retired_tests {
    use super::*;

    #[test]
    fn rollback_never_removes_plugin_config_created_after_snapshot() {
        let root = std::env::temp_dir().join(format!("ls-retired-{}", util::short_id()));
        let plugin = root.join("plugin_config/vertical-canvas");
        let ini = root.join("user.ini");
        fs::create_dir_all(&root).unwrap();
        fs::write(&ini, "a").unwrap();
        let app = AppPaths::at(&root.join("ls"));
        let store = SnapshotStore::new(&app);
        // Snapshot « v0.5.0 » : dossier du plugin absent à ce moment-là.
        let targets = vec![Target { key: "user.ini".into(), path: ini.clone(), kind: TargetKind::File }, Target { key: "plugin-vertical-canvas".into(), path: plugin.clone(), kind: TargetKind::Dir }];
        let m = store.create(&targets, "test", None).unwrap();
        // Le plugin est installé ensuite, avec sa configuration.
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("config.json"), "{}").unwrap();
        fs::write(&ini, "b").unwrap();
        store.restore(&m.id, &|| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&ini).unwrap(), "a", "le reste est restauré");
        assert!(plugin.join("config.json").exists(), "la config du plugin est conservée");
        assert!(!obs_targets(&ObsPaths::from_config_dir(root.join("obs"), false), &app).iter().any(|t| is_retired_target(&t.key)));
        fs::remove_dir_all(root).unwrap();
    }
}

pub struct SnapshotStore {
    root: PathBuf,
    journal: PathBuf,
    /// Seuls emplacements qu'une restauration peut écrire (`None` : non contrôlé).
    known: Option<Vec<Target>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Journal {
    snapshot_id: String,
    steps: Vec<JournalStep>,
    #[serde(default)]
    committed: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct JournalStep {
    target: PathBuf,
    /// Où l'état courant a été (ou va être) déplacé.
    old: PathBuf,
    /// Contenu restauré préparé à côté de la cible.
    staging: Option<PathBuf>,
    done: bool,
    /// La cible existait-elle avant la restauration ? `None` : journal d'avant la v1.0 (inconnu ⇒
    /// la cible n'est jamais supprimée à la reprise).
    #[serde(default)]
    had_target: Option<bool>,
}

impl Journal {
    /// `old` et `staging` sont toujours des voisins `.ls-…` de la cible : tout autre chemin n'a pas
    /// été écrit par LiveSetup, et la reprise ne doit ni le déplacer ni le supprimer.
    fn check(&self) -> bool {
        self.steps.iter().all(|s| {
            let ours = |p: &Path| p.parent() == s.target.parent() && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".ls-"));
            s.target.is_absolute() && ours(&s.old) && s.staging.as_deref().is_none_or(ours)
        })
    }
}

fn sibling(target: &Path, tag: &str) -> PathBuf {
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    target.with_file_name(format!(".ls-{tag}-{name}-{}", util::short_id()))
}

impl SnapshotStore {
    pub fn new(app: &AppPaths) -> Self {
        SnapshotStore { root: app.snapshots_dir(), journal: app.journal_file(), known: None }
    }

    /// Limite les restaurations à ces emplacements (voir [`obs_targets`]).
    pub fn with_targets(mut self, known: Vec<Target>) -> Self {
        self.known = Some(known);
        self
    }

    pub fn create(&self, targets: &[Target], label: &str, obs_version: Option<String>) -> Result<Manifest> {
        if self.pending() {
            return Err(Error::Other("une restauration interrompue doit d'abord être terminée : ferme OBS puis réessaie".into()));
        }
        fs::create_dir_all(&self.root).ctx(&self.root)?;
        for e in fs::read_dir(&self.root).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with(".partial-") {
                let _ = util::remove_dir_all_if_exists(&e.path()); // reste d'un arrêt brutal
            }
        }
        let now = util::now_unix();
        let id = format!("{}-{}", util::utc_stamp(now), util::short_id());
        let partial = self.root.join(format!(".partial-{id}"));
        let r = self.create_in(&partial, &id, now, targets, label, obs_version);
        if r.is_err() {
            let _ = util::remove_dir_all_if_exists(&partial);
        }
        r
    }

    fn create_in(&self, partial: &Path, id: &str, now: u64, targets: &[Target], label: &str, obs_version: Option<String>) -> Result<Manifest> {
        // OBS peut être ouvert (9:16 à côté) et remplacer un fichier pendant la copie : un fichier
        // disparu entre la liste et la copie est ignoré, toute autre erreur annule le snapshot.
        let gone = |r: &Result<FileHash>, src: &Path| matches!(r, Err(Error::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound) && !src.exists();
        let mut entries = Vec::new();
        let mut total = 0u64;
        for t in targets {
            let dst = partial.join(&t.key);
            let mut files = Vec::new();
            let existed = t.path.exists();
            match (t.kind, existed) {
                (TargetKind::Dir, true) => {
                    fs::create_dir_all(&dst).ctx(&dst)?;
                    for rel in util::walk_files(&t.path)? {
                        let (src, slash) = (t.path.join(&rel), util::rel_to_slash(&rel));
                        let sensitive = is_sensitive(&t.key, &slash);
                        let r = store_file(&src, &dst.join(&rel), slash, sensitive);
                        if gone(&r, &src) {
                            continue;
                        }
                        let f = r?;
                        total += f.size;
                        files.push(f);
                    }
                }
                (TargetKind::File, true) => {
                    let f = store_file(&t.path, &dst, String::new(), false)?;
                    total += f.size;
                    files.push(f);
                }
                (_, false) => {}
            }
            entries.push(EntryManifest { target: t.clone(), existed, files });
        }
        let m = Manifest { format: 1, id: id.to_string(), created_utc: util::utc_iso(now), label: label.into(), obs_version, total_bytes: total, entries };
        util::write_atomic(&partial.join("manifest.json"), &serde_json::to_vec_pretty(&m)?)?;
        util::rename(partial, &self.root.join(id)).ctx(partial)?;
        Ok(m)
    }

    /// Chiffre les fichiers à clé des snapshots d'avant la v1.0 (copiés en clair à l'époque).
    /// Ordre sûr : version chiffrée écrite, manifeste mis à jour, puis version en clair supprimée ;
    /// un arrêt à n'importe quel moment laisse un snapshot valide.
    pub fn protect_legacy(&self) -> usize {
        let mut n = 0;
        for mut m in self.list() {
            let dir = self.root.join(&m.id);
            let mut clear = Vec::new();
            for e in &mut m.entries {
                let base = dir.join(&e.target.key);
                for f in &mut e.files {
                    if !is_sensitive(&e.target.key, &f.rel) {
                        continue;
                    }
                    let p = base.join(&f.rel);
                    if !f.protected {
                        // Un fichier abîmé reste tel quel : la vérification doit continuer à le refuser.
                        if !util::hash_file(&p).is_ok_and(|h| h == f.sha256) {
                            continue;
                        }
                        match store_file(&p, &p, f.rel.clone(), true) {
                            Ok(new) => *f = new,
                            Err(_) => continue,
                        }
                        clear.push(p);
                    } else if p.exists() {
                        clear.push(p); // arrêt juste avant la suppression, la fois précédente
                    }
                }
            }
            if clear.is_empty() {
                continue;
            }
            m.total_bytes = m.entries.iter().flat_map(|e| &e.files).map(|f| f.size).sum();
            let ok = serde_json::to_vec_pretty(&m).ok().is_some_and(|b| util::write_atomic(&dir.join("manifest.json"), &b).is_ok());
            if ok {
                n += clear.iter().filter(|p| fs::remove_file(p).is_ok()).count();
            }
        }
        n
    }

    pub fn list(&self) -> Vec<Manifest> {
        let mut v: Vec<Manifest> = fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .filter_map(|e| {
                // L'identifiant sert à construire des chemins (ménage compris) : il doit être celui
                // du dossier qui le contient.
                let m: Manifest = serde_json::from_slice(&fs::read(e.path().join("manifest.json")).ok()?).ok()?;
                m.check(&e.file_name().to_string_lossy()).ok().map(|_| m)
            })
            .collect();
        v.sort_by(|a, b| b.id.cmp(&a.id));
        v
    }

    fn dir_of(&self, id: &str) -> Result<PathBuf> {
        if !safe_name(id) {
            return Err(Error::NotFound(format!("snapshot « {id} »")));
        }
        let d = self.root.join(id);
        if !d.join("manifest.json").exists() {
            return Err(Error::NotFound(format!("snapshot « {id} »")));
        }
        Ok(d)
    }

    pub fn manifest(&self, id: &str) -> Result<Manifest> {
        let p = self.dir_of(id)?.join("manifest.json");
        let m: Manifest = serde_json::from_slice(&fs::read(&p).ctx(&p)?)?;
        m.check(id)?;
        Ok(m)
    }

    /// Vérifie que chaque fichier du snapshot est présent, de la bonne taille et du bon hash.
    pub fn verify(&self, id: &str) -> Result<Manifest> {
        let dir = self.dir_of(id)?;
        let m = self.manifest(id)?;
        for e in &m.entries {
            for f in &e.files {
                let p = stored_path(&dir, e, f);
                let meta = fs::metadata(&p).map_err(|_| Error::Integrity(format!("{} manquant", p.display())))?;
                if meta.len() != f.size || util::hash_file(&p)? != f.sha256 {
                    return Err(Error::Integrity(format!("{} modifié", p.display())));
                }
                if f.protected && secrets::unprotect(&fs::read(&p).ctx(&p)?).is_err() {
                    return Err(Error::Integrity(format!("{} : chiffré par un autre compte Windows", p.display())));
                }
            }
        }
        Ok(m)
    }

    /// Restaure le snapshot `id`. `guard` doit garantir qu'OBS est fermé.
    /// Retourne l'id du snapshot « pré-rollback » créé au préalable.
    pub fn restore(&self, id: &str, guard: &dyn Fn() -> Result<()>) -> Result<String> {
        let _lock = OpLock::at(&self.lock_file())?;
        self.restore_locked(id, guard)
    }

    fn lock_file(&self) -> PathBuf {
        self.journal.with_file_name("operation.lock")
    }

    /// Restauration quand l'appelant tient déjà l'[`OpLock`] (retour arrière d'une injection).
    pub(crate) fn restore_locked(&self, id: &str, guard: &dyn Fn() -> Result<()>) -> Result<String> {
        guard()?;
        self.recover()?;
        let mut m = self.verify(id)?;
        m.entries.retain(|e| !is_retired_target(&e.target.key));
        if let Some(known) = &self.known {
            let ok = |e: &EntryManifest| known.iter().any(|t| t.key == e.target.key && t.kind == e.target.kind && same_path(&t.path, &e.target.path));
            if let Some(e) = m.entries.iter().find(|e| !ok(e)) {
                return Err(Error::Integrity(format!("cette sauvegarde vise un autre emplacement que ton OBS actuel ({}) : rien n'a été modifié", e.target.path.display())));
            }
        }
        let dir = self.dir_of(id)?;
        let pre = self.create(&m.entries.iter().map(|e| e.target.clone()).collect::<Vec<_>>(), &format!("avant rollback vers {id}"), m.obs_version.clone())?;

        // Phase 1 : préparer tous les stagings (aucune cible modifiée si ça échoue).
        let mut journal = Journal { snapshot_id: id.into(), steps: Vec::new(), committed: false };
        let prepared = self.prepare(&dir, &m, &mut journal).and_then(|_| self.save(&journal)).and_then(|_| guard());
        if let Err(e) = prepared {
            // Rien n'a été échangé : on retire seulement ce qui vient d'être préparé.
            for st in journal.steps.iter().filter_map(|s| s.staging.as_ref()) {
                util::discard(st);
            }
            let _ = fs::remove_file(&self.journal);
            return Err(e);
        }

        // Phase 2 : échanges atomiques, journalisés un par un. Au moindre échec, retour
        // intégral à l'état d'avant (tout ou rien).
        if let Err(e) = self.swap(&mut journal) {
            return Err(match self.recover() {
                Ok(_) => e,
                Err(r) => Error::Other(format!("{e} ; retour à l'état d'avant incomplet ({r}) : laisse OBS fermé et relance LiveSetup, il terminera tout seul")),
            });
        }

        // Phase 3 : nettoyage (un crash ici = roll-forward).
        for s in &journal.steps {
            util::discard(&s.old);
        }
        let _ = util::retry_io(|| fs::remove_file(&self.journal)); // sinon : nettoyage repris la prochaine fois
        Ok(pre.id)
    }

    fn save(&self, j: &Journal) -> Result<()> {
        util::write_atomic(&self.journal, &serde_json::to_vec_pretty(j)?)
    }

    /// Phase 1 : copie du contenu sauvegardé à côté de chaque cible. Chaque étape est ajoutée au
    /// journal **avant** la copie, pour que l'appelant sache quoi nettoyer.
    fn prepare(&self, dir: &Path, m: &Manifest, journal: &mut Journal) -> Result<()> {
        for e in &m.entries {
            let t = &e.target;
            let staging = e.existed.then(|| sibling(&t.path, "restore"));
            journal.steps.push(JournalStep { target: t.path.clone(), old: sibling(&t.path, "old"), staging: staging.clone(), done: false, had_target: Some(t.path.exists()) });
            if let Some(s) = staging {
                if let Some(p) = s.parent() {
                    fs::create_dir_all(p).ctx(p)?;
                }
                if t.kind == TargetKind::Dir {
                    fs::create_dir_all(&s).ctx(&s)?;
                }
                for f in &e.files {
                    let dst = if f.rel.is_empty() { s.clone() } else { s.join(&f.rel) };
                    extract(&stored_path(dir, e, f), &dst, f.protected)?;
                }
            }
        }
        Ok(())
    }

    fn swap(&self, journal: &mut Journal) -> Result<()> {
        for i in 0..journal.steps.len() {
            let s = &journal.steps[i];
            if s.target.exists() {
                util::rename(&s.target, &s.old).ctx(&s.target)?;
            }
            if let Some(st) = &s.staging {
                util::rename(st, &s.target).ctx(st)?;
            }
            journal.steps[i].done = true;
            self.save(journal)?;
        }
        journal.committed = true; // point de validation
        self.save(journal)
    }

    /// Remet **seulement** `paths` dans l'état du snapshot (écriture du 9:16 annulée pendant qu'OBS
    /// est ouvert sur une autre collection : le reste de la configuration ne doit pas bouger).
    /// Chaque chemin est une cible du snapshot ou un élément à l'intérieur d'une cible.
    pub fn restore_paths(&self, id: &str, paths: &[PathBuf]) -> Result<()> {
        let m = self.verify(id)?;
        let dir = self.dir_of(id)?;
        for p in paths {
            let Some(e) = m.entries.iter().find(|e| p.starts_with(&e.target.path)) else {
                return Err(Error::NotFound(format!("{} dans la sauvegarde", p.display())));
            };
            let rel = p.strip_prefix(&e.target.path).map(util::rel_to_slash).unwrap_or_default();
            if let Some(f) = e.files.iter().find(|f| f.rel == rel) {
                let st = sibling(p, "restore");
                extract(&stored_path(&dir, e, f), &st, f.protected)?;
                if let Err(err) = util::rename(&st, p) {
                    util::discard(&st);
                    return Err(err).ctx(p);
                }
                continue;
            }
            let prefix = if rel.is_empty() { String::new() } else { format!("{rel}/") };
            let inside: Vec<&FileHash> = e.files.iter().filter(|f| f.rel.starts_with(&prefix)).collect();
            if inside.is_empty() {
                util::discard(p); // n'existait pas au moment du snapshot
                if p.exists() {
                    return Err(Error::Other(format!("{} est verrouillé par un autre programme", p.display())));
                }
            } else {
                util::replace_dir(p, |staging| inside.iter().try_for_each(|f| extract(&stored_path(&dir, e, f), &staging.join(&f.rel[prefix.len()..]), f.protected)))?;
            }
        }
        Ok(())
    }

    /// Une restauration a été interrompue et attend d'être reprise (OBS fermé).
    pub fn pending(&self) -> bool {
        self.journal.exists()
    }

    /// Au démarrage de l'application : termine une restauration interrompue si OBS est fermé.
    pub fn recover_at_startup(&self, guard: &dyn Fn() -> Result<()>) -> Result<Option<String>> {
        if !self.pending() {
            return Ok(None);
        }
        let _lock = OpLock::at(&self.lock_file())?;
        guard()?;
        self.recover()
    }

    /// Reprise après interruption d'une restauration (journal présent) : retour **intégral**
    /// à l'état d'avant la restauration, en parcourant les étapes à rebours. **OBS doit être fermé.**
    /// - l'ancienne version existe : elle reprend sa place ;
    /// - la cible n'existait pas avant et la version restaurée a été posée : elle est retirée ;
    /// - sinon la cible est déjà la bonne : on n'y touche pas.
    ///
    /// Chaque étape traitée quitte le journal : une reprise elle-même interrompue continue où elle
    /// s'est arrêtée, sans rejouer (ni défaire) ce qui est déjà remis en place.
    pub fn recover(&self) -> Result<Option<String>> {
        let bytes = match util::retry_io(|| fs::read(&self.journal)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).ctx(&self.journal),
        };
        let mut journal: Journal = match serde_json::from_slice::<Journal>(&bytes) {
            Ok(j) if j.check() => j,
            _ => {
                // Illisible (disque) : mis de côté, sinon plus aucune opération ne serait possible.
                let aside = self.journal.with_file_name(format!("restore-journal.illisible-{}.json", util::utc_stamp(util::now_unix())));
                util::rename(&self.journal, &aside).ctx(&self.journal)?;
                return Ok(Some(format!("journal de restauration illisible, mis de côté ({}) : vérifie tes profils et tes scènes dans OBS, « Aide », puis « Revenir en arrière » permet de les restaurer", aside.display())));
            }
        };
        if journal.committed {
            // Tous les échanges ont réussi : on termine simplement le nettoyage (roll-forward).
            for s in &journal.steps {
                util::discard(&s.old);
                if let Some(st) = &s.staging {
                    util::discard(st);
                }
            }
            util::retry_io(|| fs::remove_file(&self.journal)).ctx(&self.journal)?;
            return Ok(Some(format!("restauration {} terminée (nettoyage repris)", journal.snapshot_id)));
        }
        let mut actions = Vec::new();
        while let Some(s) = journal.steps.last() {
            let staged = s.staging.as_ref().is_some_and(|st| st.exists());
            if s.old.exists() {
                if s.target.exists() {
                    // Écartée par rename (jamais supprimée sur place) : un échec ne perd rien.
                    let aside = sibling(&s.target, "trash");
                    util::rename(&s.target, &aside).ctx(&s.target)?;
                    util::discard(&aside);
                }
                util::rename(&s.old, &s.target).ctx(&s.old)?;
                actions.push(format!("{} remis en place", s.target.display()));
            } else if s.had_target == Some(false) && s.staging.is_some() && !staged && s.target.exists() {
                let aside = sibling(&s.target, "trash");
                util::rename(&s.target, &aside).ctx(&s.target)?;
                util::discard(&aside);
                actions.push(format!("{} retiré", s.target.display()));
            }
            if let Some(st) = &s.staging {
                util::discard(st);
            }
            journal.steps.pop();
            self.save(&journal)?;
        }
        util::retry_io(|| fs::remove_file(&self.journal)).ctx(&self.journal)?;
        Ok(Some(format!("restauration {} interrompue récupérée : {}", journal.snapshot_id, if actions.is_empty() { "rien à reprendre".into() } else { actions.join(", ") })))
    }

    /// Conserve les `keep` snapshots les plus récents.
    pub fn prune(&self, keep: usize) -> Result<usize> {
        let all = self.list();
        let mut n = 0;
        for m in all.iter().skip(keep) {
            util::remove_dir_all_if_exists(&self.root.join(&m.id))?;
            n += 1;
        }
        Ok(n)
    }
}

/// Emplacement d'un fichier dans le snapshot.
fn stored_path(dir: &Path, e: &EntryManifest, f: &FileHash) -> PathBuf {
    let base = dir.join(&e.target.key);
    let p = if f.rel.is_empty() { base } else { base.join(&f.rel) };
    if f.protected {
        protected_path(&p)
    } else {
        p
    }
}

/// Copie un fichier du snapshot vers `dst`, déchiffré si besoin.
fn extract(stored: &Path, dst: &Path, protected: bool) -> Result<()> {
    if protected {
        util::write_atomic(dst, &secrets::unprotect(&fs::read(stored).ctx(stored)?)?)
    } else {
        util::copy_hashed(stored, dst).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        root: PathBuf,
        targets: Vec<Target>,
        store: SnapshotStore,
    }

    fn fixture() -> Fixture {
        let root = std::env::temp_dir().join(format!("ls-bk-{}", util::short_id()));
        let obs = root.join("obs-studio");
        fs::create_dir_all(obs.join("basic/profiles/Sans_nom")).unwrap();
        fs::create_dir_all(obs.join("basic/scenes")).unwrap();
        fs::write(obs.join("basic/profiles/Sans_nom/basic.ini"), "[General]\nName=Sans nom\n").unwrap();
        fs::write(obs.join("basic/scenes/Sans_nom.json"), r#"{"name":"Sans nom","sources":[]}"#).unwrap();
        fs::write(obs.join("global.ini"), "[General]\nMaxLogs=10\n").unwrap();
        let app = AppPaths::at(&root.join("ls"));
        let paths = ObsPaths::from_config_dir(obs, false);
        let targets = obs_targets(&paths, &app);
        Fixture { store: SnapshotStore::new(&app), root, targets }
    }

    fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        util::walk_files(root).unwrap().into_iter().map(|r| (util::rel_to_slash(&r), fs::read(root.join(&r)).unwrap())).collect()
    }

    #[test]
    fn snapshot_restore_is_lossless() {
        let f = fixture();
        let obs = f.root.join("obs-studio");
        let before = tree(&obs);
        let m = f.store.create(&f.targets, "test", None).unwrap();
        assert!(m.total_bytes > 0);
        assert!(!m.entries.iter().find(|e| e.target.key == "user.ini").unwrap().existed);

        // Mutations : modification, ajout, création d'un fichier absent au snapshot.
        fs::write(obs.join("basic/profiles/Sans_nom/basic.ini"), "CORROMPU").unwrap();
        fs::create_dir_all(obs.join("basic/profiles/LiveSetup_x")).unwrap();
        fs::write(obs.join("basic/profiles/LiveSetup_x/basic.ini"), "x").unwrap();
        fs::write(obs.join("user.ini"), "[Basic]\n").unwrap();

        let pre = f.store.restore(&m.id, &|| Ok(())).unwrap();
        assert_eq!(tree(&obs), before, "état identique octet pour octet");
        assert!(!obs.join("user.ini").exists(), "fichier absent au snapshot → supprimé");
        assert_eq!(f.store.list().len(), 2);
        assert!(f.store.manifest(&pre).unwrap().label.contains("avant rollback"));
        // Aucun résidu de staging à côté des cibles.
        let residue: Vec<_> = fs::read_dir(obs.join("basic")).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".ls-")).collect();
        assert!(residue.is_empty());
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn tampered_snapshot_is_refused_before_any_change() {
        let f = fixture();
        let m = f.store.create(&f.targets, "test", None).unwrap();
        let snap_file = f.root.join("ls/state/snapshots").join(&m.id).join("profiles/Sans_nom/basic.ini");
        fs::write(&snap_file, "falsifié").unwrap();
        fs::write(f.root.join("obs-studio/global.ini"), "courant").unwrap();
        assert!(matches!(f.store.restore(&m.id, &|| Ok(())), Err(Error::Integrity(_))));
        assert_eq!(fs::read_to_string(f.root.join("obs-studio/global.ini")).unwrap(), "courant");
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn guard_blocks_restore_when_obs_runs() {
        let f = fixture();
        let m = f.store.create(&f.targets, "test", None).unwrap();
        let r = f.store.restore(&m.id, &|| Err(Error::ObsRunning(vec![42])));
        assert!(matches!(r, Err(Error::ObsRunning(_))));
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn interrupted_restore_is_recovered() {
        let f = fixture();
        let scenes = f.root.join("obs-studio/basic/scenes");
        // Simule un crash entre « cible → old » et « staging → cible ».
        let old = sibling(&scenes, "old");
        fs::rename(&scenes, &old).unwrap();
        let journal = Journal { snapshot_id: "x".into(), steps: vec![JournalStep { target: scenes.clone(), old: old.clone(), staging: None, done: false, had_target: Some(true) }], committed: false };
        fs::create_dir_all(f.root.join("ls/state")).unwrap();
        fs::write(f.root.join("ls/state/restore-journal.json"), serde_json::to_vec(&journal).unwrap()).unwrap();
        let msg = f.store.recover().unwrap().unwrap();
        assert!(msg.contains("remis en place"), "{msg}");
        assert!(scenes.join("Sans_nom.json").exists());
        assert!(!old.exists());
        fs::remove_dir_all(&f.root).unwrap();
    }

    /// Reprise interrompue puis relancée : une cible déjà remise en place n'est jamais supprimée,
    /// même quand son ancienne version a disparu (elle a repris sa place).
    #[test]
    fn recovery_is_idempotent_and_never_deletes_what_existed() {
        let f = fixture();
        let obs = f.root.join("obs-studio");
        let (scenes, user_ini) = (obs.join("basic/scenes"), obs.join("user.ini"));
        fs::write(&user_ini, "posé par la restauration").unwrap();
        let journal = f.root.join("ls/state/restore-journal.json");
        fs::create_dir_all(journal.parent().unwrap()).unwrap();
        let step = |target: &Path, had: Option<bool>| JournalStep { target: target.to_path_buf(), old: sibling(target, "old"), staging: Some(sibling(target, "restore")), done: true, had_target: had };
        // scenes : déjà remis en place ; user.ini : n'existait pas avant.
        let j = Journal { snapshot_id: "x".into(), steps: vec![step(&scenes, Some(true)), step(&user_ini, Some(false))], committed: false };
        fs::write(&journal, serde_json::to_vec(&j).unwrap()).unwrap();
        assert!(f.store.pending());
        assert!(f.store.create(&f.targets, "refusé", None).is_err(), "pas de snapshot d'un état à moitié restauré");
        f.store.recover().unwrap();
        assert!(scenes.join("Sans_nom.json").exists(), "les scènes de l'utilisateur restent là");
        assert!(!user_ini.exists());
        // Journal d'avant la v1.0 (champ absent) : dans le doute, rien n'est supprimé.
        let j = Journal { snapshot_id: "x".into(), steps: vec![step(&scenes, None)], committed: false };
        let legacy = serde_json::to_string(&j).unwrap().replace(",\"had_target\":null", "");
        assert!(!legacy.contains("had_target"));
        fs::write(&journal, legacy).unwrap();
        f.store.recover().unwrap();
        assert!(scenes.join("Sans_nom.json").exists());
        // Journal illisible : mis de côté, LiveSetup reste utilisable.
        fs::write(&journal, "{ abîmé").unwrap();
        assert!(f.store.recover().unwrap().unwrap().contains("mis de côté"));
        assert!(!f.store.pending());
        f.store.create(&f.targets, "ok", None).unwrap();
        fs::remove_dir_all(&f.root).unwrap();
    }

    /// Un fichier verrouillé (OBS, antivirus) fait échouer l'échange : tout revient à l'état d'avant.
    #[cfg(windows)]
    #[test]
    fn locked_target_rolls_everything_back() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = fixture();
        let obs = f.root.join("obs-studio");
        let m = f.store.create(&f.targets, "test", None).unwrap();
        fs::write(obs.join("basic/profiles/Sans_nom/basic.ini"), "courant").unwrap();
        fs::write(obs.join("global.ini"), "courant").unwrap();
        let before = tree(&obs);
        // Partage en lecture seulement : lisible (snapshot), mais ni renommable ni supprimable.
        let lock = fs::OpenOptions::new().read(true).share_mode(1).open(obs.join("global.ini")).unwrap();
        assert!(f.store.restore(&m.id, &|| Ok(())).is_err());
        drop(lock);
        assert_eq!(tree(&obs), before, "aucune cible à moitié restaurée");
        assert!(!f.store.pending());
        f.store.restore(&m.id, &|| Ok(())).unwrap();
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn stream_keys_are_encrypted_in_snapshots_and_restored_exactly() {
        const KEY: &str = "live_000_cle_de_test";
        let f = fixture();
        let service = f.root.join("obs-studio/basic/profiles/Sans_nom/service.json");
        let body = format!(r#"{{"settings":{{"key":"{KEY}"}}}}"#);
        fs::write(&service, &body).unwrap();
        let snaps = f.root.join("ls/state/snapshots");
        let has_key = |root: &Path| tree(root).iter().any(|(_, b)| b.windows(KEY.len()).any(|w| w == KEY.as_bytes()));
        let m = f.store.create(&f.targets, "test", None).unwrap();
        assert!(!has_key(&snaps), "clé en clair dans le snapshot");
        fs::write(&service, "autre").unwrap();
        f.store.restore(&m.id, &|| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&service).unwrap(), body);

        // Snapshot d'avant la v1.0 : fichier en clair, manifeste sans `protected`. Il est chiffré
        // après coup et se restaure à l'identique.
        let dir = snaps.join(&m.id);
        let stored = dir.join("profiles/Sans_nom/service.json");
        assert!(dir.join("scenes/Sans_nom.json.dpapi").exists(), "collections chiffrées aussi");
        fs::remove_file(protected_path(&stored)).unwrap();
        fs::write(&stored, &body).unwrap();
        let mut old = f.store.manifest(&m.id).unwrap();
        for x in old.entries.iter_mut().flat_map(|e| &mut e.files).filter(|x| x.rel.ends_with("service.json")) {
            *x = FileHash { rel: x.rel.clone(), size: body.len() as u64, sha256: util::sha256_hex(body.as_bytes()), protected: false };
        }
        fs::write(dir.join("manifest.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        f.store.verify(&m.id).unwrap();
        assert!(has_key(&dir));
        assert_eq!(f.store.protect_legacy(), 1);
        assert!(!has_key(&snaps));
        assert_eq!(f.store.protect_legacy(), 0, "rien à refaire");
        fs::write(&service, "autre").unwrap();
        f.store.restore(&m.id, &|| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&service).unwrap(), body);
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn partial_restore_touches_only_the_given_paths() {
        let f = fixture();
        let obs = f.root.join("obs-studio");
        let ours = obs.join("basic/profiles/LiveSetup_v");
        fs::create_dir_all(&ours).unwrap();
        fs::write(ours.join("basic.ini"), "avant").unwrap();
        let m = f.store.create(&f.targets, "test", None).unwrap();
        fs::write(ours.join("basic.ini"), "après").unwrap();
        fs::write(obs.join("basic/scenes/LiveSetup_v.json"), "{}").unwrap();
        fs::write(obs.join("basic/profiles/Sans_nom/basic.ini"), "modifié par OBS entre-temps").unwrap();
        f.store.restore_paths(&m.id, &[ours.clone(), obs.join("basic/scenes/LiveSetup_v.json")]).unwrap();
        assert_eq!(fs::read_to_string(ours.join("basic.ini")).unwrap(), "avant");
        assert!(!obs.join("basic/scenes/LiveSetup_v.json").exists(), "absent du snapshot → retiré");
        assert_eq!(fs::read_to_string(obs.join("basic/profiles/Sans_nom/basic.ini")).unwrap(), "modifié par OBS entre-temps");
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn only_one_operation_at_a_time() {
        let f = fixture();
        let app = AppPaths::at(&f.root.join("ls"));
        let m = f.store.create(&f.targets, "test", None).unwrap();
        let l = OpLock::acquire(&app).unwrap();
        assert!(f.store.restore(&m.id, &|| Ok(())).is_err());
        drop(l);
        f.store.restore(&m.id, &|| Ok(())).unwrap();
        fs::remove_dir_all(&f.root).unwrap();
    }

    /// Lien de widget (avec jeton) dans une collection de l'utilisateur : jamais en clair dans un
    /// snapshot, et rendu à l'identique.
    #[cfg(windows)]
    #[test]
    fn widget_tokens_in_scenes_are_encrypted_in_snapshots() {
        const TOKEN: &str = "jeton-de-widget-factice";
        let f = fixture();
        let scene = f.root.join("obs-studio/basic/scenes/Sans_nom.json");
        let body = format!(r#"{{"name":"Sans nom","sources":[{{"settings":{{"url":"https://exemple.invalid/overlay/{TOKEN}"}}}}]}}"#);
        fs::write(&scene, &body).unwrap();
        let m = f.store.create(&f.targets, "test", None).unwrap();
        let dir = f.root.join("ls/state/snapshots").join(&m.id);
        for rel in util::walk_files(&dir).unwrap() {
            let raw = fs::read(dir.join(&rel)).unwrap();
            assert!(!raw.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()), "jeton en clair dans {}", rel.display());
        }
        fs::write(&scene, "{}").unwrap();
        f.store.restore(&m.id, &|| Ok(())).unwrap();
        assert_eq!(fs::read_to_string(&scene).unwrap(), body);
        fs::remove_dir_all(&f.root).unwrap();
    }

    /// Manifeste ou journal modifié : rien n'est écrit, déplacé ni supprimé hors des dossiers d'OBS
    /// et de LiveSetup.
    #[test]
    fn tampered_manifest_cannot_reach_other_folders() {
        let f = fixture();
        let app = AppPaths::at(&f.root.join("ls"));
        let m = f.store.create(&f.targets, "test", None).unwrap();
        let file = app.snapshots_dir().join(&m.id).join("manifest.json");
        let victim = f.root.join("precieux");
        fs::create_dir_all(&victim).unwrap();
        fs::write(victim.join("a.txt"), "x").unwrap();
        let tamper = |edit: &dyn Fn(&mut Manifest)| {
            let mut bad = m.clone();
            edit(&mut bad);
            fs::write(&file, serde_json::to_vec(&bad).unwrap()).unwrap();
        };
        let dir_entry = m.entries.iter().position(|e| e.target.kind == TargetKind::Dir && !e.files.is_empty()).unwrap();
        for rel in ["../../precieux/a.txt", "C:/x", "/x", "a:flux", ""] {
            tamper(&|b| b.entries[dir_entry].files[0].rel = rel.into());
            assert!(matches!(f.store.restore(&m.id, &|| Ok(())), Err(Error::Integrity(_))), "{rel}");
        }
        tamper(&|b| b.entries[0].target.key = "../../precieux".into());
        assert!(matches!(f.store.restore(&m.id, &|| Ok(())), Err(Error::Integrity(_))));
        // Identifiant étranger : le ménage ne supprime pas le dossier qu'il désigne.
        tamper(&|b| b.id = "../../../precieux".into());
        assert!(f.store.list().is_empty());
        f.store.prune(0).unwrap();
        // Cible déplacée : refusée dès que les emplacements réels sont connus.
        let strict = SnapshotStore::new(&app).with_targets(f.targets.clone());
        tamper(&|b| b.entries[dir_entry].target.path = victim.clone());
        assert!(matches!(strict.restore(&m.id, &|| Ok(())), Err(Error::Integrity(_))));
        assert!(victim.join("a.txt").exists());
        // Manifeste d'origine : accepté.
        tamper(&|_| {});
        strict.restore(&m.id, &|| Ok(())).unwrap();
        assert!(f.store.manifest("C:x").is_err() && f.store.manifest("..").is_err());
        // Journal qui désigne un dossier étranger : mis de côté, rien n'est déplacé.
        let step = JournalStep { target: f.root.join("ailleurs"), old: victim.clone(), staging: None, done: false, had_target: Some(true) };
        let j = Journal { snapshot_id: "x".into(), steps: vec![step], committed: true };
        fs::write(app.journal_file(), serde_json::to_vec(&j).unwrap()).unwrap();
        assert!(f.store.recover().unwrap().unwrap().contains("mis de côté"));
        assert!(victim.join("a.txt").exists());
        fs::remove_dir_all(&f.root).unwrap();
    }

    #[test]
    fn prune_keeps_most_recent() {
        let f = fixture();
        for i in 0..3 {
            f.store.create(&f.targets, &format!("s{i}"), None).unwrap();
        }
        assert_eq!(f.store.prune(2).unwrap(), 1);
        assert_eq!(f.store.list().len(), 2);
        fs::remove_dir_all(&f.root).unwrap();
    }
}
