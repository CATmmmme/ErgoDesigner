// 한 파일 판(R0635): WebView2Loader.dll 을 exe 안에 넣고, 처음 부를 때 풀어 읽는다.
// 윈도 GNU 대상은 로더를 DLL 로만 이어 붙일 수 있어(webview2-com-sys 0.39.1 src/lib.rs `link_webview2`: msvc 만 정적 .lib, 그 밖은 `WebView2Loader.dll` 임포트)
// exe 가 뜨기 전에 윈도가 옆 폴더에서 이 DLL 을 찾고, 없으면 "WebView2Loader.dll 을 찾을 수 없다"며 못 뜬다.
// 그래서 wry 가 부르는 함수 둘을 여기서 같은 이름으로 정의한다 — 링커가 임포트 라이브러리를 끌어오지 않아 exe 의 임포트 표에서 로더가 빠진다.
// 확인: exe 임포트 표에 WebView2Loader.dll 이 없어야 한다(옛 scripts/check_one_exe.sh 는 R0748 단독판 접기로 걷음 — 이 파일은 단독판 갈래라 2단계에서 함께 걷는다). wry 를 올려 부르는 로더 함수가 늘면 여기에 더한다.
//
// 읽는 차례: ① exe 옆 WebView2Loader.dll(설치 판은 예전과 똑같이) ② exe 안 사본을 %LOCALAPPDATA%\app.odyssey.notes\loader\ 에 풀어 읽기(이미 같은 내용이면 다시 쓰지 않음)
// ③ 둘 다 안 되면 윈도 기본 찾기. 모두 실패하면 HRESULT 오류를 돌려줘 wry 가 평소 실패 길로 간다.
// shortcut: 풀어 둔 사본을 읽기 직전에 바꿔치는 같은 사용자 권한 공격은 막지 않는다(exe 를 바꿀 수 있는 쪽과 같은 권한), 이름이 내용 해시라 낡은 판과 섞이지는 않는다.
// 로더 DLL 은 webview2-com-sys 0.39.1 의 x64/WebView2Loader.dll 그대로(sha256 은 vendor/WebView2Loader.dll.sha256) — 그 크레이트를 올리면 같이 바꾼다.

use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static DLL: &[u8] = include_bytes!("../vendor/WebView2Loader.dll");
const LOADER: &str = "WebView2Loader.dll";
const E_MOD_NOT_FOUND: i32 = 0x8007007Eu32 as i32; // HRESULT_FROM_WIN32(ERROR_MOD_NOT_FOUND)

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn load_path(p: &Path) -> *mut c_void {
    unsafe { LoadLibraryW(wide(p).as_ptr()) }
}

/// 풀어 둘 자리의 파일 — 이름에 내용 해시를 넣어 판이 다른 사본과 섞이지 않게 한다
fn extracted() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    let dir = PathBuf::from(base).join("app.odyssey.notes").join("loader");
    let h = Sha256::digest(DLL);
    let name = format!("WebView2Loader-{}.dll", h[..8].iter().map(|b| format!("{b:02x}")).collect::<String>());
    let path = dir.join(name);
    if std::fs::read(&path).map(|b| b == DLL).unwrap_or(false) {
        return Some(path);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let tmp = dir.join(format!(".{}.tmp", std::process::id()));
    std::fs::write(&tmp, DLL).ok()?;
    // 다른 창이 같은 판을 먼저 놓아 읽는 중이면 이름 바꾸기가 거절될 수 있다 — 내용이 같으면 그대로 쓴다
    let placed = std::fs::rename(&tmp, &path).is_ok() || std::fs::read(&path).map(|b| b == DLL).unwrap_or(false);
    let _ = std::fs::remove_file(&tmp);
    placed.then_some(path)
}

fn module() -> usize {
    static M: OnceLock<usize> = OnceLock::new();
    *M.get_or_init(|| {
        let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(LOADER))).filter(|p| p.is_file());
        let mut m = beside.map(|p| load_path(&p)).unwrap_or(std::ptr::null_mut());
        if m.is_null() {
            m = extracted().map(|p| load_path(&p)).unwrap_or(std::ptr::null_mut());
        }
        if m.is_null() {
            m = load_path(Path::new(LOADER));
        }
        m as usize
    })
}

fn proc(name: &'static str) -> usize {
    let m = module();
    if m == 0 {
        return 0;
    }
    unsafe { GetProcAddress(m as *mut c_void, name.as_ptr()) as usize }
}

macro_rules! forward {
    ($name:ident($($a:ident: $t:ty),*)) => {
        #[no_mangle]
        pub unsafe extern "system" fn $name($($a: $t),*) -> i32 {
            static P: OnceLock<usize> = OnceLock::new();
            let f = *P.get_or_init(|| proc(concat!(stringify!($name), "\0")));
            if f == 0 {
                return E_MOD_NOT_FOUND;
            }
            let f: unsafe extern "system" fn($($t),*) -> i32 = std::mem::transmute(f);
            f($($a),*)
        }
    };
}

// 시그니처는 webview2-com-sys 0.39.1 src/bindings.rs 의 `link!` 줄과 같다(HRESULT = i32, PCWSTR = *const u16)
forward!(CreateCoreWebView2EnvironmentWithOptions(browser_folder: *const u16, user_data: *const u16, options: *mut c_void, handler: *mut c_void));
forward!(GetAvailableCoreWebView2BrowserVersionString(browser_folder: *const u16, version: *mut *mut u16));
