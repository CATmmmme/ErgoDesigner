//! venv 실행기와 실제 Python을 같은 Job에 넣는다. 추가 크레이트 없이 Win32 API만 사용.
use std::ffi::c_void;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::process::Child;

type Handle = *mut c_void;
#[repr(C)]
#[derive(Default)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    min_ws: usize,
    max_ws: usize,
    active: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
}
#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    basic: BasicLimits,
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peak_process: usize,
    peak_job: usize,
}
#[repr(C)]
#[derive(Default)]
struct Memory {
    cb: u32,
    faults: u32,
    peak_ws: usize,
    ws: usize,
    peak_paged: usize,
    paged: usize,
    peak_nonpaged: usize,
    nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}
#[repr(C)]
struct Pids {
    assigned: u32,
    count: u32,
    ids: [usize; 64],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: Handle, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, data: Handle, len: u32) -> i32;
    fn QueryInformationJobObject(
        job: Handle,
        class: i32,
        data: Handle,
        len: u32,
        returned: *mut u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
}
#[link(name = "psapi")]
unsafe extern "system" {
    fn GetProcessMemoryInfo(process: Handle, memory: *mut Memory, size: u32) -> i32;
}
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtResumeProcess(process: Handle) -> i32;
}

pub struct Job(Handle);
// Job 핸들은 스레드 사이에 옮겨도 안전한 커널 핸들이다(앱 상태 Selector 를 Mutex 로 공유하려면 Send 가 필요).
unsafe impl Send for Job {}
impl Job {
    pub fn attach_and_resume(child: &Child) -> io::Result<Self> {
        // 호출자는 CREATE_SUSPENDED 사용: 실행기 자식이 Job 배정 전에 생기는 경쟁을 막는다.
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null_mut(), std::ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(handle);
            let mut limits = ExtendedLimits::default();
            limits.basic.flags = 0x2000; // JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            if SetInformationJobObject(
                handle,
                9,
                (&mut limits as *mut ExtendedLimits).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) == 0
                || AssignProcessToJobObject(handle, child.as_raw_handle()) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let status = NtResumeProcess(child.as_raw_handle());
            if status < 0 {
                return Err(io::Error::other(format!("NtResumeProcess: {status}")));
            }
            Ok(job)
        }
    }

    pub fn memory(&self) -> io::Result<Vec<(u32, u64)>> {
        let mut pids = Pids {
            assigned: 0,
            count: 0,
            ids: [0; 64],
        };
        let mut rows = Vec::new();
        unsafe {
            if QueryInformationJobObject(
                self.0,
                3,
                (&mut pids as *mut Pids).cast(),
                std::mem::size_of_val(&pids) as u32,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            for raw in &pids.ids[..pids.count as usize] {
                let pid = *raw as u32;
                let handle = OpenProcess(0x0400 | 0x0010, 0, pid); // QUERY_INFORMATION | VM_READ
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let mut memory = Memory {
                    cb: std::mem::size_of::<Memory>() as u32,
                    ..Memory::default()
                };

                let ok = GetProcessMemoryInfo(handle, &mut memory, memory.cb);
                let error = io::Error::last_os_error();
                CloseHandle(handle);
                if ok == 0 {
                    return Err(error);
                }
                rows.push((pid, memory.ws as u64));
            }
        }
        Ok(rows)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
