//! System-wide counters for the Performance page.

use super::gpu::{Gpu, GpuSampler};
use super::processes::NtQuerySystemInformation;
use crate::sys::{from_wide, wide, Handle, Key};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows_sys::Win32::System::SystemInformation::*;
use windows_sys::Win32::System::IO::DeviceIoControl;

pub const HISTORY: usize = 60;

#[derive(Default)]
pub struct History(pub VecDeque<f32>);

impl History {
    pub(super) fn push(&mut self, value: f32) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(value);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CoreTimes {
    idle: i64,
    kernel: i64,
    user: i64,
    dpc: i64,
    interrupt: i64,
    interrupts: u32,
}

#[derive(Default)]
pub struct Perf {
    pub cpu_name: String,
    pub base_mhz: u32,
    pub cpu: f32,
    pub cpu_history: History,
    pub cores: Vec<History>,
    pub physical_cores: usize,
    pub processes: u32,
    pub threads: u32,
    pub handles: u32,
    pub uptime: u64,

    pub memory_total: u64,
    pub memory_used: u64,
    pub committed: u64,
    pub commit_limit: u64,
    pub cached: u64,
    pub paged_pool: u64,
    pub nonpaged_pool: u64,
    pub memory_history: History,

    pub disk_active: f32,
    pub disk_read: u64,
    pub disk_write: u64,
    pub disk_history: History,
    pub disk_available: bool,

    pub net_name: String,
    pub net_send: u64,
    pub net_receive: u64,
    pub net_history: History,

    gpu: Option<GpuSampler>,
    gpu_failed: bool,
    last_cores: Vec<CoreTimes>,
    last_disk: Option<(i64, i64, i64, i64)>,
    last_net: Option<(u64, u64, u64)>,
}

impl Perf {
    pub fn new() -> Perf {
        let mut perf = Perf::default();
        if let Some(key) = Key::open(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", false) {
            perf.cpu_name = key.string("ProcessorNameString").unwrap_or_default().trim().to_string();
            perf.base_mhz = key.dword("~MHz").unwrap_or(0);
        }
        perf.physical_cores = physical_cores();
        perf
    }

    pub fn memory_percent(&self) -> f32 {
        self.memory_used as f32 * 100.0 / self.memory_total.max(1) as f32
    }

    pub fn refresh(&mut self) {
        self.refresh_cpu();
        self.refresh_memory();
        self.refresh_disk();
        self.refresh_network();
        self.uptime = unsafe { GetTickCount64() } / 1000;
    }

    /// Just processor and memory load, which cost microseconds.
    pub fn refresh_for_icon(&mut self) {
        self.refresh_cpu();
        self.refresh_memory();
    }

    pub fn gpus(&self) -> &[Gpu] {
        self.gpu.as_ref().map_or(&[], |s| &s.gpus)
    }

    pub fn gpu_of(&self, pid: u32) -> f32 {
        self.gpu.as_ref().and_then(|s| s.by_process.get(&pid)).copied().unwrap_or(0.0)
    }

    /// The busiest adapter, for the column heading.
    pub fn gpu_percent(&self) -> f32 {
        self.gpus().iter().map(|g| g.percent).fold(0.0, f32::max)
    }

    /// GPU counters cost more than the rest, so they run only while visible.
    pub fn watch_gpu(&mut self, visible: bool) {
        if !visible {
            self.gpu = None;
        } else if let Some(sampler) = &mut self.gpu {
            sampler.refresh();
        } else if !self.gpu_failed {
            self.gpu = GpuSampler::open();
            self.gpu_failed = self.gpu.is_none();
        }
    }

    fn refresh_cpu(&mut self) {
        let mut times = [CoreTimes::default(); 256];
        let mut len = 0;
        let size = std::mem::size_of_val(&times) as u32;
        if unsafe { NtQuerySystemInformation(8, times.as_mut_ptr().cast(), size, &mut len) } < 0 {
            return;
        }
        let count = len as usize / std::mem::size_of::<CoreTimes>();
        let now = &times[..count];
        self.cores.resize_with(count, History::default);
        if self.last_cores.len() == count {
            let (mut busy_sum, mut total_sum) = (0i64, 0i64);
            for (i, (new, old)) in now.iter().zip(&self.last_cores).enumerate() {
                // Kernel time includes idle time.
                let total = (new.kernel - old.kernel) + (new.user - old.user);
                let busy = (total - (new.idle - old.idle)).max(0);
                self.cores[i].push(busy as f32 * 100.0 / total.max(1) as f32);
                busy_sum += busy;
                total_sum += total;
            }
            self.cpu = busy_sum as f32 * 100.0 / total_sum.max(1) as f32;
            self.cpu_history.push(self.cpu);
        }
        self.last_cores = now.to_vec();
    }

