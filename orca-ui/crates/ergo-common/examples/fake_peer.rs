//! 시험용 지어낸 single-instance 상대: `fake_peer <식별자> <결과 파일>`.
//! tauri-plugin-single-instance 2.5.5 가 하는 것(리눅스 D-Bus 이름·`ExecuteCallback`, 윈도 뮤텍스·보이지 않는 창·`WM_COPYDATA`)을 그대로 흉내 낸다.
//! 준비되면 표준 출력에 `READY` 한 줄. 첫 호출을 받으면 결과 파일에 `cwd` 와 인자를 줄마다 하나씩 쓰고 0.3초 뒤 끝난다(이름·뮤텍스는 프로세스와 같이 사라진다).

#[cfg(target_os = "linux")]
fn main() {
    use std::sync::{atomic::{AtomicBool, Ordering}, Arc};
    use zbus::{blocking::connection, interface};

    struct Peer {
        out: String,
        done: Arc<AtomicBool>,
    }
    #[interface(name = "org.SingleInstance.DBus")]
    impl Peer {
        fn execute_callback(&mut self, argv: Vec<String>, cwd: String) {
            let _ = std::fs::write(&self.out, format!("{cwd}\n{}", argv.join("\n")));
            self.done.store(true, Ordering::SeqCst);
        }
    }

    let a: Vec<String> = std::env::args().collect();
    let name = format!("{}.SingleInstance", a[1]);
    let path = format!("/{}", name.replace('.', "/").replace('-', "_"));
    let done = Arc::new(AtomicBool::new(false));
    let _conn = connection::Builder::session()
        .unwrap()
        .name(name.as_str())
        .unwrap()
        .replace_existing_names(false)
        .allow_name_replacements(false)
        .serve_at(path.as_str(), Peer { out: a[2].clone(), done: done.clone() })
        .unwrap()
        .build()
        .unwrap();
    println!("READY");
    let t = std::time::Instant::now();
    while !done.load(Ordering::SeqCst) && t.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
}

#[cfg(windows)]
fn main() {
    use std::ffi::c_void;
    use std::io::Write;
    use std::sync::OnceLock;

    type H = *mut c_void;
    #[repr(C)]
    struct CopyData {
        dw_data: usize,
        cb_data: u32,
        lp_data: *const c_void,
    }
    #[repr(C)]
    struct WndClassExW {
        cb_size: u32,
        style: u32,
        wnd_proc: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
        cls_extra: i32,
        wnd_extra: i32,
        instance: H,
        icon: H,
        cursor: H,
        background: H,
        menu: *const u16,
        class: *const u16,
        icon_sm: H,
    }
    #[repr(C)]
    struct Msg {
        hwnd: H,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: [i32; 2],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> H;
        fn GetModuleHandleW(name: *const u16) -> H;
    }
    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(c: *const WndClassExW) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, param: *const c_void) -> H;
        fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(m: *mut Msg, h: H, min: u32, max: u32) -> i32;
        fn DispatchMessageW(m: *const Msg) -> isize;
        fn PostQuitMessage(code: i32);
    }
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    static OUT: OnceLock<String> = OnceLock::new();

    unsafe extern "system" fn proc_(h: H, m: u32, w: usize, l: isize) -> isize {
        if m == 0x004A {
            let cds = &*(l as *const CopyData);
            if cds.dw_data == 1543 {
                let bytes = std::slice::from_raw_parts(cds.lp_data as *const u8, cds.cb_data as usize);
                let text = String::from_utf8_lossy(bytes).replace('\0', "\n");
                let _ = std::fs::write(OUT.get().unwrap(), text);
                PostQuitMessage(0);
            }
            return 1;
        }
        DefWindowProcW(h, m, w, l)
    }

    let a: Vec<String> = std::env::args().collect();
    OUT.set(a[2].clone()).unwrap();
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 1, wide(&format!("{}-sim", a[1])).as_ptr());
        assert!(!mutex.is_null());
        let class = wide(&format!("{}-sic", a[1]));
        let inst = GetModuleHandleW(std::ptr::null());
        let c = WndClassExW { cb_size: std::mem::size_of::<WndClassExW>() as u32, style: 0, wnd_proc: proc_, cls_extra: 0, wnd_extra: 0, instance: inst, icon: std::ptr::null_mut(), cursor: std::ptr::null_mut(), background: std::ptr::null_mut(), menu: std::ptr::null(), class: class.as_ptr(), icon_sm: std::ptr::null_mut() };
        RegisterClassExW(&c);
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide(&format!("{}-siw", a[1])).as_ptr(), 0, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), inst, std::ptr::null());
        assert!(!hwnd.is_null());
        println!("READY");
        std::io::stdout().flush().unwrap();
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
}

#[cfg(not(any(target_os = "linux", windows)))]
fn main() {}
