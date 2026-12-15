use std::collections::VecDeque;
#[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub const HISTORY_LEN: usize = 36;

#[derive(Debug, Clone, Default)]
pub struct PerfSample {
    pub cpu_percent: f32,
    pub mem_mb: f32,
    pub process_count: usize,
}

#[derive(Debug, Default)]
pub struct PerfHistory {
    pub latest: PerfSample,
    pub peak_mem_mb: f32,
    pub cpu_points: VecDeque<f32>,
    pub mem_points: VecDeque<f32>,
}

impl PerfHistory {
    pub fn push(&mut self, s: PerfSample) {
        if s.mem_mb > self.peak_mem_mb {
            self.peak_mem_mb = s.mem_mb;
        }
        // Preserve the gap when the process tree could not be sampled; it isn't a 0% reading.
        let present = s.process_count > 0;
        self.cpu_points.push_back(if present { s.cpu_percent } else { f32::NAN });
        self.mem_points.push_back(if present { s.mem_mb } else { f32::NAN });
        if self.cpu_points.len() > HISTORY_LEN {
            self.cpu_points.pop_front();
        }
        if self.mem_points.len() > HISTORY_LEN {
            self.mem_points.pop_front();
        }
        self.latest = s;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Polls CPU% and memory (MB) for the given SMAPI root PIDs + all descendant game processes.
pub fn spawn_perf_sample(root_pids: Vec<u32>) -> Receiver<PerfSample> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let sample = sample_process_tree(&root_pids);
        let _ = tx.send(sample);
    });
    rx
}

#[cfg(target_os = "linux")]
mod linux_proc {
    use super::PerfSample;
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::os::raw::{c_int, c_long};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;

    const _SC_CLK_TCK: c_int = 2;
    const _SC_PAGESIZE: c_int = 30;

    extern "C" {
        fn sysconf(name: c_int) -> c_long;
    }

    fn clk_tck() -> f64 {
        static VAL: OnceLock<f64> = OnceLock::new();
        *VAL.get_or_init(|| {
            let v = unsafe { sysconf(_SC_CLK_TCK) };
            if v > 0 { v as f64 } else { 100.0 }
        })
    }

    fn page_size_mb() -> f32 {
        static VAL: OnceLock<f32> = OnceLock::new();
        *VAL.get_or_init(|| {
            let v = unsafe { sysconf(_SC_PAGESIZE) };
            let bytes = if v > 0 { v as f32 } else { 4096.0 };
            bytes / (1024.0 * 1024.0)
        })
    }

    struct ProcStat {
        ppid: u32,
        cpu_ticks: u64,
        rss_pages: u64,
    }

    fn parse_proc_stat(raw: &str) -> Option<ProcStat> {
        let close = raw.rfind(')')?;
        let rest = raw.get(close + 2..)?;
        let mut fields = rest.split_whitespace();
        let _state = fields.next()?; // 3
        let ppid: u32 = fields.next()?.parse().ok()?; // 4
        // Skip fields 5..=13 (9 fields)
        for _ in 0..9 {
            fields.next()?;
        }
        let utime: u64 = fields.next()?.parse().ok()?; // 14
        let stime: u64 = fields.next()?.parse().ok()?; // 15
        // Skip fields 16..=23 (8 fields)
        for _ in 0..8 {
            fields.next()?;
        }
        let rss_pages: u64 = fields.next()?.parse().ok()?; // 24
        Some(ProcStat {
            ppid,
            cpu_ticks: utime.saturating_add(stime),
            rss_pages,
        })
    }

    fn scan_proc_table() -> HashMap<u32, ProcStat> {
        let mut map = HashMap::with_capacity(256);
        let Ok(entries) = fs::read_dir("/proc") else {
            return map;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let Ok(pid) = name.parse::<u32>() else {
                continue;
            };
            if let Ok(raw) = fs::read_to_string(format!("/proc/{pid}/stat")) {
                if let Some(st) = parse_proc_stat(&raw) {
                    map.insert(pid, st);
                }
            }
        }
        map
    }

    pub fn collect_tree(root_pids: &[u32]) -> Vec<u32> {
        let table = scan_proc_table();
        collect_tree_from_table(root_pids, &table)
    }

    fn collect_tree_from_table(root_pids: &[u32], table: &HashMap<u32, ProcStat>) -> Vec<u32> {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (&pid, st) in table {
            children.entry(st.ppid).or_default().push(pid);
        }
        let mut seen = HashSet::new();
        let mut queue = Vec::new();
        for &r in root_pids {
            if table.contains_key(&r) && seen.insert(r) {
                queue.push(r);
            }
        }
        let mut i = 0;
        while i < queue.len() {
            let p = queue[i];
            i += 1;
            if let Some(kids) = children.get(&p) {
                for &k in kids {
                    if seen.insert(k) {
                        queue.push(k);
                    }
                }
            }
        }
        queue
    }

