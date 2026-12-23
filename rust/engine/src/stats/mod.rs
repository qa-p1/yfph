//! Live computer telemetry (CPU, GPU optional, memory, temperature optional, network, disk, top apps) (K3).

use serde::{Deserialize, Serialize};
use sysinfo::{Components, Disks, Networks, System};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopProcess {
    pub name: String,
    pub cpu_pct: f32,
    pub mem_mb: u64,
}

/// Snapshot emitted once a second while a phone is watching the Stats page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub cpu: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<f32>,
    pub memory: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp: Option<f32>,
    pub net_mb_s: f32,
    pub disk_free_gb: f32,
    pub uptime_hours: u64,
    pub top: Vec<TopProcess>,
}

/// Samples host telemetry via `sysinfo` without any privileged drivers or background polling
/// when unwatched.
pub struct StatsSampler {
    sys: Option<System>,
    networks: Option<Networks>,
    disks: Option<Disks>,
    components: Option<Components>,
    last_net_bytes: u64,
}

impl Default for StatsSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl StatsSampler {
    pub fn new() -> Self {
        let mut sys = System::new_all().ok();
        if let Some(s) = sys.as_mut() {
            s.refresh_all();
        }
        let networks = Networks::new_with_refreshed_list().ok();
        let disks = Disks::new_with_refreshed_list().ok();
        let components = Components::new_with_refreshed_list().ok();
        let last_net_bytes: u64 = networks
            .as_ref()
            .map(|nets| {
                nets.values()
                    .map(|n| n.total_received().saturating_add(n.total_transmitted()))
                    .sum()
            })
            .unwrap_or(0);
        Self {
            sys,
            networks,
            disks,
            components,
            last_net_bytes,
        }
    }

    pub fn sample(&mut self, dt_secs: f32) -> Stats {
        let (cpu, memory, top) = if let Some(s) = self.sys.as_mut() {
            s.refresh_cpu_usage();
            s.refresh_memory();
            s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

            let cpu = s.global_cpu_usage().clamp(0.0, 100.0);
            let total_mem = s.total_memory().max(1);
            let used_mem = s.used_memory();
            let memory = ((used_mem as f64 / total_mem as f64) * 100.0).clamp(0.0, 100.0) as f32;

            let mut procs: Vec<TopProcess> = s
                .processes()
                .values()
                .map(|p| TopProcess {
                    name: p.name().to_string_lossy().to_string(),
                    cpu_pct: p.cpu_usage(),
                    mem_mb: p.memory() / (1024 * 1024),
                })
                .collect();
            procs.sort_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct));
            procs.truncate(5);
            (cpu, memory, procs)
        } else {
            (0.0, 0.0, Vec::new())
        };

        let temp = self.components.as_mut().and_then(|comps| {
            comps.refresh(true);
            comps
                .iter()
                .filter_map(|c| c.temperature())
                .filter(|t| *t > 0.0 && *t < 150.0)
                .fold(None, |acc: Option<f32>, t| {
                    Some(acc.map_or(t, |a| a.max(t)))
                })
        });

        let cur_net_bytes: u64 = self
            .networks
            .as_mut()
            .map(|nets| {
                nets.refresh(true);
                nets.values()
                    .map(|n| n.total_received().saturating_add(n.total_transmitted()))
                    .sum()
            })
            .unwrap_or(self.last_net_bytes);
        let delta_bytes = cur_net_bytes.saturating_sub(self.last_net_bytes);
        self.last_net_bytes = cur_net_bytes;
        let dt = dt_secs.max(0.1);
        let net_mb_s = (delta_bytes as f32 / (1024.0 * 1024.0)) / dt;

        let disk_free_gb = self
            .disks
            .as_mut()
            .map(|d| {
                d.refresh(true);
                d.iter()
                    .map(|disk| disk.available_space())
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0) as f32
            / (1024.0 * 1024.0 * 1024.0);

        Stats {
            cpu,
            gpu: sample_gpu_utilization(),
            memory,
            temp,
            net_mb_s,
            disk_free_gb,
            uptime_hours: System::uptime().unwrap_or(0) / 3600,
            top,
        }
    }
}

/// Optional GPU percentage (reads Linux `/sys/class/drm/card0/device/gpu_busy_percent` if exposed;
/// returns `None` cleanly when the OS/driver does not provide GPU load so the UI hides the GPU tile).
pub fn sample_gpu_utilization() -> Option<f32> {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/sys/class/drm/card0/device/gpu_busy_percent") {
            if let Ok(v) = text.trim().parse::<f32>() {
                return Some(v.clamp(0.0, 100.0));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}