    fn refresh_memory(&mut self) {
        let mut info: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
        info.cb = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
        if unsafe { GetPerformanceInfo(&mut info, info.cb) } == 0 {
            return;
        }
        let page = info.PageSize as u64;
        self.memory_total = info.PhysicalTotal as u64 * page;
        self.memory_used = self.memory_total.saturating_sub(info.PhysicalAvailable as u64 * page);
        self.committed = info.CommitTotal as u64 * page;
        self.commit_limit = info.CommitLimit as u64 * page;
        self.cached = info.SystemCache as u64 * page;
        self.paged_pool = info.KernelPaged as u64 * page;
        self.nonpaged_pool = info.KernelNonpaged as u64 * page;
        self.processes = info.ProcessCount;
        self.threads = info.ThreadCount;
        self.handles = info.HandleCount;
        self.memory_history.push(self.memory_percent());
    }

    /// Counters for the first physical disk. Needs no administrator rights.
    fn refresh_disk(&mut self) {
        let path = wide(r"\\.\PhysicalDrive0");
        let handle = Handle::new(unsafe {
            CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut())
        });
        let mut data: DISK_PERFORMANCE = unsafe { std::mem::zeroed() };
        let mut len = 0;
        let ok = handle.is_some_and(|h| unsafe {
            DeviceIoControl(
                h.0,
                IOCTL_DISK_PERFORMANCE,
                null(),
                0,
                (&mut data as *mut DISK_PERFORMANCE).cast(),
                std::mem::size_of::<DISK_PERFORMANCE>() as u32,
                &mut len,
                null_mut(),
            ) != 0
        });
        self.disk_available = ok;
        if !ok {
            return;
        }
        let now = (data.IdleTime, data.QueryTime, data.BytesRead, data.BytesWritten);
        if let Some(old) = self.last_disk {
            let elapsed = (now.1 - old.1).max(1);
            self.disk_active = (100.0 - (now.0 - old.0) as f32 * 100.0 / elapsed as f32).clamp(0.0, 100.0);
            // Times are in 100 ns units.
            self.disk_read = ((now.2 - old.2).max(0) as f64 * 1e7 / elapsed as f64) as u64;
            self.disk_write = ((now.3 - old.3).max(0) as f64 * 1e7 / elapsed as f64) as u64;
            self.disk_history.push(self.disk_active);
        }
        self.last_disk = Some(now);
    }

    /// Traffic summed over connected hardware adapters.
    fn refresh_network(&mut self) {
        let mut table: *mut MIB_IF_TABLE2 = null_mut();
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            return;
        }
        let (mut sent, mut received, mut best) = (0u64, 0u64, 0u64);
        let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), (*table).NumEntries as usize) };
        for row in rows {
            let hardware = row.InterfaceAndOperStatusFlags._bitfield & 1 != 0;
            if !hardware || row.OperStatus != IfOperStatusUp {
                continue;
            }
            sent += row.OutOctets;
            received += row.InOctets;
            if row.InOctets + row.OutOctets >= best {
                best = row.InOctets + row.OutOctets;
                self.net_name = from_wide(&row.Description);
            }
        }
        unsafe { FreeMibTable(table.cast()) };
        let tick = unsafe { GetTickCount64() };
        if let Some((old_sent, old_received, old_tick)) = self.last_net {
            let ms = (tick - old_tick).max(1);
            self.net_send = sent.saturating_sub(old_sent) * 1000 / ms;
            self.net_receive = received.saturating_sub(old_received) * 1000 / ms;
            self.net_history.push((self.net_send + self.net_receive) as f32);
        }
        self.last_net = Some((sent, received, tick));
    }
}

fn physical_cores() -> usize {
    let mut len = 0;
    unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, null_mut(), &mut len) };
    let mut buffer = vec![0u64; len as usize / 8 + 1];
    if unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, buffer.as_mut_ptr().cast(), &mut len) } == 0 {
        return 0;
    }
    let (mut offset, mut count) = (0usize, 0);
    while offset < len as usize {
        // Each record starts with Relationship: u32, Size: u32.
        let size = unsafe { *(buffer.as_ptr().cast::<u8>().add(offset + 4) as *const u32) } as usize;
        if size == 0 {
            break;
        }
        offset += size;
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_are_plausible() {
        let mut perf = Perf::new();
        perf.refresh();
        std::thread::sleep(std::time::Duration::from_millis(300));
        perf.refresh();
        assert!(perf.memory_total > 1 << 30 && perf.memory_used < perf.memory_total);
        assert!(!perf.cores.is_empty() && perf.physical_cores > 0 && perf.physical_cores <= perf.cores.len());
        assert!((0.0..=100.0).contains(&perf.cpu));
        assert_eq!(perf.cpu_history.0.len(), 1);
        assert!(perf.processes > 0 && perf.threads > perf.processes);
        println!("disk available: {}, net: {}", perf.disk_available, perf.net_name);
    }

    #[test]
    fn history_keeps_the_latest_minute() {
        let mut h = History::default();
        for i in 0..100 {
            h.push(i as f32);
        }
        assert_eq!(h.0.len(), HISTORY);
        assert_eq!(h.0.back(), Some(&99.0));
    }
}
