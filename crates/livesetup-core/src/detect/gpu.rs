//! GPU via DXGI (aucun pilote interrogé, aucune dépendance NVML/ADL).

use crate::error::Result;
use crate::obs::ids::Vendor;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Gpu {
    pub name: String,
    pub vendor: Vendor,
    pub vendor_id: u32,
    pub dedicated_vram_mb: u64,
}

pub fn vendor_of(id: u32) -> Vendor {
    match id {
        0x10DE => Vendor::Nvidia,
        0x1002 | 0x1022 => Vendor::Amd,
        0x8086 => Vendor::Intel,
        _ => Vendor::Cpu,
    }
}

#[cfg(windows)]
pub fn detect() -> Result<Vec<Gpu>> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
    let mut out = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let desc = adapter.GetDesc1()?;
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue; // « Microsoft Basic Render Driver »
            }
            let name = crate::process::wide_to_string(&desc.Description);
            if out.iter().any(|g: &Gpu| g.name == name) {
                continue;
            }
            out.push(Gpu {
                name,
                vendor: vendor_of(desc.VendorId),
                vendor_id: desc.VendorId,
                dedicated_vram_mb: (desc.DedicatedVideoMemory / (1024 * 1024)) as u64,
            });
        }
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn detect() -> Result<Vec<Gpu>> {
    Ok(vec![])
}

/// Mémoire vidéo dédiée du GPU principal (celui qui a le plus de VRAM) : budget accordé par
/// Windows et usage courant de tous les processus (DXGI 1.4 `QueryVideoMemoryInfo`, segment local).
#[derive(Debug, Clone, Serialize)]
pub struct VramUsage {
    pub adapter: String,
    pub budget_mb: u64,
    pub usage_mb: u64,
}

impl VramUsage {
    pub fn free_mb(&self) -> u64 {
        self.budget_mb.saturating_sub(self.usage_mb)
    }
}

/// Usage **global** de la mémoire dédiée (tous processus) : compteur Windows
/// `\GPU Adapter Memory(*)\Dedicated Usage` (PDH, nom anglais), celui du Gestionnaire des tâches.
/// Capacité : `DedicatedVideoMemory` (DXGI) du GPU principal.
/// Constat 2026-12-21 : le budget DXGI 1.4 (`QueryVideoMemoryInfo`) ignore les autres
/// processus (7,2 Go « libres » annoncés pour 4,7 Go réellement utilisés) : il n'est plus utilisé.
#[cfg(windows)]
pub fn vram_usage() -> Option<VramUsage> {
    let gpus = detect().ok()?;
    let main = gpus.iter().max_by_key(|g| g.dedicated_vram_mb)?;
    let used = pdh_dedicated_usage_bytes()?;
    Some(VramUsage { adapter: main.name.clone(), budget_mb: main.dedicated_vram_mb, usage_mb: used / (1024 * 1024) })
}

#[cfg(windows)]
fn pdh_dedicated_usage_bytes() -> Option<u64> {
    use windows::core::w;
    use windows::Win32::System::Performance::*;
    unsafe {
        let mut q = 0isize;
        if PdhOpenQueryW(windows::core::PCWSTR::null(), 0, &mut q) != 0 {
            return None;
        }
        let mut c = 0isize;
        let ok = PdhAddEnglishCounterW(q, w!("\\GPU Adapter Memory(*)\\Dedicated Usage"), 0, &mut c) == 0 && PdhCollectQueryData(q) == 0;
        let mut out = None;
        if ok {
            let (mut size, mut count) = (0u32, 0u32);
            let _ = PdhGetFormattedCounterArrayW(c, PDH_FMT_LARGE, &mut size, &mut count, None);
            if size > 0 {
                // Tampon typé (aligné) : PDH y range les structures, puis leurs noms à la suite.
                let unit = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); (size as usize).div_ceil(unit)];
                if PdhGetFormattedCounterArrayW(c, PDH_FMT_LARGE, &mut size, &mut count, Some(buf.as_mut_ptr())) == 0 {
                    out = buf.iter().take(count as usize).filter(|i| i.FmtValue.CStatus == 0).map(|i| i.FmtValue.Anonymous.largeValue as u64).max();
                }
            }
        }
        let _ = PdhCloseQuery(q);
        out
    }
}
#[cfg(not(windows))]
pub fn vram_usage() -> Option<VramUsage> {
    None
}
