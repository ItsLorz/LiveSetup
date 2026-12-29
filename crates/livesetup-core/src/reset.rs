//! Réinitialisation (Espace Utilisateur) : OBS, LiveSetup, ou les deux.
//!
//! ## Périmètre
//! - **OBS** : uniquement ce que LiveSetup a créé, c'est-à-dire les profils et collections
//!   `LiveSetup_<style>` portant sa marque (registre `owned.json` ou fichier `livesetup.json` du
//!   profil), et les fichiers générés pour eux. Les autres profils, collections, plugins et réglages
//!   d'OBS ne sont ni modifiés ni supprimés. `global.ini` n'est **jamais** écrit ; dans `user.ini`,
//!   seules changent les 4 lignes de sélection ([`crate::dual::write_selection`]) et la liste de la
//!   fenêtre « Chat Twitch » ([`crate::obs::docks`]).
//!   Une sauvegarde est prise avant : l'opération s'annule depuis l'Historique.
//! - **LiveSetup** : le contenu de ses deux dossiers de données, ses dossiers temporaires et le cache
//!   de sa fenêtre. **Définitif** : les sauvegardes font partie de ce qui est effacé.
//!
//! ## Suppressions
//! Aucun chemin ne vient de l'interface. Les racines sont contrôlées ([`own_root`]), les noms venus du
//! registre aussi ([`own_leaf`]), et un lien ou une jonction est retiré sans jamais être suivi.
//!
//! OBS doit être fermé (contrôlé par `guard`) ; l'arrêt des programmes est fait par l'appelant.

