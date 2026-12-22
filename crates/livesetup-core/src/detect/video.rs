//! Caméras **actuellement branchées**, énumérées comme OBS le fait (DirectShow, catégorie
//! « Video Input Device »), avec l'identifiant `video_device_id` que la source `dshow_input`
//! attend.
//!
//! Format de l'identifiant (plugin win-dshow d'OBS, `encode_dstr`) : `Nom:Chemin`, où dans le nom
//! comme dans le chemin `#` devient `#22` et `:` devient `#3A`.
//! ✅ vérifié (OBS 33.0.3, Logitech C920) : l'identifiant généré ici est identique, caractère
//! pour caractère, à celui qu'OBS écrit dans sa collection pour la même caméra.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct VideoDevice {
    /// Nom convivial (ex. « HD Pro Webcam C920 »).
    pub name: String,
    /// Identifiant au format OBS (`video_device_id`).
    pub obs_id: String,
    /// Caméra virtuelle (logicielle) : listée, mais jamais choisie automatiquement.
    pub is_virtual: bool,
}

/// Encodage OBS d'un segment d'identifiant (`#` → `#22`, `:` → `#3A`).
pub fn obs_encode(s: &str) -> String {
    s.replace('#', "#22").replace(':', "#3A")
}

pub fn obs_id(name: &str, path: &str) -> String {
    format!("{}:{}", obs_encode(name), obs_encode(path))
}

/// Nom de périphérique contenu dans un `video_device_id` OBS (partie avant le premier `:`).
pub fn name_of_obs_id(id: &str) -> String {
    id.split(':').next().unwrap_or_default().replace("#3A", ":").replace("#22", "#")
}

