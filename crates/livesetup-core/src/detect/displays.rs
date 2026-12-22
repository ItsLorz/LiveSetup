//! Écrans : sorties DXGI + mode courant (résolution physique, fréquence) + DPI effectif
//! + identifiant d'interface utilisé par `monitor_capture` d'OBS.
//!
//! ✅ OBS 33 stocke `monitor_id` = chemin d'interface du moniteur
//! (`\\?\DISPLAY#MSI9BA4#5&365cfb77&0&UID4357#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}`),
//! que renvoie `EnumDisplayDevicesW(<\\.\DISPLAYn>, 0, EDD_GET_DEVICE_INTERFACE_NAME)`.

use crate::error::Result;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Display {
    pub device_name: String,
    pub friendly_name: String,
    pub monitor_id: Option<String>,
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    pub dpi: u32,
    pub scale_percent: u32,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
}

#[cfg(windows)]
pub fn detect() -> Result<Vec<Display>> {
    use crate::process::wide_to_string;
    use windows::core::PCWSTR;
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, GetMonitorInfoW, DEVMODEW, DISPLAY_DEVICEW,
        ENUM_CURRENT_SETTINGS, MONITORINFO,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

    const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 0x1;
    const MONITORINFOF_PRIMARY: u32 = 0x1;

    let mut out: Vec<Display> = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut ai = 0;
        while let Ok(adapter) = factory.EnumAdapters1(ai) {
            ai += 1;
            let mut oi = 0;
            while let Ok(output) = adapter.EnumOutputs(oi) {
                oi += 1;
                let Ok(desc) = output.GetDesc() else { continue };
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                let device_name = wide_to_string(&desc.DeviceName);
                if out.iter().any(|d| d.device_name == device_name) {
                    continue;
                }
                let dn: Vec<u16> = device_name.encode_utf16().chain(Some(0)).collect();

                let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
                let has_mode = EnumDisplaySettingsW(PCWSTR(dn.as_ptr()), ENUM_CURRENT_SETTINGS, &mut dm).as_bool();

                let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
                let (friendly, monitor_id) = if EnumDisplayDevicesW(PCWSTR(dn.as_ptr()), 0, &mut dd, EDD_GET_DEVICE_INTERFACE_NAME).as_bool() {
                    (wide_to_string(&dd.DeviceString), Some(wide_to_string(&dd.DeviceID)).filter(|s| !s.is_empty()))
                } else {
                    (device_name.clone(), None)
                };

                let (mut dx, mut dy) = (96u32, 96u32);
                let _ = GetDpiForMonitor(desc.Monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
                let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let primary = GetMonitorInfoW(desc.Monitor, &mut mi).as_bool() && (mi.dwFlags & MONITORINFOF_PRIMARY) != 0;

                let r = desc.DesktopCoordinates;
                out.push(Display {
                    device_name,
                    friendly_name: friendly,
                    monitor_id,
                    width: if has_mode { dm.dmPelsWidth } else { (r.right - r.left) as u32 },
                    height: if has_mode { dm.dmPelsHeight } else { (r.bottom - r.top) as u32 },
                    refresh_hz: if has_mode { dm.dmDisplayFrequency } else { 0 },
                    dpi: dx,
                    scale_percent: dx * 100 / 96,
                    primary,
                    x: r.left,
                    y: r.top,
                });
            }
        }
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn detect() -> Result<Vec<Display>> {
    Ok(vec![])
}