use crate::backup::{self, OpLock, SnapshotStore};
use crate::error::{Error, IoCtx, Result};
use crate::ini::IniDoc;
use crate::inject::{OwnedRegistry, MARKER_FILE};
use crate::paths::{ActiveSelection, AppPaths, ObsPaths};
use crate::{dual, util};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// À taper pour une réinitialisation définitive (LiveSetup, ou les deux).
pub const PHRASE: &str = "EFFACER";
/// Nom que prend la sélection d'OBS quand il ne reste aucun autre profil : OBS le crée lui-même.
const FRESH: (&str, &str) = ("Sans nom", "Sans_nom");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Scope {
    pub obs: bool,
    pub livesetup: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Item {
    pub label: String,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ObsPart {
    /// Noms affichés dans OBS.
    pub profiles: Vec<String>,
    pub collections: Vec<String>,
    /// Profils supprimés qui contiennent un réglage de stream (donc, sans doute, une clé).
    pub with_stream_settings: usize,
    /// Ce qu'OBS ouvrira ensuite (`None` : la sélection actuelle ne change pas).
    pub next_profile: Option<String>,
    pub next_collection: Option<String>,
}

/// Résumé exact, affiché avant toute suppression.
#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub scope: Scope,
    pub obs: Option<ObsPart>,
    pub livesetup: Vec<Item>,
    pub warnings: Vec<String>,
    pub kept: Vec<String>,
    /// Vrai : une sauvegarde permet de revenir en arrière.
    pub reversible: bool,
    /// Mot à taper (`None` : double clic).
    pub phrase: Option<&'static str>,
    /// Empreinte du résumé : si la liste a changé entre-temps, l'opération est refusée.
    pub plan_id: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    pub snapshot_id: Option<String>,
    pub removed: usize,
    /// Fichiers encore verrouillés par un autre programme.
    pub locked: Vec<String>,
    pub notes: Vec<String>,
}

// ── Ce qui appartient à LiveSetup ───────────────────────────────────────────

/// Nom de profil (`LiveSetup_<style>`) ou de collection (`…​.json`) que l'injection peut avoir écrit.
fn own_leaf(name: &str) -> bool {
    name.strip_prefix("LiveSetup_").is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
}

fn has_marker(profile_dir: &Path) -> bool {
    fs::read(profile_dir.join(MARKER_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .is_some_and(|v| v["generator"] == "LiveSetup")
}

#[derive(Default)]
struct Owned {
    /// Dossiers de profils présents.
    dirs: BTreeSet<String>,
    /// Fichiers `.json` de collections présents.
    files: BTreeSet<String>,
}

/// Même règle que l'injection : registre, ou marque dans le profil (qui vaut aussi pour la collection
/// du même nom). Un profil « LiveSetup_x » sans marque n'est pas à nous.
fn owned(obs: &ObsPaths, app: &AppPaths) -> Owned {
    let reg = OwnedRegistry::load(app);
    let mut o = Owned::default();
    for (d, _) in obs.list_profiles() {
        if own_leaf(&d) && (reg.profile_dirs.contains(&d) || has_marker(&obs.profiles_dir.join(&d))) {
            o.dirs.insert(d);
        }
    }
    for (f, _) in obs.list_collections() {
        let stem = f.trim_end_matches(".json");
        if own_leaf(stem) && (reg.collection_files.contains(&f) || o.dirs.contains(stem)) {
            o.files.insert(f);
        }
    }
    o
}

fn selection_of(path: &Path) -> Option<ActiveSelection> {
    let doc = IniDoc::parse(&util::read_text_lossy(path).ok()?);
    let get = |k: &str| doc.get("Basic", k).filter(|v| !v.is_empty());
    let s = ActiveSelection {
        profile: get("Profile"),
        profile_dir: get("ProfileDir"),
        scene_collection: get("SceneCollection"),
        scene_collection_file: get("SceneCollectionFile"),
        source_file: None,
    };
    (s.profile_dir.is_some() || s.scene_collection_file.is_some()).then_some(s)
}

fn with_json(f: &str) -> String {
    if f.ends_with(".json") { f.to_string() } else { format!("{f}.json") }
}

/// Sélection à écrire si OBS est réglé sur un profil ou une collection qui va disparaître : celle
/// d'avant LiveSetup (plus ancienne sauvegarde) si elle existe encore, sinon la première qui reste,
/// sinon un nom neuf qu'OBS créera vide.
fn next_selection(obs: &ObsPaths, app: &AppPaths, own: &Owned) -> Option<ActiveSelection> {
    let now = obs.active_selection();
    let file = now.scene_collection_file.as_deref().map(with_json);
    let lost_profile = now.profile_dir.as_deref().is_some_and(|d| own.dirs.contains(d));
    let lost_scenes = file.as_deref().is_some_and(|f| own.files.contains(f));
    if !lost_profile && !lost_scenes {
        return None;
    }
    // OBS vient de s'ouvrir : `user.ini` peut encore nommer un élément qu'il n'a jamais écrit.
    let lost_profile = lost_profile || now.profile_dir.as_deref().is_some_and(|d| !obs.profiles_dir.join(d).is_dir());
    let lost_scenes = lost_scenes || file.as_deref().is_some_and(|f| !obs.scenes_dir.join(f).is_file());
    let store = SnapshotStore::new(app);
    let before: Vec<ActiveSelection> = store
        .list()
        .iter()
        .rev()
        .filter_map(|m| ["user.ini", "global.ini"].iter().find_map(|k| selection_of(&app.snapshots_dir().join(&m.id).join(k))))
        .collect();
    let mut next = now.clone();
    if lost_profile {
        let left: Vec<(String, String)> = obs
            .list_profiles()
            .into_iter()
            .filter(|(d, _)| !own.dirs.contains(d) && obs.profiles_dir.join(d).join("basic.ini").is_file())
            .map(|(d, n)| (n.unwrap_or_else(|| d.clone()), d))
            .collect();
        let old = before.iter().filter_map(|s| s.profile_dir.as_ref()).find_map(|d| left.iter().find(|(_, x)| x == d));
        let (name, dir) = old.or(left.first()).cloned().unwrap_or((FRESH.0.into(), FRESH.1.into()));
        next.profile = Some(name);
        next.profile_dir = Some(dir);
    }
    if lost_scenes {
        let left: Vec<(String, String)> = obs.list_collections().into_iter().filter(|(f, _)| !own.files.contains(f)).filter_map(|(f, n)| Some((n?, f))).collect();
        let old = before.iter().filter_map(|s| s.scene_collection_file.as_deref().map(with_json)).find_map(|f| left.iter().find(|(_, x)| *x == f));
        let (name, f) = old.or(left.first()).cloned().unwrap_or((FRESH.0.into(), format!("{}.json", FRESH.1)));
        next.scene_collection = Some(name);
        // OBS 33 écrit l'extension, les versions plus anciennes non : on garde sa forme.
        let bare = now.scene_collection_file.as_deref().is_some_and(|x| !x.ends_with(".json"));
        next.scene_collection_file = Some(if bare { f.trim_end_matches(".json").to_string() } else { f });
    }
    Some(next)
}

/// Collections de l'utilisateur qui affichent un overlay de LiveSetup : elles resteront, mais ces
/// sources deviendront vides.
fn foreign_users_of_overlays(obs: &ObsPaths, app: &AppPaths, own: &Owned) -> Vec<String> {
    let needle = format!("{}/", util::to_obs_path(&app.overlays_dir()).trim_end_matches('/')).to_lowercase();
    obs.list_collections()
        .into_iter()
        .filter(|(f, _)| !own.files.contains(f))
        .filter(|(f, _)| util::read_text_lossy(&obs.scenes_dir.join(f)).is_ok_and(|t| t.replace("\\\\", "/").replace("\\/", "/").to_lowercase().contains(&needle)))
        .map(|(f, n)| n.unwrap_or(f))
        .collect()
}

// ── Résumé ──────────────────────────────────────────────────────────────────

fn measure(p: &Path) -> (usize, u64) {
    let Ok(m) = fs::symlink_metadata(p) else { return (0, 0) };
    if m.is_file() {
        return (1, m.len());
    }
    if !m.is_dir() {
        return (1, 0); // lien : retiré, jamais suivi
    }
    let files = util::walk_files(p).unwrap_or_default();
    let bytes = files.iter().filter_map(|f| fs::metadata(p.join(f)).ok()).map(|m| m.len()).sum();
    (files.len(), bytes)
}

const SETTINGS: &str = "Réglages, pseudo, réseaux, nom affiché, photo et thème Jour / Nuit";
const KEYS: &str = "Clés de stream et liens d'alertes enregistrés (chiffrés sur ce PC)";
const BACKUPS: &str = "Historique : sauvegardes de ton OBS";
const OVERLAYS: &str = "Overlays générés (écrans, cadres, chat, alertes)";
const TOOLS: &str = "Outils du multistream téléchargés (à retélécharger ensuite)";
const STYLES: &str = "Styles personnels ajoutés à la main";
const REST: &str = "Journaux, progression du guide et fichiers temporaires";
const WINDOW: &str = "Cache de la fenêtre (WebView)";

/// Groupe affiché pour un élément du dossier de données (`true`) ou d'état (`false`).
fn group(data: bool, name: &str) -> &'static str {
    match (data, name) {
        (true, "overlays") => OVERLAYS,
        (true, "bin" | "downloads" | "vps-relay") => TOOLS,
        (true, "presets") => STYLES,
        (true, "OBS Vertical.cmd" | "Dual-Preview.md" | "auto_context.json") => REST,
        (true, _) => SETTINGS,
        (false, "secrets") => KEYS,
        (false, "snapshots") => BACKUPS,
        (false, _) => REST,
    }
}

fn children(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect()
}
fn leaf(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}
/// Dossiers temporaires créés par LiveSetup (test de connexion interrompu).
fn temp_dirs(temp: &Path) -> Vec<PathBuf> {
    children(temp).into_iter().filter(|p| leaf(p).starts_with("livesetup-up-")).collect()
}

fn livesetup_items(app: &AppPaths, webview: Option<&Path>, temp: &Path) -> Vec<Item> {
    let mut items: Vec<Item> = [SETTINGS, KEYS, BACKUPS, OVERLAYS, TOOLS, STYLES, REST, WINDOW].iter().map(|l| Item { label: l.to_string(), ..Default::default() }).collect();
    let mut add = |label: &str, (n, bytes): (usize, u64)| {
        if let Some(i) = items.iter_mut().find(|i| i.label == label) {
            i.count += n;
            i.bytes += bytes;
        }
    };
    for (data, root) in [(true, &app.data_dir), (false, &app.state_dir)] {
        for p in children(root) {
            let g = group(data, &leaf(&p));
            let m = measure(&p);
            // L'historique se compte en sauvegardes, pas en fichiers.
            add(g, if g == BACKUPS { (children(&p).len(), m.1) } else { m });
        }
    }
    for p in temp_dirs(temp) {
        add(REST, measure(&p));
    }
    if let Some(w) = webview {
        let (n, b) = measure(&w.join(WEBVIEW_DATA));
        add(WINDOW, (n.min(1), b));
    }
    items.retain(|i| i.count > 0);
    items
}

/// `webview` : dossier de données de la fenêtre (contient [`WEBVIEW_DATA`]).
pub fn preview(scope: Scope, obs: Option<&ObsPaths>, app: &AppPaths, webview: Option<&Path>) -> Result<Preview> {
    if !scope.obs && !scope.livesetup {
        return Err(Error::Other("coche au moins une case".into()));
    }
    let (mut warnings, mut kept) = (Vec::new(), Vec::new());
    let own = obs.map(|o| owned(o, app)).unwrap_or_default();
    let mut part = None;
    if scope.obs {
        let o = obs.ok_or_else(|| Error::NotFound("la configuration d'OBS (OBS n'est pas installé, ou n'a jamais été ouvert)".into()))?;
        let name = |list: Vec<(String, Option<String>)>, own: &BTreeSet<String>| -> Vec<String> { list.into_iter().filter(|(f, _)| own.contains(f)).map(|(f, n)| n.unwrap_or(f)).collect() };
        let next = next_selection(o, app, &own);
        let p = ObsPart {
            profiles: name(o.list_profiles(), &own.dirs),
            collections: name(o.list_collections(), &own.files),
            with_stream_settings: own.dirs.iter().filter(|d| o.profiles_dir.join(d).join("service.json").is_file()).count(),
            next_profile: next.as_ref().and_then(|n| n.profile.clone()),
            next_collection: next.as_ref().and_then(|n| n.scene_collection.clone()),
        };
        if !p.collections.is_empty() {
            warnings.push("Les scènes et sources que tu as ajoutées toi-même dans ces collections disparaissent avec elles.".into());
        }
        if p.with_stream_settings > 0 {
            warnings.push("La clé de stream enregistrée dans ces profils OBS est effacée : tu devras la recoller.".into());
        }
        part = Some(p);
        kept.push("Tes autres profils, collections et réglages d'OBS".into());
        kept.push("OBS lui-même, ses plugins et tes vidéos enregistrées".into());
    }
    let mut items = Vec::new();
    if scope.livesetup {
        items = livesetup_items(app, webview, &std::env::temp_dir());
        if items.iter().any(|i| i.label == BACKUPS) {
            warnings.push("Les sauvegardes sont effacées aussi : tu ne pourras plus revenir à ton OBS d'avant LiveSetup.".into());
        }
        if !scope.obs {
            if !own.files.is_empty() {
                warnings.push("OBS garde les scènes de LiveSetup, mais leurs overlays deviennent vides. Coche aussi « Réinitialiser OBS » pour les retirer.".into());
            }
            kept.push("OBS : ses profils, ses scènes et la clé de stream qu'il a enregistrée".into());
        }
        kept.push("Les fichiers « .livesetup » que tu as exportés dans Documents".into());
        kept.push("L'application LiveSetup elle-même".into());
    }
    if let Some(o) = obs {
        for c in foreign_users_of_overlays(o, app, &own) {
            warnings.push(format!("Ta collection « {c} » utilise des overlays de LiveSetup : ils deviendront vides."));
        }
    }
    let plan_id = plan_id(scope, &own, &part, &warnings);
    Ok(Preview {
        scope,
        obs: part,
        livesetup: items,
        warnings,
        kept,
        reversible: !scope.livesetup,
        phrase: scope.livesetup.then_some(PHRASE),
        plan_id,
    })
}

/// Tailles exclues : un journal qui grandit ne doit pas invalider le résumé lu par l'utilisateur.
fn plan_id(scope: Scope, own: &Owned, part: &Option<ObsPart>, warnings: &[String]) -> String {
    let v = serde_json::json!([scope, own.dirs, own.files, part, warnings]);
    util::sha256_hex(v.to_string().as_bytes())[..16].to_string()
}

// ── Suppressions ────────────────────────────────────────────────────────────

/// Supprime un fichier, un dossier, ou un lien **sans le suivre**.
fn delete(p: &Path) -> std::io::Result<()> {
    let m = match fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        r => r?,
    };
    util::retry_io(|| {
        if m.file_type().is_symlink() {
            // Lien vers un dossier ou jonction : `remove_dir` retire le lien, jamais sa cible.
            fs::remove_dir(p).or_else(|_| fs::remove_file(p))
        } else if m.is_dir() {
            fs::remove_dir_all(p)
        } else {
            fs::remove_file(p)
        }
    })
}

/// Éléments écartés par simple renommage, avant toute suppression : si l'un d'eux est tenu ouvert par
/// un autre programme, les précédents reprennent leur nom et rien n'a été perdu.
#[derive(Default)]
struct Aside(Vec<(PathBuf, PathBuf)>);

impl Aside {
    fn take(&mut self, p: &Path) -> Result<()> {
        if fs::symlink_metadata(p).is_ok() {
            // `.ls-trash-…` est nettoyé à la prochaine occasion, même après une coupure.
            let trash = p.with_file_name(format!(".ls-trash-{}", util::short_id()));
            util::rename(p, &trash).ctx(p)?;
            self.0.push((p.to_path_buf(), trash));
        }
        Ok(())
    }
    /// Remet tout en place, dans l'ordre inverse. `false` : au moins un élément n'a pas pu l'être.
    fn put_back(self) -> bool {
        let mut ok = true;
        for (from, trash) in self.0.iter().rev() {
            ok &= util::rename(trash, from).is_ok();
        }
        ok
    }
    /// Efface. Renvoie le nom d'origine de ce qui est resté verrouillé.
    fn erase(self) -> Vec<String> {
        self.0.iter().filter(|(_, trash)| delete(trash).is_err()).map(|(from, _)| leaf(from)).collect()
    }
}

/// Vider un dossier de données qui contient le programme effacerait LiveSetup lui-même.
fn holds_program(data: &Path, exe: &Path) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    low(exe).starts_with(low(data))
}

