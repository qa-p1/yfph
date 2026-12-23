//! Live computer telemetry (CPU, GPU optional, memory, temperature optional, network, disk, top apps) (K3).

use std::collections::HashMap;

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
    pub disk_total_gb: f32,
    pub uptime_minutes: u64,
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

            // Many programs are several processes: one line for each program, and 100% is all cores.
            let cores = s.cpus().len().max(1) as f32;
            let mut by_name: HashMap<String, TopProcess> = HashMap::new();
            for p in s.processes().values().filter(|p| p.thread_kind().is_none()) {
                let name = p.name().to_string_lossy();
                let name = name.strip_suffix(".exe").unwrap_or(&name).to_owned();
                let e = by_name.entry(name.clone()).or_insert(TopProcess {
                    name: crate::apps::privacy::nice(&name),
                    cpu_pct: 0.0,
                    mem_mb: 0,
                });
                e.cpu_pct += p.cpu_usage() / cores;
                e.mem_mb += p.memory() / (1024 * 1024);
            }
            let mut procs: Vec<TopProcess> = by_name.into_values().collect();
            procs.sort_by(|a, b| {
                (b.cpu_pct, b.mem_mb)
                    .partial_cmp(&(a.cpu_pct, a.mem_mb))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            procs.truncate(5);
            for p in &mut procs {
                p.cpu_pct = (p.cpu_pct * 10.0).round() / 10.0;
            }
            (cpu, memory, procs)
        } else {
            (0.0, 0.0, Vec::new())
        };

        let temp = self.components.as_mut().and_then(|comps| {
            comps.refresh(true);
            warmest(comps)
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

        // The disk that the system is on.
        const GB: f32 = 1024.0 * 1024.0 * 1024.0;
        let (free, total) = self
            .disks
            .as_mut()
            .and_then(|d| {
                d.refresh(true);
                let system = std::env::var("SystemDrive").unwrap_or_default();
                d.iter()
                    .find(|d| {
                        let at = d.mount_point().to_string_lossy();
                        at == "/" || (!system.is_empty() && at.starts_with(&system))
                    })
                    .or_else(|| d.iter().max_by_key(|d| d.total_space()))
                    .map(|d| (d.available_space(), d.total_space()))
            })
            .unwrap_or((0, 0));
        let (gpu, gpu_temp) = graphics();

        Stats {
            cpu,
            gpu,
            memory,
            temp: temp.or(gpu_temp),
            net_mb_s,
            disk_free_gb: free as f32 / GB,
            disk_total_gb: total as f32 / GB,
            uptime_minutes: System::uptime().unwrap_or(0) / 60,
            top,
        }
    }
}

fn warmest(c: &Components) -> Option<f32> {
    c.iter()
        .filter_map(|c| c.temperature())
        .filter(|t| *t > 0.0 && *t < 150.0)
        .reduce(f32::max)
}

/// The warmest part of this computer right now.
pub fn hottest() -> Option<f32> {
    Components::new_with_refreshed_list()
        .ok()
        .and_then(|c| warmest(&c))
        .or_else(|| graphics().1)
}

/// How busy and how warm the graphics card is, where the system tells an app that.
fn graphics() -> (Option<f32>, Option<f32>) {
    #[cfg(target_os = "linux")]
    if let Some(busy) = (0..4).find_map(|n| {
        let p = format!("/sys/class/drm/card{n}/device/gpu_busy_percent");
        std::fs::read_to_string(p).ok()?.trim().parse().ok()
    }) {
        return (Some(busy), None);
    }
    #[cfg(target_os = "macos")]
    if let Ok(raw) = crate::apps::audio::tool("ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]) {
        let busy = raw
            .split("\"Device Utilization %\"=")
            .nth(1)
            .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|s| s.parse().ok());
        return (busy, None);
    }
    nvidia()
}

/// NVIDIA's own tool is there with its driver. After one miss it is not tried again.
#[cfg(not(target_os = "macos"))]
fn nvidia() -> (Option<f32>, Option<f32>) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static NONE: AtomicBool = AtomicBool::new(false);
    if NONE.load(Ordering::Relaxed) {
        return (None, None);
    }
    let mut c = std::process::Command::new("nvidia-smi");
    c.args([
        "--query-gpu=utilization.gpu,temperature.gpu",
        "--format=csv,noheader,nounits",
    ]);
    crate::apps::hide_window(&mut c);
    match c.output() {
        Ok(o) if o.status.success() => {
            let raw = String::from_utf8_lossy(&o.stdout).into_owned();
            let mut n = raw
                .lines()
                .next()
                .unwrap_or_default()
                .split(',')
                .map(|v| v.trim().parse().ok());
            (n.next().flatten(), n.next().flatten())
        }
        _ => {
            NONE.store(true, Ordering::Relaxed);
            (None, None)
        }
    }
}

#[cfg(target_os = "macos")]
fn nvidia() -> (Option<f32>, Option<f32>) {
    (None, None)
}
