//! Rapport de pré-vol (dry-run) : rien n'est écrit tant qu'un contrôle est `Fail`.

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Info,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: String,
    pub level: Level,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Report {
    pub checks: Vec<Check>,
}

impl Report {
    pub fn add(&mut self, id: &str, level: Level, message: impl Into<String>, hint: Option<&str>) {
        self.checks.push(Check { id: id.into(), level, message: message.into(), hint: hint.map(str::to_string) });
    }
    pub fn ok(&mut self, id: &str, message: impl Into<String>) {
        self.add(id, Level::Ok, message, None)
    }
    pub fn info(&mut self, id: &str, message: impl Into<String>) {
        self.add(id, Level::Info, message, None)
    }
    pub fn warn(&mut self, id: &str, message: impl Into<String>, hint: Option<&str>) {
        self.add(id, Level::Warn, message, hint)
    }
    pub fn fail(&mut self, id: &str, message: impl Into<String>, hint: Option<&str>) {
        self.add(id, Level::Fail, message, hint)
    }
    pub fn passed(&self) -> bool {
        self.checks.iter().all(|c| c.level != Level::Fail)
    }
    pub fn failures(&self) -> Vec<&Check> {
        self.checks.iter().filter(|c| c.level == Level::Fail).collect()
    }
    pub fn worst(&self) -> Level {
        self.checks.iter().map(|c| c.level).max().unwrap_or(Level::Ok)
    }
}

/// Espace libre (octets) sur le volume contenant `path` (ou son premier parent existant).
pub fn disk_free(path: &Path) -> Option<u64> {
    let existing = path.ancestors().find(|p| p.exists())?;
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let w: Vec<u16> = existing.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
        let mut free = 0u64;
        unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), None, None).ok()? };
        Some(free)
    }
    #[cfg(not(windows))]
    {
        let _ = existing;
        None
    }
}
