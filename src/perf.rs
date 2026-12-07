use std::collections::VecDeque;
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

#[cfg(not(target_os = "windows"))]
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