    struct PrevCpu {
        at: Instant,
        ticks: HashMap<u32, u64>,
    }

    static PREV_CPU: OnceLock<Mutex<Option<PrevCpu>>> = OnceLock::new();

    pub fn sample_process_tree(root_pids: &[u32]) -> PerfSample {
        if root_pids.is_empty() {
            return PerfSample::default();
        }
        let now = Instant::now();
        let table = scan_proc_table();
        let pids = collect_tree_from_table(root_pids, &table);
        if pids.is_empty() {
            return PerfSample::default();
        }

        let mut cur_ticks = HashMap::with_capacity(pids.len());
        let mut total_rss_pages = 0u64;
        for &pid in &pids {
            if let Some(st) = table.get(&pid) {
                cur_ticks.insert(pid, st.cpu_ticks);
                total_rss_pages = total_rss_pages.saturating_add(st.rss_pages);
            }
        }

        let mut cpu_percent = 0.0_f32;
        let lock = PREV_CPU.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            if let Some(prev) = guard.as_ref() {
                let dt = now.duration_since(prev.at).as_secs_f64();
                if dt > 0.05 {
                    let mut delta_ticks = 0u64;
                    for (&pid, &ticks) in &cur_ticks {
                        if let Some(&old) = prev.ticks.get(&pid) {
                            delta_ticks = delta_ticks.saturating_add(ticks.saturating_sub(old));
                        }
                    }
                    cpu_percent = ((delta_ticks as f64) / (dt * clk_tck()) * 100.0) as f32;
                }
            }
            *guard = Some(PrevCpu {
                at: now,
                ticks: cur_ticks,
            });
        }

