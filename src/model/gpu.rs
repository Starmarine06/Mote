//! GPU load and memory, from the same performance counters Task Manager reads.
//! Opened only while the Performance page is showing.

use super::perf::History;
use crate::sys::{from_wide, from_wide_ptr, wide};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Performance::*;

#[derive(Default)]
pub struct Gpu {
    pub name: String,
    /// Busiest engine, the figure Task Manager shows.
    pub percent: f32,
    pub three_d: f32,
    pub copy: f32,
    pub video_decode: f32,
    pub dedicated_used: u64,
    pub dedicated_total: u64,
    pub shared_used: u64,
    pub shared_total: u64,
    pub history: History,
    luid: (i32, u32),
}

pub struct GpuSampler {
    query: isize,
    engines: isize,
    dedicated: isize,
    shared: isize,
    pub gpus: Vec<Gpu>,
    /// Each process's busiest engine, in percent. Idle processes are absent.
    pub by_process: HashMap<u32, f32>,
    buffer: Vec<u64>,
}

/// The adapter and engine named by a counter instance such as
/// `pid_4_luid_0x00000000_0x0000C85B_phys_0_eng_3_engtype_VideoDecode`.
pub fn parse_instance(name: &str) -> Option<((i32, u32), Option<(u32, &str)>)> {
    let rest = &name[name.find("luid_0x")? + 7..];
    let high = u32::from_str_radix(rest.get(..8)?, 16).ok()? as i32;
    let low = u32::from_str_radix(rest.get(11..19)?, 16).ok()?;
    let engine = rest.find("_eng_").and_then(|i| {
        let (number, kind) = rest[i + 5..].split_once("_engtype_")?;
        Some((number.parse().ok()?, kind))
    });
    Some(((high, low), engine))
}

pub fn parse_pid(name: &str) -> Option<u32> {
    name.strip_prefix("pid_")?.split('_').next()?.parse().ok()
}

impl GpuSampler {
    pub fn open() -> Option<GpuSampler> {
        let gpus = adapters();
        if gpus.is_empty() {
            return None;
        }
        unsafe {
            let mut query = 0;
            if PdhOpenQueryW(null(), 0, &mut query) != 0 {
                return None;
            }
            let mut sampler =
                GpuSampler { query, engines: 0, dedicated: 0, shared: 0, gpus, by_process: HashMap::new(), buffer: Vec::new() };
            let add = |path: &str, counter: &mut isize| {
                PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, counter) == 0
            };
            let ok = add(r"\GPU Engine(*)\Utilization Percentage", &mut sampler.engines)
                && add(r"\GPU Adapter Memory(*)\Dedicated Usage", &mut sampler.dedicated)
                && add(r"\GPU Adapter Memory(*)\Shared Usage", &mut sampler.shared);
            // Load figures are rates, so they need one earlier reading.
            PdhCollectQueryData(query);
            ok.then_some(sampler)
        }
    }

    fn values(&mut self, counter: isize) -> Vec<(String, f64)> {
        let (mut bytes, mut count) = (0u32, 0u32);
        unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, null_mut());
            if bytes == 0 {
                return Vec::new();
            }
            self.buffer.resize(bytes as usize / 8 + 1, 0);
            let items = self.buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items) != 0 {
                return Vec::new();
            }
            std::slice::from_raw_parts(items, count as usize)
                .iter()
                .filter(|i| i.FmtValue.CStatus <= 1) // valid or new data
                .filter(|i| i.FmtValue.Anonymous.doubleValue > 0.0)
                .map(|i| (from_wide_ptr(i.szName), i.FmtValue.Anonymous.doubleValue))
                .collect()
        }
    }

    pub fn refresh(&mut self) {
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        // Each process reports its share of each engine; add them up per engine.
        let mut engines: HashMap<((i32, u32), u32, String), f64> = HashMap::new();
        self.by_process.clear();
        for (name, value) in self.values(self.engines) {
            if let Some((luid, Some((number, kind)))) = parse_instance(&name) {
                if let Some(pid) = parse_pid(&name) {
                    let busiest = self.by_process.entry(pid).or_default();
                    *busiest = busiest.max(value.min(100.0) as f32);
                }
                *engines.entry((luid, number, kind.to_string())).or_default() += value;
            }
        }
        let dedicated = self.values(self.dedicated);
        let shared = self.values(self.shared);
        for gpu in &mut self.gpus {
            let busiest = |wanted: Option<&str>| {
                engines
                    .iter()
                    .filter(|((luid, _, kind), _)| *luid == gpu.luid && wanted.is_none_or(|w| kind == w))
                    .map(|(_, &v)| v)
                    .fold(0.0, f64::max)
                    .min(100.0) as f32
            };
            gpu.percent = busiest(None);
            gpu.three_d = busiest(Some("3D"));
            gpu.copy = busiest(Some("Copy"));
            gpu.video_decode = busiest(Some("VideoDecode"));
            let total = |list: &[(String, f64)]| {
                list.iter()
                    .filter(|(n, _)| parse_instance(n).is_some_and(|(luid, _)| luid == gpu.luid))
                    .map(|(_, v)| *v as u64)
                    .sum()
            };
            gpu.dedicated_used = total(&dedicated);
            gpu.shared_used = total(&shared);
            gpu.history.push(gpu.percent);
        }
        // Virtual display drivers can list a real adapter a second time. The
        // copy holds no memory, while the real one always does.
        let in_use: Vec<String> =
            self.gpus.iter().filter(|g| g.dedicated_used + g.shared_used > 0).map(|g| g.name.clone()).collect();
        self.gpus.retain(|g| g.dedicated_used + g.shared_used > 0 || !in_use.contains(&g.name));
    }
}