/// Une racine n'est vidée que si c'est bien un dossier de LiveSetup : chemin absolu, nom attendu,
/// jamais à la racine d'un disque, jamais un lien, et sans la configuration d'OBS dedans.
fn own_root(p: &Path, obs: Option<&ObsPaths>) -> Result<()> {
    let name_ok = ["LiveSetup", "data", "state"].contains(&leaf(p).as_str());
    let deep = p.parent().is_some_and(|d| d.parent().is_some());
    let link = fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    let holds_obs = obs.is_some_and(|o| [&o.config_dir, &o.profiles_dir, &o.scenes_dir].iter().any(|d| d.starts_with(p)));
    if holds_program(p, &std::env::current_exe().unwrap_or_default()) {
        return Err(Error::Other(format!("LiveSetup est rangé dans son dossier de données ({}) : déplace le programme ailleurs, puis réessaie. Rien n'a été effacé", p.display())));
    }
    if p.is_absolute() && name_ok && deep && !link && !holds_obs {
        return Ok(());
    }
    Err(Error::Other(format!("dossier de données inattendu ({}) : rien n'a été effacé", p.display())))
}

/// OBS remis à l'état d'avant LiveSetup. Tout ou rien : un échec remet chaque élément à sa place, et
/// une sauvegarde complète est prise avant.
pub fn reset_obs(obs: &ObsPaths, app: &AppPaths, guard: &dyn Fn() -> Result<()>) -> Result<Outcome> {
    app.ensure()?;
    let _lock = OpLock::acquire(app)?;
    guard()?;
    let store = SnapshotStore::new(app);
    let mut out = Outcome::default();
    if store.pending() {
        out.notes.extend(store.recover()?);
    }
    for d in [&obs.profiles_dir, &obs.scenes_dir, &app.data_dir] {
        out.notes.extend(util::sweep_leftovers(d));
    }
    let own = owned(obs, app);
    let snap = store.create(&backup::obs_targets(obs, app), "avant réinitialisation d'OBS", None)?;
    let mut aside = Aside::default();
    let selection = fs::read(&obs.user_ini).ok();
    // La sélection d'abord : après une coupure, OBS s'ouvre sur un profil qui existe.
    let r = (|| -> Result<()> {
        if let Some(next) = next_selection(obs, app, &own) {
            if obs.active_selection().source_file.as_deref() == Some(obs.user_ini.as_path()) {
                dual::write_selection(obs, &next)?;
            } else {
                // OBS < 31 range la sélection dans global.ini, que LiveSetup n'écrit jamais.
                out.notes.push("Au prochain lancement, choisis ton profil et ta collection dans OBS (menus Profil et Collection de scènes).".into());
            }
        }
        if let Err(e) = crate::obs::docks::apply(obs, &crate::obs::docks::ChatDock::Remove) {
            out.notes.push(format!("fenêtre « Chat Twitch » à retirer dans OBS (menu Docks) : {e}"));
        }
        for d in &own.dirs {
            aside.take(&obs.profiles_dir.join(d))?;
        }
        for f in &own.files {
            aside.take(&obs.scenes_dir.join(f))?;
            // Copies qu'OBS garde à côté : « <fichier>.json.bak »…
            for p in children(&obs.scenes_dir).into_iter().filter(|p| leaf(p).starts_with(&format!("{f}."))) {
                aside.take(&p)?;
            }
        }
        for p in [app.overlays_dir(), app.auto_context_file(), dual::launcher_path(app), app.data_dir.join("Dual-Preview.md"), app.owned_registry(), obs.user_ini.with_extension("ini.livesetup-bak")] {
            aside.take(&p)?;
        }
        Ok(())
    })();
    if let Err(e) = r {
        let back = aside.put_back() && selection.is_none_or(|s| util::write_atomic(&obs.user_ini, &s).is_ok());
        return Err(Error::Other(if back {
            format!("OBS n'a pas été réinitialisé, tout a été remis en place. Ferme les programmes qui utilisent OBS, puis réessaie ({e})")
        } else {
            format!("réinitialisation d'OBS interrompue ({e}). Restaure la sauvegarde {} avec « Aide », puis « Revenir en arrière »", snap.id)
        }));
    }
    out.locked = aside.erase();
    out.removed = own.dirs.len() + own.files.len();
    out.snapshot_id = Some(snap.id);
    Ok(out)
}

