//! System metric collection.
//!
//! `sysinfo` objects are deliberately kept behind this module. The rest of the
//! application consumes plain, terminal-safe snapshot structs, which makes the
//! UI deterministic and unit-testable without a live operating system.

use std::fmt;
use std::time::{Duration, Instant};

use sysinfo::{
    Disks, MINIMUM_CPU_UPDATE_INTERVAL, ProcessRefreshKind, ProcessStatus, ProcessesToUpdate,
    System, UpdateKind,
};

use crate::config::Config;
use crate::format::sanitize_text;

const MAX_NAME_CHARS: usize = 96;
const MAX_PATH_CHARS: usize = 256;
const MAX_CMD_CHARS: usize = 512;

#[derive(Debug)]
pub struct CollectorError(String);

impl CollectorError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for CollectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CollectorError {}

#[derive(Debug, Clone, Default)]
pub struct LoadAverage {
    pub one: f64,
    pub five: f64,
    pub fifteen: f64,
}

#[derive(Debug, Clone, Default)]
pub struct CpuStats {
    pub usage: f32,
    pub cores: Vec<f32>,
    pub brand: String,
    pub frequency_mhz: u64,
}

#[derive(Debug, Clone, Default)]
pub struct MemoryStats {
    pub total: u64,
    pub used: u64,
    pub total_swap: u64,
    pub used_swap: u64,
}

