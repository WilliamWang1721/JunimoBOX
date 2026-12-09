use std::collections::VecDeque;
#[cfg(not(target_os = "linux"))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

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
        self.cpu_points.push_back(s.cpu_percent);
        self.mem_points.push_back(s.mem_mb);
        if self.cpu_points.len() > 36 {
            self.cpu_points.pop_front();
        }
        if self.mem_points.len() > 36 {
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
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if root_pids.is_empty() {
        return PerfSample::default();
    }
    let roots = root_pids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let ps = format!(
        "$roots=@({roots}); $all=New-Object System.Collections.Generic.HashSet[int]; foreach($r in $roots){{[void]$all.Add($r)}};         $procs=Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,WorkingSetSize;         $changed=$true; while($changed){{$changed=$false; foreach($p in $procs){{if($all.Contains([int]$p.ParentProcessId) -and $all.Add([int]$p.ProcessId)){{$changed=$true}}}}}};         $mem=0.0; $cnt=0; $ids=@(); foreach($p in $procs){{if($all.Contains([int]$p.ProcessId)){{$mem+=[double]$p.WorkingSetSize; $cnt++; $ids+=[int]$p.ProcessId}}}};         $c1=0.0; foreach($id in $ids){{$gp=Get-Process -Id $id -ErrorAction SilentlyContinue; if($gp){{$c1+=$gp.CPU}}}};         Start-Sleep -Milliseconds 250;         $c2=0.0; foreach($id in $ids){{$gp=Get-Process -Id $id -ErrorAction SilentlyContinue; if($gp){{$c2+=$gp.CPU}}}};         $cpu=[math]::Max(0.0, ($c2-$c1)/0.25*100.0);         Write-Output ('{{0:F1}} {{1:F1}} {{2}}' -f $cpu, ($mem/1048576.0), $cnt)"
    );
    let Ok(out) = Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return PerfSample::default();
    };
    if !out.status.success() {
        return PerfSample::default();
    }
    let line = String::from_utf8_lossy(&out.stdout);
    let mut parts = line.split_whitespace();
    if let (Some(c), Some(m), Some(cnt)) = (parts.next(), parts.next(), parts.next()) {
        return PerfSample {
            cpu_percent: c.parse().unwrap_or(0.0),
            mem_mb: m.parse().unwrap_or(0.0),
            process_count: cnt.parse().unwrap_or(0),
        };
    }
    PerfSample::default()
}

#[cfg(all(not(target_os = "windows"), not(target_os = "linux")))]
fn sample_process_tree(root_pids: &[u32]) -> PerfSample {
    if root_pids.is_empty() {
        return PerfSample::default();
    }
    let mut all_pids: Vec<u32> = root_pids.to_vec();
    let mut i = 0;
    while i < all_pids.len() {
        let p = all_pids[i];
        i += 1;
        if let Ok(out) = Command::new("pgrep").args(["-P", &p.to_string()]).output() {
            if out.status.success() {
                for line in String::from_utf8_lossy(&out.stdout).lines() {
                    if let Ok(child) = line.trim().parse::<u32>() {
                        if !all_pids.contains(&child) {
                            all_pids.push(child);
                        }
                    }
                }
            }
        }
    }

    let pid_list = all_pids
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",");

    let Ok(out) = Command::new("ps")
        .args(["-o", "%cpu=,rss=", "-p", &pid_list])
        .output()
    else {
        return PerfSample::default();
    };
    if !out.status.success() {
        return PerfSample::default();
    }

    let mut total_cpu = 0.0_f32;
    let mut total_rss_kb = 0.0_f32;
    let mut count = 0usize;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut parts = line.split_whitespace();
        if let (Some(cpu_s), Some(rss_s)) = (parts.next(), parts.next()) {
            if let (Ok(cpu), Ok(rss)) = (cpu_s.parse::<f32>(), rss_s.parse::<f32>()) {
                total_cpu += cpu;
                total_rss_kb += rss;
                count += 1;
            }
        }
    }

    PerfSample {
        cpu_percent: total_cpu,
        mem_mb: total_rss_kb / 1024.0,
        process_count: count,
    }
}
