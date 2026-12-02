//! Host hardware and OS information collection (CPU, RAM, OS, DXGI GPUs).

use serde::{Deserialize, Serialize};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// Snapshot of host system specifications for the System Info view and GPU hints.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemSpecs {
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub total_memory_mb: u64,
    pub gpus: Vec<String>,
}

/// Collects host OS, CPU, memory, and GPU adapter information.
pub fn collect_system_info() -> SystemSpecs {
    let sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::nothing().with_frequency())
            .with_memory(MemoryRefreshKind::nothing().with_ram()),
    );

    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let cpu_cores = sys.cpus().len().max(1);
    let total_memory_mb = sys.total_memory() / (1024 * 1024);

    let os_name = System::name().unwrap_or_else(|| std::env::consts::OS.to_string());
    let os_version = System::long_os_version()
        .or_else(System::os_version)
        .unwrap_or_else(|| "Unknown".to_string());
    let arch = std::env::consts::ARCH.to_string();
    let gpus = enumerate_dxgi_gpus();

    SystemSpecs {
        os_name,
        os_version,
        arch,
        cpu_brand,
        cpu_cores,
        total_memory_mb,
        gpus,
    }
}

#[cfg(target_os = "windows")]
fn enumerate_dxgi_gpus() -> Vec<String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };

    let mut adapters = Vec::new();
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return adapters;
    };

    let mut index = 0u32;
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(index) } {
        index += 1;
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };

        // Skip Windows software rasterizers (Microsoft Basic Render Driver).
        let is_software = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0;
        if is_software {
            continue;
        }

        let end = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..end])
            .trim()
            .to_string();
        if !name.is_empty() && !adapters.contains(&name) {
            adapters.push(name);
        }
    }

    adapters
}

#[cfg(not(target_os = "windows"))]
fn enumerate_dxgi_gpus() -> Vec<String> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_collect_system_info_returns_valid_specs() {
        let specs = collect_system_info();
        assert!(specs.cpu_cores >= 1);
        assert!(specs.total_memory_mb > 0);
        assert!(!specs.arch.is_empty());
        assert!(!specs.os_name.is_empty());
    }
}
