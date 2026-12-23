//! CPU, RAM and GPU of one app, added up over all of its processes. Browsers
//! and many other apps do their work outside the process that owns the window.
use super::task::{ticks, times, Handle, Task};
use crate::{stats::GpuQuery, stats_math::format_bytes};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use windows::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
    UI::WindowsAndMessaging::EnumWindows,
};

/// Every process reached from `roots` by following children, each one once.
/// `keep(child, parent)` drops a child together with everything below it.
fn family(
    roots: Vec<u32>,
    parents: &[(u32, u32)],
    mut keep: impl FnMut(u32, u32) -> bool,
) -> Vec<u32> {
    let mut seen: HashSet<u32> = roots.iter().copied().collect();
    let mut found = roots;
    let mut next = 0;
    while let Some(&parent) = found.get(next) {
        next += 1;
        for &(child, _) in parents.iter().filter(|&&(_, p)| p == parent) {
            if !seen.contains(&child) && keep(child, parent) {
                seen.insert(child);
                found.push(child);
            }
        }
    }
    found
}

/// Processes with a window of their own in the Dock.
unsafe fn windowed() -> HashSet<u32> {
    unsafe extern "system" fn add(h: HWND, data: LPARAM) -> BOOL {
        if let Some(pid) = super::apps::window_pid(h, None) {
            (*(data.0 as *mut HashSet<u32>)).insert(pid);
        }
        TRUE
    }
    let mut pids = HashSet::new();
    let _ = EnumWindows(Some(add), LPARAM(std::ptr::addr_of_mut!(pids) as isize));
    pids
}

unsafe fn open(pid: u32) -> Option<Handle> {
    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
        .ok()
        .map(Handle)
}

/// Memory only this process uses, the figure Task Manager shows. Adding up
/// whole working sets would count shared memory once per process.
unsafe fn private_ram(h: HANDLE) -> Option<u64> {
    let mut mem = PROCESS_MEMORY_COUNTERS_EX2::default();
    let bytes = std::mem::size_of_val(&mem) as u32;
    if GetProcessMemoryInfo(h, std::ptr::addr_of_mut!(mem).cast(), bytes).is_ok() {
        return Some(mem.PrivateWorkingSetSize as u64);
    }
    // Before Windows 10 22H2 only the committed private size is available.
    let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
    let bytes = std::mem::size_of_val(&mem) as u32;
    GetProcessMemoryInfo(h, std::ptr::addr_of_mut!(mem).cast(), bytes).ok()?;
    Some(mem.PrivateUsage as u64)
}

unsafe fn processor_time() -> Option<u64> {
    let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
    // Kernel time includes idle time, so this is all the time there was.
    GetSystemTimes(None, Some(&mut kernel), Some(&mut user)).ok()?;
    Some(ticks(kernel) + ticks(user))
}

/// Processor time used by each process, by ID and start time.
type Used = HashMap<(u32, u64), u64>;

/// Share of the whole PC used between two readings. A process seen only once
/// has no usage to compare yet.
fn cpu_share(before: &Used, now: &Used, elapsed: u64) -> f64 {
    let used: u64 = now
        .iter()
        .filter_map(|(id, t)| Some(t.saturating_sub(*before.get(id)?)))
        .sum();
    (100. * used as f64 / elapsed.max(1) as f64).min(100.)
}

fn line(cpu: f64, ram: u64, gpu: Option<f32>) -> String {
    let gpu = gpu.map_or("–".into(), |v| format!("{v:.1}%"));
    format!("CPU {cpu:.1}%  ·  RAM {}  ·  GPU {gpu}", format_bytes(ram))
}

pub(super) struct Meter {
    task: Task,
    gpu: Option<GpuQuery>,
    used: Used,
    total: u64,
}

impl Meter {
    pub(super) fn new(task: &Task) -> Option<Self> {
        // The GPU counter is slow to open. Start the CPU clock after it.
        let gpu = GpuQuery::new();
        let mut meter = Self {
            task: task.clone(),
            gpu,
            used: Used::new(),
            total: 0,
        };
        unsafe {
            meter.used = meter.processes()?.0;
            meter.total = processor_time()?;
        }
        Some(meter)
    }

