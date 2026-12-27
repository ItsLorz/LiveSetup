//! Détection (lecture seule) des plugins OBS utiles au Dual-Preview et au multistream.
//!
//! Emplacements cherchés (OBS 28+ sous Windows) :
//! - `%ProgramData%\obs-studio\plugins\<id>\bin\64bit\<id>.dll` (installateurs de plugins récents) ;
//! - `<installation OBS>\obs-plugins\64bit\<id>.dll` (emplacement historique) ;
//! - `<config OBS>\..\obs-studio\plugins\<id>\bin\64bit\<id>.dll` (dossier utilisateur).
//!   VERIFY(OBS) : chargement des plugins depuis le dossier utilisateur sous Windows (OBS 32+).
//!
//! Identifiants (nom de la DLL) :
//! - Aitum Vertical : `vertical-canvas` ✅ (buildspec.json du dépôt Aitum/obs-vertical-canvas,
//!   v1.6.9). Son installateur Windows (installer-Windows.iss.in) copie `obs-plugins\64bit\*`
//!   vers `%ProgramData%\obs-studio\plugins\vertical-canvas\` : la DLL peut donc y être à plat
//!   (`…\vertical-canvas\vertical-canvas.dll`) ou en `bin\64bit` (archive « programdata ») ;
//!   VERIFY(OBS) : chemin exact après installation. OBS ≥ 31 exigé par l'installateur.
//! - Multiple RTMP outputs : `obs-multi-rtmp` (VERIFY).
//!
//! Aucune configuration de plugin n'est lue ni écrite ici, ni copiée dans les snapshots :
//! `plugin_config/vertical-canvas/config.json` contient les clés de stream du 9:16. Seule exception,
//! ailleurs : `vertical::ensure_output` ajoute une sortie vide quand il n'y en a aucune.

use crate::paths::ObsPaths;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    VerticalDock,
    MultiRtmp,
}

pub struct KnownPlugin {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: PluginKind,
}

pub const KNOWN: &[KnownPlugin] = &[
    KnownPlugin { id: "vertical-canvas", name: "Aitum Vertical", kind: PluginKind::VerticalDock },
    KnownPlugin { id: "obs-multi-rtmp", name: "Multiple RTMP outputs (obs-multi-rtmp)", kind: PluginKind::MultiRtmp },
];

#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub kind: PluginKind,
    pub dll: PathBuf,
    pub dll_bytes: u64,
    /// Date de la DLL (secondes Unix) : repère de version, pas une garantie de compatibilité.
    pub modified_unix: u64,
    /// `plugin_config/<id>` présent (le plugin a déjà été utilisé).
    pub config_dir: Option<PathBuf>,
}

/// Dossiers de plugins candidats, du plus récent au plus ancien.
pub fn search_roots(install_dir: Option<&Path>, obs: Option<&ObsPaths>) -> Vec<(PathBuf, bool)> {
    // (racine, disposition « <id>\bin\64bit » ?)
    let mut v = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        v.push((PathBuf::from(pd).join("obs-studio").join("plugins"), true));
    }
    if let Some(o) = obs {
        v.push((o.config_dir.join("plugins"), true));
    }
    if let Some(i) = install_dir {
        v.push((i.join("obs-plugins").join("64bit"), false));
    }
    v
}

pub fn detect_in(roots: &[(PathBuf, bool)], obs: Option<&ObsPaths>) -> Vec<PluginInfo> {
    let mut out = Vec::new();
    for k in KNOWN {
        for (root, nested) in roots {
            let file = format!("{}.dll", k.id);
            let candidates = if *nested { vec![root.join(k.id).join("bin").join("64bit").join(&file), root.join(k.id).join(&file)] } else { vec![root.join(&file)] };
            let Some((dll, meta)) = candidates.into_iter().find_map(|p| std::fs::metadata(&p).ok().filter(|m| m.is_file()).map(|m| (p, m))) else { continue };
            let modified_unix = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            let config_dir = obs.map(|o| o.plugin_config_dir.join(k.id)).filter(|p| p.is_dir());
            out.push(PluginInfo { id: k.id.into(), name: k.name.into(), kind: k.kind, dll, dll_bytes: meta.len(), modified_unix, config_dir });
            break; // premier emplacement trouvé = celui chargé en priorité
        }
    }
    out
}

pub fn detect(install_dir: Option<&Path>, obs: Option<&ObsPaths>) -> Vec<PluginInfo> {
    detect_in(&search_roots(install_dir, obs), obs)
}

pub fn find(list: &[PluginInfo], kind: PluginKind) -> Option<&PluginInfo> {
    list.iter().find(|p| p.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_plugins_in_new_and_legacy_layouts() {
        let root = std::env::temp_dir().join(format!("ls-plug-{}", crate::util::short_id()));
        let pd = root.join("ProgramData/obs-studio/plugins");
        let legacy = root.join("obs/obs-plugins/64bit");
        fs::create_dir_all(pd.join("vertical-canvas/bin/64bit")).unwrap();
        fs::write(pd.join("vertical-canvas/bin/64bit/vertical-canvas.dll"), b"MZ").unwrap();
        // Disposition « à plat » de l'installateur Aitum : aussi reconnue.
        let flat = root.join("flat/plugins");
        fs::create_dir_all(flat.join("vertical-canvas")).unwrap();
        fs::write(flat.join("vertical-canvas/vertical-canvas.dll"), b"MZ!").unwrap();
        assert_eq!(detect_in(&[(flat.clone(), true)], None)[0].dll_bytes, 3);
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join("obs-multi-rtmp.dll"), b"MZ..").unwrap();
        let cfg = root.join("cfg/obs-studio");
        fs::create_dir_all(cfg.join("plugin_config/obs-multi-rtmp")).unwrap();
        let obs = ObsPaths::from_config_dir(cfg, false);

        let found = detect_in(&[(pd.clone(), true), (legacy.clone(), false)], Some(&obs));
        assert_eq!(found.len(), 2);
        let v = find(&found, PluginKind::VerticalDock).unwrap();
        assert_eq!(v.name, "Aitum Vertical");
        assert!(v.config_dir.is_none());
        let m = find(&found, PluginKind::MultiRtmp).unwrap();
        assert_eq!(m.dll_bytes, 4);
        assert!(m.config_dir.is_some());

        // Aucun plugin : liste vide (repli multi-instance côté Dual-Preview).
        assert!(detect_in(&[(root.join("vide"), true)], None).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
