use serde::{Deserialize, Serialize};
use sysinfo::System;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub ram_gb: u32,
    pub cpu_logical: usize,
    pub os: String,
    pub arch: String,
    pub gpu_hint: String,
}

impl HardwareProfile {
    pub fn detect() -> Self {
        let mut sys = System::new_all();
        sys.refresh_all();
        let ram_gb = (sys.total_memory() / (1024 * 1024 * 1024)).max(1) as u32;
        let cpu_logical = sys.cpus().len().max(1);
        let os = std::env::consts::OS.to_string();
        let arch = std::env::consts::ARCH.to_string();
        HardwareProfile {
            ram_gb,
            cpu_logical,
            os,
            arch,
            gpu_hint: "unknown".into(),
        }
    }
}