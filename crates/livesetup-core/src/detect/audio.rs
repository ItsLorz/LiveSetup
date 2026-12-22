//! Périphériques audio Windows via Core Audio (IMMDeviceEnumerator).
//!
//! ✅ L'ID d'endpoint (`IMMDevice::GetId`, ex. `{0.0.1.00000000}.{ebedb04f-…}`) est exactement
//! la valeur `device_id` qu'OBS stocke pour `wasapi_input_capture` / `wasapi_output_capture`.
//! `default` désigne le périphérique par défaut de Windows (suit les changements).

use crate::error::Result;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct AudioDevices {
    pub inputs: Vec<AudioDevice>,
    pub outputs: Vec<AudioDevice>,
}

#[cfg(windows)]
pub fn detect() -> Result<AudioDevices> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, EDataFlow, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ};

    unsafe {
        // S_FALSE / RPC_E_CHANGED_MODE si COM est déjà initialisé sur ce thread : sans gravité.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;

        let take_id = |p: windows::core::PWSTR| -> String {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            s
        };

        let list = |flow: EDataFlow| -> Result<Vec<AudioDevice>> {
            let default_id = en.GetDefaultAudioEndpoint(flow, eConsole).ok().and_then(|d| d.GetId().ok()).map(take_id);
            let col = en.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
            let mut v = Vec::new();
            for i in 0..col.GetCount()? {
                let d = col.Item(i)?;
                let id = take_id(d.GetId()?);
                let name = d
                    .OpenPropertyStore(STGM_READ)
                    .and_then(|st| st.GetValue(&PKEY_Device_FriendlyName))
                    .map(|pv| pv.to_string())
                    .unwrap_or_else(|_| id.clone());
                v.push(AudioDevice { is_default: default_id.as_deref() == Some(id.as_str()), id, name });
            }
            v.sort_by(|a, b| b.is_default.cmp(&a.is_default).then(a.name.cmp(&b.name)));
            Ok(v)
        };
        Ok(AudioDevices { inputs: list(eCapture)?, outputs: list(eRender)? })
    }
}

#[cfg(not(windows))]
pub fn detect() -> Result<AudioDevices> {
    Ok(AudioDevices::default())
}

/// Résolution d'un rôle avec **mécanisme de secours** :
/// 1. ID mémorisé présent → utilisé ;
/// 2. sinon, un périphérique du même nom (ID changé après réinstallation du pilote) ;
/// 3. sinon `default` (périphérique par défaut Windows) + avertissement.
pub fn resolve(saved: Option<&crate::config::DeviceRef>, available: &[AudioDevice]) -> (String, Option<String>) {
    let Some(s) = saved else { return ("default".into(), None) };
    if available.iter().any(|d| d.id == s.id) {
        return (s.id.clone(), None);
    }
    if let Some(d) = available.iter().find(|d| d.name == s.name) {
        return (d.id.clone(), Some(format!("« {} » : nouvel identifiant détecté, repris par nom", s.name)));
    }
    ("default".into(), Some(format!("« {} » débranché : repli sur le périphérique par défaut de Windows", s.name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DeviceRef;

    #[test]
    fn fallback_chain() {
        let avail = vec![AudioDevice { id: "B".into(), name: "Micro USB".into(), is_default: false }];
        let r = |id: &str, name: &str| resolve(Some(&DeviceRef { id: id.into(), name: name.into() }), &avail);
        assert_eq!(r("B", "Micro USB").0, "B");
        assert_eq!(r("A", "Micro USB").0, "B");
        let (id, warn) = r("A", "Casque BT");
        assert_eq!(id, "default");
        assert!(warn.unwrap().contains("débranché"));
        assert_eq!(resolve(None, &avail).0, "default");
    }
}