impl Drop for GpuSampler {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

// ---- adapter names through DXGI ------------------------------------------

#[repr(C)]
struct AdapterDesc {
    description: [u16; 128],
    ids: [u32; 4],
    dedicated_video: usize,
    dedicated_system: usize,
    shared_system: usize,
    luid_low: u32,
    luid_high: i32,
    flags: u32,
}

/// A method from a COM object's table.
unsafe fn method(object: *mut c_void, index: usize) -> *const c_void {
    *(*(object as *const *const *const c_void)).add(index)
}

unsafe fn release(object: *mut c_void) {
    let f: extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(method(object, 2));
    f(object);
}

/// Hardware adapters. dxgi.dll is loaded only when this is first needed.
fn adapters() -> Vec<Gpu> {
    // IID_IDXGIFactory1
    const FACTORY1: (u32, u16, u16, [u8; 8]) =
        (0x770aae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    let mut result: Vec<Gpu> = Vec::new();
    unsafe {
        let library = LoadLibraryW(wide("dxgi.dll").as_ptr());
        let Some(create) = GetProcAddress(library, c"CreateDXGIFactory1".as_ptr().cast()) else { return result };
        let create: extern "system" fn(*const c_void, *mut *mut c_void) -> i32 = std::mem::transmute(create);
        let iid = FACTORY1;
        let mut factory = null_mut();
        if create((&iid as *const (u32, u16, u16, [u8; 8])).cast(), &mut factory) < 0 {
            return result;
        }
        let enumerate: extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32 =
            std::mem::transmute(method(factory, 12));
        for index in 0.. {
            let mut adapter = null_mut();
            if enumerate(factory, index, &mut adapter) < 0 {
                break;
            }
            let describe: extern "system" fn(*mut c_void, *mut AdapterDesc) -> i32 =
                std::mem::transmute(method(adapter, 10));
            let mut desc: AdapterDesc = std::mem::zeroed();
            let luid = |d: &AdapterDesc| (d.luid_high, d.luid_low);
            // Flag 2 marks the software renderer.
            if describe(adapter, &mut desc) >= 0 && desc.flags & 2 == 0 && !result.iter().any(|g| g.luid == luid(&desc)) {
                result.push(Gpu {
                    name: from_wide(&desc.description),
                    dedicated_total: desc.dedicated_video as u64,
                    shared_total: desc.shared_system as u64,
                    luid: luid(&desc),
                    ..Default::default()
                });
            }
            release(adapter);
        }
        release(factory);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_adapter_and_engine_from_counter_names() {
        let name = "pid_4_luid_0x00000001_0x0000C85B_phys_0_eng_3_engtype_VideoDecode";
        assert_eq!(parse_instance(name), Some(((1, 0xC85B), Some((3, "VideoDecode")))));
        assert_eq!(parse_instance("luid_0x00000000_0x0001F00D_phys_0"), Some(((0, 0x1F00D), None)));
        assert_eq!(parse_instance("_Total"), None);
        assert_eq!(parse_pid(name), Some(4));
        assert_eq!(parse_pid("luid_0x00000000_0x0001F00D_phys_0"), None);
    }

    #[test]
    fn samples_the_adapters_in_this_pc() {
        let mut sampler = GpuSampler::open().expect("no GPU counters");
        std::thread::sleep(std::time::Duration::from_millis(500));
        sampler.refresh();
        for g in &sampler.gpus {
            println!("{}: {:.1}% 3d {:.1} dedicated {} of {} shared {}", g.name, g.percent, g.three_d, g.dedicated_used, g.dedicated_total, g.shared_used);
            assert!((0.0..=100.0).contains(&g.percent));
            assert_eq!(g.history.0.len(), 1);
        }
        assert!(sampler.gpus.iter().any(|g| g.dedicated_used + g.shared_used > 0), "no adapter matched its counters");
    }
}