fn looks_virtual(name: &str, path: &str) -> bool {
    let n = name.to_ascii_lowercase();
    // Les caméras physiques (USB, PCI, Bluetooth) ont un chemin d'interface `\\?\…`.
    !path.starts_with(r"\\?\") || n.contains("virtual") || n.contains("obs-camera")
}

#[cfg(windows)]
pub fn detect() -> crate::error::Result<Vec<VideoDevice>> {
    use windows::core::{w, GUID, PCWSTR, BSTR, VARIANT};
    use windows::Win32::Media::DirectShow::ICreateDevEnum;
    use windows::Win32::System::Com::StructuredStorage::IPropertyBag;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IEnumMoniker, IMoniker, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};

    // CLSID publics de DirectShow (uuids.h), absents des métadonnées du crate `windows`.
    const CLSID_SYSTEM_DEVICE_ENUM: GUID = GUID::from_u128(0x62be5d10_60eb_11d0_bd3b_00a0c911ce86);
    const CLSID_VIDEO_INPUT_DEVICE_CATEGORY: GUID = GUID::from_u128(0x860bb310_5d01_11d0_bd3b_00a0c911ce86);

    let mut out = Vec::new();
    unsafe {
        // S_FALSE / RPC_E_CHANGED_MODE si COM est déjà initialisé sur ce thread : sans gravité.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let devenum: ICreateDevEnum = CoCreateInstance(&CLSID_SYSTEM_DEVICE_ENUM, None, CLSCTX_INPROC_SERVER)?;
        let mut monikers: Option<IEnumMoniker> = None;
        devenum.CreateClassEnumerator(&CLSID_VIDEO_INPUT_DEVICE_CATEGORY, &mut monikers, 0)?;
        // Catégorie vide : S_FALSE et aucun énumérateur.
        let Some(monikers) = monikers else { return Ok(out) };
        loop {
            let mut slot: [Option<IMoniker>; 1] = [None];
            let mut fetched = 0u32;
            if monikers.Next(&mut slot, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(m) = slot[0].take() else { break };
            let Ok(bag) = m.BindToStorage::<_, _, IPropertyBag>(None, None) else { continue };
            let read = |prop: PCWSTR| -> Option<String> {
                let mut v = VARIANT::default();
                bag.Read(prop, &mut v, None).ok()?;
                BSTR::try_from(&v).ok().map(|b| b.to_string()).filter(|s| !s.is_empty())
            };
            let Some(name) = read(w!("FriendlyName")) else { continue };
            let path = read(w!("DevicePath")).unwrap_or_default();
            let dev = VideoDevice { obs_id: obs_id(&name, &path), is_virtual: looks_virtual(&name, &path), name };
            if !out.iter().any(|d: &VideoDevice| d.obs_id == dev.obs_id) {
                out.push(dev);
            }
        }
    }
    // Caméras physiques d'abord.
    out.sort_by_key(|d| d.is_virtual);
    Ok(out)
}

#[cfg(not(windows))]
pub fn detect() -> crate::error::Result<Vec<VideoDevice>> {
    Ok(vec![])
}

/// Choix de la webcam à injecter :
/// 1. celle enregistrée par l'utilisateur si elle est branchée (ou si l'énumération est vide /
///    indisponible : on ne peut rien affirmer) ;
/// 2. sinon la première caméra physique branchée ;
/// 3. sinon une webcam déjà connue d'OBS.
///
/// Retourne (identifiant, remarque éventuelle pour le pré-vol).
pub fn choose(saved: Option<&str>, connected: &[VideoDevice], harvested: &[(String, String)]) -> (Option<String>, Option<String>) {
    let is_connected = |id: &str| {
        connected.iter().any(|d| d.obs_id.eq_ignore_ascii_case(id) || d.name == name_of_obs_id(id))
    };
    let physical = connected.iter().find(|d| !d.is_virtual);
    match saved {
        Some(id) if connected.is_empty() || is_connected(id) => {
            // Préfère l'identifiant fraîchement énuméré (chemin à jour) pour le même appareil.
            let fresh = connected.iter().find(|d| d.obs_id.eq_ignore_ascii_case(id) || d.name == name_of_obs_id(id));
            (Some(fresh.map(|d| d.obs_id.clone()).unwrap_or_else(|| id.to_string())), None)
        }
        Some(id) => match physical {
            Some(d) => (Some(d.obs_id.clone()), Some(format!("« {} » n'est pas branchée : « {} » sera utilisée", name_of_obs_id(id), d.name))),
            None => (Some(id.to_string()), Some(format!("« {} » n'est pas branchée", name_of_obs_id(id)))),
        },
        None => match physical {
            Some(d) => (Some(d.obs_id.clone()), None),
            None => (harvested.first().map(|(_, id)| id.clone()), None),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, path: &str) -> VideoDevice {
        VideoDevice { name: name.into(), obs_id: obs_id(name, path), is_virtual: looks_virtual(name, path) }
    }

    #[test]
    fn encodes_like_obs() {
        let id = obs_id("HD Pro Webcam C920", r"\\?\usb#vid_046d&pid_082d&mi_00#7&1a#0&0000#{65e8773d-8f56-11d0-a3b9-00a0c9223196}\global");
        assert_eq!(id, r"HD Pro Webcam C920:\\?\usb#22vid_046d&pid_082d&mi_00#227&1a#220&0000#22{65e8773d-8f56-11d0-a3b9-00a0c9223196}\global");
        assert_eq!(name_of_obs_id(&id), "HD Pro Webcam C920");
        assert_eq!(obs_encode("a:b#c"), "a#3Ab#22c");
    }

    #[test]
    fn prefers_saved_if_plugged_else_first_physical() {
        let c920 = dev("HD Pro Webcam C920", r"\\?\usb#vid_046d#1");
        let virt = dev("OBS Virtual Camera", "");
        let ugreen_saved = obs_id("UGREEN FineCam", r"\\?\usb#vid_2bdf#9");
        // enregistrée mais débranchée → C920, avec remarque
        let (id, note) = choose(Some(&ugreen_saved), &[virt.clone(), c920.clone()], &[]);
        assert_eq!(id.as_deref(), Some(c920.obs_id.as_str()));
        assert!(note.unwrap().contains("UGREEN"));
        // enregistrée et branchée → gardée
        assert_eq!(choose(Some(&c920.obs_id), std::slice::from_ref(&c920), &[]).0.as_deref(), Some(c920.obs_id.as_str()));
        // rien d'enregistré → jamais la caméra virtuelle
        assert_eq!(choose(None, std::slice::from_ref(&virt), &[("Webcam".into(), "X:y".into())]).0.as_deref(), Some("X:y"));
        assert_eq!(choose(None, &[virt, c920.clone()], &[]).0.as_deref(), Some(c920.obs_id.as_str()));
        // énumération indisponible → on garde l'enregistrée
        assert_eq!(choose(Some("A:b"), &[], &[]).0.as_deref(), Some("A:b"));
    }
}