    /// Processor time and private memory of every process in the app.
    unsafe fn processes(&self) -> Option<(Used, u64)> {
        // Stops the readings once the app has closed or its ID was reused.
        if !self.task.is_current() {
            return None;
        }
        let snapshot = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut p = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut parents = Vec::new();
        let mut roots = vec![self.task.pid()];
        let name = Path::new(self.task.path()).file_name()?.to_string_lossy();
        let mut more = Process32FirstW(snapshot.0, &mut p);
        while more.is_ok() {
            let pid = p.th32ProcessID;
            parents.push((pid, p.th32ParentProcessID));
            let len = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
            if pid != roots[0]
                && String::from_utf16_lossy(&p.szExeFile[..len]).eq_ignore_ascii_case(&name)
                && super::task::process_file(pid).is_some_and(|f| self.task.matches_path(&f))
            {
                roots.push(pid);
            }
            more = Process32NextW(snapshot.0, &mut p);
        }
        let separate = windowed();
        let started = |pid| Some(times(open(pid)?.0)?.0);
        let all = family(roots, &parents, |child, parent| {
            // An app started from this one counts for itself. A parent ID can
            // also belong to a newer process that reused it.
            child != std::process::id()
                && !separate.contains(&child)
                && started(child) >= started(parent)
        });
        let (mut used, mut ram) = (Used::new(), 0);
        for pid in all {
            let Some(h) = open(pid) else { continue };
            if let Some((start, time)) = times(h.0) {
                used.insert((pid, start), time);
            }
            ram += private_ram(h.0).unwrap_or(0);
        }
        Some((used, ram))
    }

    /// Usage since the last reading, or None once the app has closed.
    pub(super) fn read(&mut self) -> Option<String> {
        let (used, ram) = unsafe { self.processes()? };
        let total = unsafe { processor_time()? };
        let cpu = cpu_share(&self.used, &used, total.saturating_sub(self.total));
        let pids: HashSet<u32> = used.keys().map(|&(pid, _)| pid).collect();
        let gpu = self.gpu.as_mut().and_then(|q| q.sample_for(&pids));
        self.used = used;
        self.total = total;
        Some(line(cpu, ram, gpu))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_count_and_separate_apps_do_not() {
        // 1 → 2 → 3, 1 → 4 (another app) → 5, and 9 belongs to nobody here.
        let parents = [(2, 1), (3, 2), (4, 1), (5, 4), (9, 8), (1, 3)];
        let all = family(vec![1, 7], &parents, |child, _| child != 4);
        assert_eq!(all, [1, 7, 2, 3]);
    }

    #[test]
    fn cpu_adds_up_processes_and_skips_new_ones() {
        let before = Used::from([((1, 0), 100), ((2, 0), 50), ((3, 0), 900)]);
        // 3 closed and its ID went to a new process.
        let now = Used::from([((1, 0), 150), ((2, 0), 100), ((3, 7), 500)]);
        assert_eq!(cpu_share(&before, &now, 1000), 10.);
        assert_eq!(cpu_share(&before, &now, 0), 100.);
    }

    #[test]
    fn a_missing_gpu_reading_is_not_shown_as_zero() {
        let mb = 1024 * 1024;
        assert_eq!(
            line(4.23, 1536 * mb, Some(0.)),
            "CPU 4.2%  ·  RAM 1.5 GB  ·  GPU 0.0%"
        );
        assert!(line(0., 128 * mb, None).ends_with("RAM 128 MB  ·  GPU –"));
    }

    #[test]
    #[ignore = "reads usage of the process in VENU_PROBE_PID, changes nothing"]
    fn usage_probe() {
        let pid = std::env::var("VENU_PROBE_PID").unwrap().parse().unwrap();
        let task = Task::capture(pid).expect("a normal running app");
        let start = std::time::Instant::now();
        let mut meter = Meter::new(&task).unwrap();
        println!("opened in {:?}", start.elapsed());
        for wait in [400, 1000, 1000, 1000] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            let t = std::time::Instant::now();
            println!("{} (took {:?})", meter.read().unwrap(), t.elapsed());
        }
        println!("{} processes", meter.used.len());
        let worker = super::super::apps::Worker::new();
        for _ in 0..4 {
            let t = std::time::Instant::now();
            worker.request.send((vec![], true)).unwrap();
            worker.result.recv().unwrap();
            println!("window list took {:?}", t.elapsed());
        }
    }
}