/// Efface toutes les données de LiveSetup (OBS fermé, daemon et relais arrêtés par l'appelant).
/// Un fichier verrouillé n'arrête pas l'opération : il est signalé, et repris par [`sweep`].
pub fn reset_livesetup(obs: Option<&ObsPaths>, app: &AppPaths, guard: &dyn Fn() -> Result<()>) -> Result<Outcome> {
    for r in [&app.data_dir, &app.state_dir] {
        own_root(r, obs)?;
    }
    app.ensure()?;
    let lock = OpLock::acquire(app)?;
    guard()?;
    // Restauration d'OBS interrompue : la finir d'abord, sinon le journal effacé emporterait le seul
    // moyen de remettre les fichiers d'OBS à leur place.
    let store = SnapshotStore::new(app);
    let mut out = Outcome::default();
    if store.pending() {
        out.notes.extend(store.recover()?);
    }
    empty(app, &std::env::temp_dir(), &mut out);
    drop(lock);
    sweep(obs, app)?;
    Ok(out)
}

const LOCK_FILE: &str = "operation.lock";

fn empty(app: &AppPaths, temp: &Path, out: &mut Outcome) {
    let mut all: Vec<PathBuf> = [&app.data_dir, &app.state_dir].iter().flat_map(|r| children(r)).filter(|p| leaf(p) != LOCK_FILE).collect();
    all.extend(temp_dirs(temp));
    for p in all {
        let (n, _) = measure(&p);
        match delete(&p) {
            Ok(()) => out.removed += n,
            Err(_) => out.locked.push(leaf(&p)),
        }
    }
}