impl MemoryStats {
    pub fn used_ratio(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.used as f64 / self.total as f64
        }
    }

    pub fn swap_ratio(&self) -> f64 {
        if self.total_swap == 0 {
            0.0
        } else {
            self.used_swap as f64 / self.total_swap as f64
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub name: String,
    pub mount: String,
    pub file_system: String,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
}

impl DiskInfo {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }

    pub fn used_ratio(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.used() as f64 / self.total as f64
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub cpu_usage: f32,
    pub memory: u64,
    pub status: String,
    pub run_time: u64,
    pub exe: String,
    pub cmd: String,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub hostname: String,
    pub os_name: String,
    pub kernel_version: String,
    pub physical_cores: Option<usize>,
    pub uptime_secs: u64,
    pub load_average: Option<LoadAverage>,
    pub cpu: CpuStats,
    pub memory: MemoryStats,
    pub disks: Vec<DiskInfo>,
    pub processes: Vec<ProcessInfo>,
    pub warnings: Vec<String>,
}

#[derive(Debug)]
struct Metadata {
    hostname: String,
    os_name: String,
    kernel_version: String,
    physical_cores: Option<usize>,
    cpu_brand: String,
    cpu_frequency_mhz: u64,
    warnings: Vec<String>,
}

impl Metadata {
    fn collect(system: &System) -> Self {
        let mut warnings = Vec::new();

        let hostname = match System::host_name() {
            Ok(value) => sanitize_text(&value, MAX_NAME_CHARS),
            Err(_) => {
                warnings.push("Host name is unavailable".to_string());
                "unknown host".to_string()
            }
        };
        let os_name = match System::long_os_version() {
            Ok(value) => sanitize_text(&value, MAX_NAME_CHARS),
            Err(_) => {
                warnings.push("Operating system name is unavailable".to_string());
                "unknown OS".to_string()
            }
        };
        let kernel_version = match System::kernel_version() {
            Ok(value) => sanitize_text(&value, MAX_NAME_CHARS),
            Err(_) => {
                warnings.push("Kernel version is unavailable".to_string());
                "unknown kernel".to_string()
            }
        };
        let physical_cores = System::physical_core_count().ok();

        let first_cpu = system.cpus().first();
        let cpu_brand = first_cpu
            .map(|cpu| sanitize_text(cpu.brand(), MAX_NAME_CHARS))
            .filter(|brand| !brand.is_empty())
            .unwrap_or_else(|| "CPU".to_string());
        let cpu_frequency_mhz = first_cpu.map_or(0, |cpu| cpu.frequency());

        Self {
            hostname,
            os_name,
            kernel_version,
            physical_cores,
            cpu_brand,
            cpu_frequency_mhz,
            warnings,
        }
    }
}

/// Owns the `sysinfo` state and produces snapshots at independent cadences.
///
/// CPU and memory are refreshed on every tick, processes roughly once per
/// second, and disks every five seconds. That keeps the UI responsive without
/// repeatedly paying the cost of enumerating every process and filesystem.
pub struct Collector {
    system: System,
    disks: Disks,
    metadata: Metadata,
    snapshot: Snapshot,
    process_interval: Duration,
    disk_interval: Duration,
    last_process_refresh: Option<Instant>,
    last_disk_refresh: Option<Instant>,
}

impl Collector {
    pub fn new(config: &Config) -> Result<Self, CollectorError> {
        let mut system = System::new_all()
            .map_err(|error| CollectorError::new(format!("failed to start sysinfo: {error}")))?;

        // The first CPU sample is meaningless until sysinfo has a second point.
        std::thread::sleep(MINIMUM_CPU_UPDATE_INTERVAL);
        system.refresh_cpu_all();

        let (disks, disk_warning) = match Disks::new_with_refreshed_list() {
            Ok(disks) => (disks, None),
            Err(_) => match Disks::new() {
                Ok(disks) => (
                    disks,
                    Some("Disk metrics are unavailable on this system".to_string()),
                ),
                Err(error) => {
                    return Err(CollectorError::new(format!(
                        "failed to initialize disk metrics: {error}"
                    )));
                }
            },
        };

        let mut metadata = Metadata::collect(&system);
        if let Some(warning) = disk_warning {
            metadata.warnings.push(warning);
        }

        let snapshot = Snapshot {
            hostname: metadata.hostname.clone(),
            os_name: metadata.os_name.clone(),
            kernel_version: metadata.kernel_version.clone(),
            physical_cores: metadata.physical_cores,
            cpu: CpuStats {
                brand: metadata.cpu_brand.clone(),
                frequency_mhz: metadata.cpu_frequency_mhz,
                ..CpuStats::default()
            },
            warnings: metadata.warnings.clone(),
            ..Snapshot::default()
        };

        let mut collector = Self {
            system,
            disks,
            metadata,
            snapshot,
            process_interval: config.process_interval,
            disk_interval: config.disk_interval,
            last_process_refresh: None,
            last_disk_refresh: None,
        };
        collector.refresh(Instant::now());
        Ok(collector)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Refreshes due metrics. CPU/memory always update; process and disk lists
    /// update only when their configured interval has elapsed.
    pub fn refresh(&mut self, now: Instant) {
        self.system.refresh_cpu_all();
        self.system.refresh_memory();

        let refresh_processes = is_due(self.last_process_refresh, now, self.process_interval);
        if refresh_processes {
            // We only display CPU, memory, command, and executable data. Skipping
            // tasks/disk/GPU/environment refreshes substantially lowers syscall
            // pressure on machines with many processes.
            self.system.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing()
                    .with_cpu()
                    .with_memory()
                    .with_cmd(UpdateKind::OnlyIfNotSet)
                    .with_exe(UpdateKind::OnlyIfNotSet)
                    .without_tasks(),
            );
            self.last_process_refresh = Some(now);
        }

        let refresh_disks = is_due(self.last_disk_refresh, now, self.disk_interval);
        if refresh_disks {
            self.disks.refresh(true);
            self.last_disk_refresh = Some(now);
        }

        self.snapshot.cpu.usage = self.system.global_cpu_usage();
        self.snapshot.cpu.cores = self.system.cpus().iter().map(|cpu| cpu.usage()).collect();
        self.snapshot.memory = MemoryStats {
            total: self.system.total_memory(),
            used: self.system.used_memory(),
            total_swap: self.system.total_swap(),
            used_swap: self.system.used_swap(),
        };
        self.snapshot.uptime_secs = System::uptime().unwrap_or(self.snapshot.uptime_secs);
        self.snapshot.load_average = System::load_average().ok().map(|load| LoadAverage {
            one: load.one,
            five: load.five,
            fifteen: load.fifteen,
        });
        self.snapshot.warnings = self.metadata.warnings.clone();

        if refresh_processes {
            self.snapshot.processes = self
                .system
                .processes()
                .values()
                .map(ProcessInfo::from_process)
                .collect();
        }

        if refresh_disks {
            self.snapshot.disks = self
                .disks
                .iter()
                .map(|disk| DiskInfo {
                    name: sanitize_text(&disk.name().to_string_lossy(), MAX_NAME_CHARS),
                    mount: sanitize_text(&disk.mount_point().to_string_lossy(), MAX_PATH_CHARS),
                    file_system: sanitize_text(
                        &disk.file_system().to_string_lossy(),
                        MAX_NAME_CHARS,
                    ),
                    total: disk.total_space(),
                    available: disk.available_space(),
                    removable: disk.is_removable(),
                })
                .collect();
            self.snapshot
                .disks
                .sort_by(|left, right| left.mount.cmp(&right.mount));
        }
    }
}

impl ProcessInfo {
    fn from_process(process: &sysinfo::Process) -> Self {
        let name = sanitize_text(&process.name().to_string_lossy(), MAX_NAME_CHARS);
        let exe = process
            .exe()
            .map(|path| sanitize_text(&path.to_string_lossy(), MAX_PATH_CHARS))
            .unwrap_or_default();
        let cmd = sanitize_text(
            &process
                .cmd()
                .iter()
                .map(|part| part.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" "),
            MAX_CMD_CHARS,
        );

        Self {
            pid: process.pid().as_u32(),
            name: if name.is_empty() {
                "<unknown>".to_string()
            } else {
                name
            },
            cpu_usage: process.cpu_usage(),
            memory: process.memory(),
            status: status_label(process.status()).to_string(),
            run_time: process.run_time(),
            exe,
            cmd,
        }
    }
}

fn is_due(last: Option<Instant>, now: Instant, interval: Duration) -> bool {
    last.is_none_or(|previous| now.saturating_duration_since(previous) >= interval)
}

fn status_label(status: ProcessStatus) -> &'static str {
    match status {
        ProcessStatus::Idle => "Idle",
        ProcessStatus::Run => "Run",
        ProcessStatus::Sleep => "Sleep",
        ProcessStatus::Stop => "Stop",
        ProcessStatus::Zombie => "Zombie",
        ProcessStatus::Tracing => "Trace",
        ProcessStatus::Dead => "Dead",
        ProcessStatus::Wakekill => "Wake",
        ProcessStatus::Waking => "Wake",
        ProcessStatus::Parked => "Parked",
        ProcessStatus::LockBlocked => "Lock",
        ProcessStatus::UninterruptibleDiskSleep => "D-Sleep",
        ProcessStatus::Suspended => "Susp",
        ProcessStatus::Unknown(_) => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_local_metrics() {
        let config = Config {
            process_interval: Duration::from_millis(100),
            disk_interval: Duration::from_millis(100),
            ..Config::default()
        };
        let collector = Collector::new(&config).expect("collector should initialize");
        let snapshot = collector.snapshot();

        assert!(!snapshot.hostname.is_empty());
        assert!(!snapshot.cpu.cores.is_empty());
        assert!(snapshot.memory.total > 0);
        assert!(snapshot.uptime_secs > 0);
        assert!(!snapshot.cpu.brand.is_empty());
    }

    #[test]
    fn refresh_intervals_are_respected() {
        let now = Instant::now();
        let interval = Duration::from_secs(1);
        assert!(is_due(None, now, interval));
        assert!(!is_due(
            Some(now),
            now + Duration::from_millis(999),
            interval
        ));
        assert!(is_due(Some(now), now + interval, interval));
    }

    #[test]
    fn computes_ratios_without_dividing_by_zero() {
        let memory = MemoryStats::default();
        assert_eq!(memory.used_ratio(), 0.0);
        assert_eq!(memory.swap_ratio(), 0.0);

        let disk = DiskInfo::default();
        assert_eq!(disk.used(), 0);
        assert_eq!(disk.used_ratio(), 0.0);
    }

    #[test]
    fn labels_all_known_process_states() {
        assert_eq!(status_label(ProcessStatus::Run), "Run");
        assert_eq!(status_label(ProcessStatus::Sleep), "Sleep");
        assert_eq!(status_label(ProcessStatus::Unknown(42)), "Unknown");
    }
}