        PerfSample {
            cpu_percent,
            mem_mb: total_rss_pages as f32 * page_size_mb(),
            process_count: pids.len(),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn parses_proc_stat_with_parens_and_spaces_in_comm() {
            let line = "4242 (Stardew (Valley) 1.6) S 1000 4242 4242 0 -1 4194304 100 0 0 0 350 150 0 0 20 0 12 0 999 12345678 65536 18446744073709551615";
            let st = parse_proc_stat(line).expect("should parse /proc/stat");
            assert_eq!(st.ppid, 1000);
            assert_eq!(st.cpu_ticks, 500);
            assert_eq!(st.rss_pages, 65536);
        }

        #[test]
        fn samples_current_process_via_proc() {
            let pid = std::process::id();
            let s = sample_process_tree(&[pid]);
            assert!(s.process_count >= 1);
            assert!(s.mem_mb > 0.0);
        }
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn linux_descendant_pids(root_pids: &[u32]) -> Vec<u32> {
    linux_proc::collect_tree(root_pids)
}

#[cfg(target_os = "linux")]
fn sample_process_tree(root_pids: &[u32]) -> PerfSample {
    linux_proc::sample_process_tree(root_pids)
}

#[cfg(target_os = "windows")]
fn sample_process_tree(root_pids: &[u32]) -> PerfSample {
    use std::collections::HashSet;
    use std::ffi::c_void;

    if root_pids.is_empty() {
        return PerfSample::default();
    }

    type HANDLE = *mut c_void;
    type DWORD = u32;
    type BOOL = i32;

    const TH32CS_SNAPPROCESS: DWORD = 0x0000_0002;
    const PROCESS_QUERY_LIMITED_INFORMATION: DWORD = 0x1000;

    #[repr(C)]
    struct PROCESSENTRY32W {
        dw_size: DWORD,
        cnt_usage: DWORD,
        th32_process_id: DWORD,
        th32_default_heap_id: usize,
        th32_module_id: DWORD,
        cnt_threads: DWORD,
        th32_parent_process_id: DWORD,
        pc_pri_class_base: i32,
        dw_flags: DWORD,
        sz_exe_file: [u16; 260],
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FILETIME {
        dw_low_date_time: DWORD,
        dw_high_date_time: DWORD,
    }

    #[repr(C)]
    #[derive(Default)]
    struct PROCESS_MEMORY_COUNTERS {
        cb: DWORD,
        page_fault_count: DWORD,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateToolhelp32Snapshot(dw_flags: DWORD, th32_process_id: DWORD) -> HANDLE;
        fn Process32FirstW(h_snapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> BOOL;
        fn Process32NextW(h_snapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> BOOL;
        fn OpenProcess(dw_desired_access: DWORD, b_inherit_handle: BOOL, dw_process_id: DWORD) -> HANDLE;
        fn GetProcessTimes(
            h_process: HANDLE,
            lp_creation_time: *mut FILETIME,
            lp_exit_time: *mut FILETIME,
            lp_kernel_time: *mut FILETIME,
            lp_user_time: *mut FILETIME,
        ) -> BOOL;
        fn K32GetProcessMemoryInfo(
            process: HANDLE,
            ppsmem_counters: *mut PROCESS_MEMORY_COUNTERS,
            cb: DWORD,
        ) -> BOOL;
        fn CloseHandle(h_object: HANDLE) -> BOOL;
    }

    let ft_to_u64 = |ft: FILETIME| -> u64 {
        ((ft.dw_high_date_time as u64) << 32) | (ft.dw_low_date_time as u64)
    };

    // 1. Enumerate process tree via native Toolhelp snapshot (zero PowerShell!)
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if !snap.is_null() && (snap as isize) != -1 {
            let mut pe: PROCESSENTRY32W = std::mem::zeroed();
            pe.dw_size = std::mem::size_of::<PROCESSENTRY32W>() as DWORD;
            if Process32FirstW(snap, &mut pe) != 0 {
                loop {
                    pairs.push((pe.th32_process_id, pe.th32_parent_process_id));
                    if Process32NextW(snap, &mut pe) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
    }

    let mut all: HashSet<u32> = root_pids.iter().copied().collect();
    loop {
        let mut added = false;
        for &(pid, ppid) in &pairs {
            if all.contains(&ppid) && all.insert(pid) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }

    let read_cpu_and_mem = |pids: &HashSet<u32>| -> (u64, f64, usize) {
        let mut total_100ns: u64 = 0;
        let mut total_bytes: u64 = 0;
        let mut alive: usize = 0;
        for &pid in pids {
            unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if h.is_null() {
                    continue;
                }
                alive += 1;
                let (mut ct, mut et, mut kt, mut ut) = (
                    FILETIME::default(),
                    FILETIME::default(),
                    FILETIME::default(),
                    FILETIME::default(),
                );
                if GetProcessTimes(h, &mut ct, &mut et, &mut kt, &mut ut) != 0 {
                    total_100ns = total_100ns.saturating_add(ft_to_u64(kt) + ft_to_u64(ut));
                }
                let mut pmc = PROCESS_MEMORY_COUNTERS {
                    cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as DWORD,
                    ..Default::default()
                };
                if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                    total_bytes = total_bytes.saturating_add(pmc.working_set_size as u64);
                }
                CloseHandle(h);
            }
        }
        (total_100ns, total_bytes as f64 / 1_048_576.0, alive)
    };

    let started = std::time::Instant::now();
    let (t1, _, _) = read_cpu_and_mem(&all);
    std::thread::sleep(std::time::Duration::from_millis(250));
    let (t2, mem_mb, cnt) = read_cpu_and_mem(&all);
    let elapsed_100ns = (started.elapsed().as_secs_f64() * 10_000_000.0).max(1.0);
    let cpu_percent = ((t2.saturating_sub(t1)) as f64 / elapsed_100ns * 100.0).max(0.0) as f32;

    PerfSample {
        cpu_percent,
        mem_mb: mem_mb as f32,
        process_count: cnt,
    }
}

#[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
fn sample_process_tree(root_pids: &[u32]) -> PerfSample {
    use std::collections::{HashMap, HashSet};

    if root_pids.is_empty() {
        return PerfSample::default();
    }
    let Ok(out) = Command::new("ps")
        .args(["-axo", "pid=,ppid=,%cpu=,rss="])
        .output()
    else {
        return PerfSample::default();
    };
    if !out.status.success() {
        return PerfSample::default();
    }

    let mut stats: HashMap<u32, (f32, f32)> = HashMap::new();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split_whitespace();
        if let (Some(pid_s), Some(ppid_s), Some(cpu_s), Some(rss_s)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        {
            if let (Ok(pid), Ok(ppid), Ok(cpu), Ok(rss)) = (
                pid_s.parse::<u32>(),
                ppid_s.parse::<u32>(),
                cpu_s.parse::<f32>(),
                rss_s.parse::<f32>(),
            ) {
                stats.insert(pid, (cpu, rss));
                children.entry(ppid).or_default().push(pid);
            }
        }
    }

    let mut seen = HashSet::new();
    let mut queue = Vec::new();
    for &r in root_pids {
        if stats.contains_key(&r) && seen.insert(r) {
            queue.push(r);
        }
    }
    let mut i = 0;
    while i < queue.len() {
        let p = queue[i];
        i += 1;
        if let Some(kids) = children.get(&p) {
            for &k in kids {
                if seen.insert(k) {
                    queue.push(k);
                }
            }
        }
    }

    let mut total_cpu = 0.0_f32;
    let mut total_rss_kb = 0.0_f32;
    for &pid in &queue {
        if let Some(&(cpu, rss)) = stats.get(&pid) {
            total_cpu += cpu;
            total_rss_kb += rss;
        }
    }

    PerfSample {
        cpu_percent: total_cpu,
        mem_mb: total_rss_kb / 1024.0,
        process_count: queue.len(),
    }
}
