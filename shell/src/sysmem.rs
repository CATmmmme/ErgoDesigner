//! 시험(--bench)용 프로세스 재기: 이 프로세스와 모든 자손(웹 엔진 프로세스)의 메모리 합, 프로세스가 뜬 뒤 흐른 시간.
use serde_json::{json, Value};

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use std::{collections::HashMap, fs};

    fn kb_field(text: &str, key: &str) -> u64 {
        text.lines().find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)).and_then(|n| n.parse().ok()).unwrap_or(0)
    }

    /// 리눅스: RSS 합과 PSS 합(공유 메모리를 나눠 센 값, `smaps_rollup`) — MB
    pub fn tree() -> Value {
        let mut kids: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
        for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else { continue };
            let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
            let ppid: u32 = stat[close + 2..].split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            kids.entry(ppid).or_default().push((pid, stat[open + 1..close].to_string()));
        }
        let mut procs = vec![];
        let mut stack = vec![(std::process::id(), "ergo-designer".to_string())];
        while let Some((pid, comm)) = stack.pop() {
            if let Ok(sm) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
                procs.push((comm, kb_field(&sm, "Rss:"), kb_field(&sm, "Pss:")));
            }
            stack.extend(kids.get(&pid).cloned().unwrap_or_default());
        }
        let mb = |kb: u64| (kb as f64 / 1024.0 * 10.0).round() / 10.0;
        json!({
            "count": procs.len(),
            "web_engine_procs": procs.iter().filter(|p| p.0.starts_with("WebKitWebProces")).count(),
            "rss_mb": mb(procs.iter().map(|p| p.1).sum()),
            "pss_mb": mb(procs.iter().map(|p| p.2).sum()),
        })
    }

    /// /proc 의 시작 시각(1/100초 단위)을 쓰므로 10ms 쯤 어긋난다.
    pub fn process_age_ms() -> Option<u64> {
        let stat = fs::read_to_string("/proc/self/stat").ok()?;
        let start: u64 = stat[stat.rfind(')')? + 2..].split_whitespace().nth(19)?.parse().ok()?;
        let up: f64 = fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
        Some(((up - start as f64 / 100.0) * 1000.0) as u64)
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
        System::{
            Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
            ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX},
            SystemInformation::GetSystemTimeAsFileTime,
            Threading::{GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    };

    /// 윈도: 작업 집합 합과 전용 메모리(PrivateUsage) 합 — MB. 기준 실측(bench/baseline.ps1)의 WorkingSet64·PrivateMemorySize64 와 같은 뜻.
    pub fn tree() -> Value {
        let mut all: Vec<(u32, u32, String)> = vec![];
        // SAFETY: 이 함수 안에서 만든 스냅샷 핸들만 쓰고 닫는다. PROCESSENTRY32W 는 dwSize 를 채운 뒤 넘긴다.
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return json!({ "error": "CreateToolhelp32Snapshot 실패" });
            }
            let mut e: PROCESSENTRY32W = zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e);
            while ok != 0 {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                all.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
                ok = Process32NextW(snap, &mut e);
            }
            CloseHandle(snap);
        }
        // 윈도는 부모가 죽어도 자식의 부모 번호를 그대로 둔다 — 번호가 다시 쓰이면 남의 프로세스가 자손으로 잡힌다.
        // 그래서 자식은 부모보다 늦게 만들어진 것만 받는다.
        // SAFETY: 인자 없는 조회 함수.
        let mut ids = vec![unsafe { GetCurrentProcessId() }];
        let mut i = 0;
        while i < ids.len() {
            let parent = ids[i];
            let parent_t = created(parent);
            let kids: Vec<u32> = all.iter().filter(|p| p.1 == parent && !ids.contains(&p.0) && created(p.0) >= parent_t).map(|p| p.0).collect();
            ids.extend(kids);
            i += 1;
        }
        let (mut ws, mut private, mut counted) = (0u64, 0u64, 0);
        let mut by_name = std::collections::BTreeMap::<String, u32>::new();
        for pid in &ids {
            // SAFETY: 열고 읽고 닫는다. 카운터 구조체는 cb 를 크기로 채워 넘긴다(PROCESS_MEMORY_COUNTERS_EX 는 PROCESS_MEMORY_COUNTERS 의 확장).
            unsafe {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, *pid);
                if h.is_null() {
                    continue;
                }
                let mut c: PROCESS_MEMORY_COUNTERS_EX = zeroed();
                c.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                if GetProcessMemoryInfo(h, &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS, c.cb) != 0 {
                    ws += c.WorkingSetSize as u64;
                    private += c.PrivateUsage as u64;
                    counted += 1;
                    if let Some(p) = all.iter().find(|p| p.0 == *pid) {
                        *by_name.entry(p.2.to_lowercase()).or_default() += 1;
                    }
                }
                CloseHandle(h);
            }
        }
        let mb = |b: u64| (b as f64 / 1048576.0 * 10.0).round() / 10.0;
        json!({ "count": counted, "web_engine_procs": by_name.get("msedgewebview2.exe").copied().unwrap_or(0), "by_name": by_name, "working_set_mb": mb(ws), "private_mb": mb(private) })
    }

    /// 프로세스가 만들어진 시각(FILETIME 100ns). 못 열면 None.
    fn created(pid: u32) -> Option<u64> {
        // SAFETY: 열고 읽고 닫는다.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
            let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0;
            CloseHandle(h);
            ok.then(|| (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
        }
    }

    pub fn process_age_ms() -> Option<u64> {
        // SAFETY: 자기 프로세스의 시각을 읽기만 한다.
        unsafe {
            let (mut created, mut exit, mut kernel, mut user, mut now): (FILETIME, FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
            if GetProcessTimes(GetCurrentProcess(), &mut created, &mut exit, &mut kernel, &mut user) == 0 {
                return None;
            }
            GetSystemTimeAsFileTime(&mut now);
            let ft = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
            Some(ft(now).saturating_sub(ft(created)) / 10_000)
        }
    }
}

pub use imp::{process_age_ms, tree};