/// Dernier passage, juste avant le redémarrage : verrou d'opération, dossiers recréés vides par
/// l'interface encore ouverte, fichiers libérés entre-temps. Renvoie ce qui reste.
pub fn sweep(obs: Option<&ObsPaths>, app: &AppPaths) -> Result<usize> {
    let mut left = 0;
    for r in [&app.data_dir, &app.state_dir] {
        own_root(r, obs)?;
        left += children(r).iter().filter(|p| delete(p).is_err()).count();
        let _ = fs::remove_dir(r); // seulement s'il est vide
    }
    Ok(left)
}

// ── Cache de la fenêtre (WebView2) ──────────────────────────────────────────

/// Sous-dossier où WebView2 range tout : cache, stockage local, session.
pub const WEBVIEW_DATA: &str = "EBWebView";
const PURGE_MARK: &str = "livesetup-purge";

/// La fenêtre ouverte verrouille son propre cache : la demande est notée ici et exécutée au
/// lancement suivant, avant l'ouverture de la fenêtre.
pub fn request_webview_purge(dir: &Path) -> Result<()> {
    util::write_atomic(&dir.join(PURGE_MARK), b"purge")
}

/// `true` : purge faite. La marque ne disparaît qu'une fois le cache réellement effacé.
pub fn purge_webview(dir: &Path, wait: std::time::Duration) -> bool {
    let mark = dir.join(PURGE_MARK);
    if !mark.is_file() {
        return false;
    }
    let data = dir.join(WEBVIEW_DATA);
    let start = std::time::Instant::now();
    loop {
        // Renommer d'abord : refusé tant que l'ancienne fenêtre finit de se fermer, jamais à moitié.
        let gone = fs::symlink_metadata(&data).is_err();
        if gone || fs::rename(&data, dir.join(format!(".ls-trash-{}", util::short_id()))).is_ok() {
            break;
        }
        if start.elapsed() > wait {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    let done = children(dir).iter().filter(|p| leaf(p).starts_with(".ls-trash-")).all(|p| delete(p).is_ok());
    if done {
        let _ = fs::remove_file(&mark);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Bench {
        root: PathBuf,
        obs: ObsPaths,
        app: AppPaths,
    }
    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
    const OBS: Scope = Scope { obs: true, livesetup: false };
    const LIVESETUP: Scope = Scope { obs: false, livesetup: true };
    const BOTH: Scope = Scope { obs: true, livesetup: true };
    const GLOBAL: &str = "[General]\nMaxLogs=10\n[Locations]\n; à moi\n";

    fn put(p: PathBuf, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }
    fn user_ini(p: &str, c: &str) -> String {
        format!("[General]\nConfirmOnExit=true\n\n[Basic]\nProfile=LiveSetup - X\nProfileDir={p}\nSceneCollection=LiveSetup - X\nSceneCollectionFile={c}\nConfigOnNewProfile=true\n\n[BasicWindow]\nDockState=AAAA/wAAAAD9\n")
    }

    /// OBS avec deux profils à l'utilisateur, deux à LiveSetup, et un faux ami « LiveSetup_perso ».
    fn bench() -> Bench {
        let root = std::env::temp_dir().join(format!("ls-reset-{}", util::short_id()));
        let cfg = root.join("obs-studio");
        let (pr, sc) = (cfg.join("basic/profiles"), cfg.join("basic/scenes"));
        for (d, n) in [("AAA", "AAA"), ("Mes_streams", "Mes streams"), ("LiveSetup_lets-play", "LiveSetup - Lets Play"), ("LiveSetup_lets-play-vertical", "LiveSetup - Lets Play 9:16"), ("LiveSetup_perso", "A moi")] {
            put(pr.join(d).join("basic.ini"), &format!("[General]\nName={n}\n"));
            put(pr.join(d).join("service.json"), r#"{"settings":{"key":"FAUSSE-CLE"}}"#);
            put(sc.join(format!("{d}.json")), &format!(r#"{{"name":"{n}","sources":[]}}"#));
        }
        put(pr.join("LiveSetup_lets-play").join(MARKER_FILE), r#"{"generator":"LiveSetup"}"#);
        put(sc.join("LiveSetup_lets-play.json.bak"), "{}");
        put(cfg.join("global.ini"), GLOBAL);
        put(cfg.join("user.ini"), &user_ini("LiveSetup_lets-play", "LiveSetup_lets-play.json"));
        put(cfg.join("plugin_config/vertical-canvas/config.json"), "{}");
        let app = AppPaths::at(&root.join("home"));
        put(app.owned_registry(), r#"{"profile_dirs":["LiveSetup_lets-play-vertical","../../evil","Mes_streams"],"collection_files":["LiveSetup_lets-play-vertical.json","Mes_streams.json"]}"#);
        put(app.overlays_dir().join("lets-play/chat.html"), "<html>");
        put(app.auto_context_file(), "{}");
        put(app.config_file(), "calibrated = true\n");
        put(app.data_dir.join("profile/avatar.webp"), "x");
        put(app.data_dir.join("bin/ffmpeg.exe"), "x");
        put(app.secrets_dir().join("twitch.dpapi"), "x");
        put(app.state_dir.join("daemon.log"), "x");
        Bench { obs: ObsPaths::from_config_dir(cfg, false), app, root }
    }
    fn tree(d: &Path) -> Vec<(String, Vec<u8>)> {
        util::walk_files(d).unwrap().into_iter().map(|p| (util::rel_to_slash(&p), fs::read(d.join(&p)).unwrap())).collect()
    }
    fn ok() -> Result<()> {
        Ok(())
    }

    #[test]
    fn obs_reset_removes_only_what_livesetup_created() {
        let b = bench();
        crate::obs::docks::apply(&b.obs, &crate::obs::docks::ChatDock::Show("lunaa".into())).unwrap();
        let user: Vec<_> = tree(&b.obs.config_dir).into_iter().filter(|(p, _)| !p.contains("LiveSetup_lets-play") && p != "user.ini").collect();
        let p = preview(OBS, Some(&b.obs), &b.app, None).unwrap();
        let part = p.obs.as_ref().unwrap();
        assert_eq!(part.profiles, ["LiveSetup - Lets Play", "LiveSetup - Lets Play 9:16"]);
        assert_eq!((part.collections.len(), part.with_stream_settings), (2, 2));
        assert_eq!(part.next_profile.as_deref(), Some("AAA"));
        assert!(p.reversible && p.phrase.is_none() && p.livesetup.is_empty());

        let out = reset_obs(&b.obs, &b.app, &ok).unwrap();
        assert_eq!(out.removed, 4);
        let left: Vec<_> = tree(&b.obs.config_dir).into_iter().filter(|(p, _)| p != "user.ini").collect();
        assert_eq!(left, user, "le reste d'OBS est identique octet pour octet");
        assert!(b.obs.profiles_dir.join("LiveSetup_perso").exists(), "sans marque : pas à nous");
        assert_eq!(fs::read_to_string(&b.obs.global_ini).unwrap(), GLOBAL);
        // user.ini : les 4 lignes de sélection et la fenêtre du chat, rien d'autre.
        let now = fs::read_to_string(&b.obs.user_ini).unwrap().replace("ExtraBrowserDocks=[]\n", "").replace("ExtraBrowserDocks=[]\r\n", "");
        assert_eq!(now, user_ini("AAA", "AAA.json").replace("LiveSetup - X", "AAA"));
        assert!(!b.app.overlays_dir().exists() && !b.app.auto_context_file().exists() && !b.app.owned_registry().exists());
        assert!(b.app.config_file().exists() && b.app.secrets_dir().join("twitch.dpapi").exists(), "LiveSetup garde ses réglages");

        // Réversible depuis l'Historique.
        SnapshotStore::new(&b.app).with_targets(backup::obs_targets(&b.obs, &b.app)).restore(out.snapshot_id.as_deref().unwrap(), &ok).unwrap();
        assert!(b.obs.profiles_dir.join("LiveSetup_lets-play/service.json").exists() && b.app.overlays_dir().join("lets-play/chat.html").exists());
    }

    #[test]
    fn selection_returns_to_the_one_before_livesetup() {
        let b = bench();
        // Sauvegarde prise par la première injection : l'utilisateur était sur « Mes streams ».
        let live = fs::read(&b.obs.user_ini).unwrap();
        fs::write(&b.obs.user_ini, user_ini("Mes_streams", "Mes_streams")).unwrap();
        SnapshotStore::new(&b.app).create(&backup::obs_targets(&b.obs, &b.app), "avant injection", None).unwrap();
        fs::write(&b.obs.user_ini, live).unwrap();
        reset_obs(&b.obs, &b.app, &ok).unwrap();
        let s = b.obs.active_selection();
        assert_eq!((s.profile.as_deref(), s.profile_dir.as_deref()), (Some("Mes streams"), Some("Mes_streams")));
        assert_eq!((s.scene_collection.as_deref(), s.scene_collection_file.as_deref()), (Some("Mes streams"), Some("Mes_streams.json")));
    }

    #[test]
    fn a_selection_that_does_not_exist_is_replaced_too() {
        let b = bench();
        fs::write(&b.obs.user_ini, user_ini("LiveSetup_lets-play", "Sans_nom.json")).unwrap();
        let p = preview(OBS, Some(&b.obs), &b.app, None).unwrap().obs.unwrap();
        assert_eq!((p.next_profile.as_deref(), p.next_collection.as_deref()), (Some("AAA"), Some("AAA")));
    }

    #[test]
    fn users_own_selection_is_left_alone() {
        let b = bench();
        fs::write(&b.obs.user_ini, user_ini("Mes_streams", "Mes_streams.json")).unwrap();
        let before = fs::read(&b.obs.user_ini).unwrap();
        assert!(preview(OBS, Some(&b.obs), &b.app, None).unwrap().obs.unwrap().next_profile.is_none());
        reset_obs(&b.obs, &b.app, &ok).unwrap();
        assert_eq!(fs::read(&b.obs.user_ini).unwrap(), before);
    }

    #[test]
    fn nothing_changes_while_obs_is_open_or_when_a_step_fails() {
        let b = bench();
        let before = (tree(&b.obs.config_dir), tree(&b.app.data_dir));
        let open = || Err(Error::ObsRunning(vec![1]));
        assert!(reset_obs(&b.obs, &b.app, &open).is_err());
        assert!(reset_livesetup(Some(&b.obs), &b.app, &open).is_err());
        assert_eq!(before, (tree(&b.obs.config_dir), tree(&b.app.data_dir)));
        // Un fichier du profil tenu ouvert par un autre programme : tout revient en place.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = b.obs.profiles_dir.join("LiveSetup_lets-play/basic.ini");
            let f = fs::OpenOptions::new().read(true).share_mode(1).open(&held).unwrap();
            let r = reset_obs(&b.obs, &b.app, &ok);
            drop(f);
            assert!(r.unwrap_err().to_string().contains("tout a été remis en place"));
            let now: Vec<_> = tree(&b.obs.config_dir).into_iter().filter(|(p, _)| !p.ends_with("livesetup-bak")).collect();
            assert_eq!(before.0, now, "OBS identique octet pour octet");
            assert_eq!(before.1, tree(&b.app.data_dir));
        }
    }

    #[test]
    fn livesetup_reset_leaves_nothing_and_does_not_touch_obs() {
        let b = bench();
        let obs = tree(&b.obs.config_dir);
        let p = preview(LIVESETUP, Some(&b.obs), &b.app, None).unwrap();
        assert!(!p.reversible && p.phrase == Some(PHRASE) && p.obs.is_none());
        assert!(p.warnings.iter().any(|w| w.contains("overlays deviennent vides")), "{:?}", p.warnings);
        for l in [SETTINGS, KEYS, OVERLAYS, TOOLS] {
            assert!(p.livesetup.iter().any(|i| i.label == l), "{l}");
        }
        let out = reset_livesetup(Some(&b.obs), &b.app, &ok).unwrap();
        assert!(out.locked.is_empty());
        assert!(!b.app.data_dir.exists() && !b.app.state_dir.exists(), "aucun résidu");
        assert_eq!(tree(&b.obs.config_dir), obs);
        // Relance à froid : état neuf, sans erreur.
        b.app.ensure().unwrap();
        assert_eq!(crate::config::UserConfig::load(&b.app.config_file()).unwrap(), Default::default());
        assert!(crate::profile::load_avatar(&b.app).is_none() && SnapshotStore::new(&b.app).list().is_empty());
    }

    #[test]
    fn full_reset_then_a_second_one_is_harmless() {
        let b = bench();
        assert!(preview(BOTH, Some(&b.obs), &b.app, None).unwrap().phrase.is_some());
        for _ in 0..2 {
            reset_obs(&b.obs, &b.app, &ok).unwrap();
            reset_livesetup(Some(&b.obs), &b.app, &ok).unwrap();
        }
        assert!(!b.app.state_dir.exists());
        let p = preview(BOTH, Some(&b.obs), &b.app, None).unwrap();
        assert!(p.obs.unwrap().profiles.is_empty() && p.livesetup.is_empty());
    }

    #[test]
    fn an_interrupted_restore_is_finished_before_its_journal_is_erased() {
        let b = bench();
        let scenes = &b.obs.scenes_dir;
        let old = scenes.with_file_name(".ls-old-scenes-1");
        fs::rename(scenes, &old).unwrap();
        let j = serde_json::json!({"snapshot_id":"x","committed":false,"steps":[{"target":scenes,"old":old,"staging":null,"done":false,"had_target":true}]});
        fs::write(b.app.journal_file(), j.to_string()).unwrap();
        reset_livesetup(Some(&b.obs), &b.app, &ok).unwrap();
        assert!(scenes.join("Mes_streams.json").exists(), "les scènes de l'utilisateur sont revenues");
    }

    #[test]
    fn a_data_folder_holding_the_program_is_refused() {
        let data = Path::new(r"C:\Users\x\AppData\Local\LiveSetup");
        assert!(holds_program(data, Path::new(r"c:\users\X\appdata\local\livesetup\LiveSetup.exe")));
        assert!(holds_program(data, Path::new(r"C:\Users\x\AppData\Local\LiveSetup\app\LiveSetup.exe")));
        assert!(!holds_program(data, Path::new(r"C:\Users\x\AppData\Local\Programs\LiveSetup\LiveSetup.exe")));
        assert!(!holds_program(data, Path::new(r"C:\Users\x\AppData\Local\LiveSetup2\LiveSetup.exe")));
        assert!(!holds_program(data, Path::new("")));
    }

    #[test]
    fn deletion_never_leaves_its_folders() {
        let b = bench();
        // Racines refusées.
        for bad in [r"C:\data", r"C:\Users\x\Documents", "data", r"C:\"] {
            assert!(own_root(Path::new(bad), None).is_err(), "{bad}");
        }
        let around = AppPaths { data_dir: b.root.join("data"), state_dir: b.root.join("state") };
        fs::create_dir_all(around.data_dir.join("obs-studio")).unwrap();
        let inside = ObsPaths::from_config_dir(around.data_dir.join("obs-studio"), false);
        assert!(reset_livesetup(Some(&inside), &around, &ok).is_err());
        assert!(inside.config_dir.exists());
        // Une jonction posée dans le dossier de données est retirée, jamais suivie.
        #[cfg(windows)]
        {
            let precious = b.root.join("precieux");
            put(precious.join("photo.jpg"), "à garder");
            for link in [b.app.data_dir.join("lien"), b.app.overlays_dir().join("lien")] {
                let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&precious).output().unwrap().status.success();
                assert!(ok, "mklink /J");
            }
            reset_livesetup(Some(&b.obs), &b.app, &|| Ok(())).unwrap();
            assert_eq!(fs::read_to_string(precious.join("photo.jpg")).unwrap(), "à garder");
            assert!(!b.app.data_dir.exists());
        }
        for (n, good) in [("LiveSetup_lets-play", true), ("LiveSetup_", false), ("LiveSetup_../x", false), ("Mes_streams", false), ("LiveSetup_a.b", false)] {
            assert_eq!(own_leaf(n), good, "{n}");
        }
    }

    #[test]
    fn users_collection_showing_an_overlay_is_announced() {
        let b = bench();
        let url = util::to_obs_path(&b.app.overlays_dir().join("lets-play/chat.html"));
        fs::write(b.obs.scenes_dir.join("Mes_streams.json"), serde_json::json!({"name":"Mes streams","sources":[{"settings":{"local_file":url}}]}).to_string()).unwrap();
        for s in [OBS, LIVESETUP] {
            assert!(preview(s, Some(&b.obs), &b.app, None).unwrap().warnings.iter().any(|w| w.contains("« Mes streams »")));
        }
        // La liste a changé depuis le résumé : l'empreinte aussi.
        let a = preview(OBS, Some(&b.obs), &b.app, None).unwrap().plan_id;
        assert_eq!(a, preview(OBS, Some(&b.obs), &b.app, None).unwrap().plan_id);
        fs::remove_file(b.obs.scenes_dir.join("LiveSetup_lets-play.json")).unwrap();
        assert_ne!(a, preview(OBS, Some(&b.obs), &b.app, None).unwrap().plan_id);
        assert!(preview(Scope::default(), Some(&b.obs), &b.app, None).is_err());
    }

    #[test]
    fn webview_cache_is_purged_only_on_request() {
        let b = bench();
        let dir = b.root.join("fenetre");
        put(dir.join("EBWebView/Default/Local Storage/x"), "x");
        put(dir.join("autre.txt"), "à garder");
        let zero = std::time::Duration::ZERO;
        assert!(!purge_webview(&dir, zero) && dir.join(WEBVIEW_DATA).exists());
        request_webview_purge(&dir).unwrap();
        assert!(purge_webview(&dir, zero));
        assert_eq!(tree(&dir), vec![("autre.txt".to_string(), "à garder".as_bytes().to_vec())]);
        assert!(!purge_webview(&dir, zero), "une seule fois");
    }
}
