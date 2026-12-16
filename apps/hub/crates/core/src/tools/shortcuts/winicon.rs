//! Windows 아이콘 → RGBA 픽셀(`cfg(windows)`). 원본: core/winicon.py(`icon_count`·`extract_rgba`·`hicon_rgba`) + ui/tabs/shortcuts.py `shell_icon_rgba`.
//! 못 꺼내면 0·`None` — 예외를 내지 않는다(원본 같음). 리눅스에서는 안 돌아서 실물 확인은 윈도에서 한다(docs/tools/shortcuts.md '확인 못 한 것').

use std::sync::Mutex;

use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{GetDC, GetDIBits, GetObjectW, ReleaseDC, DeleteObject, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, HICON, ICONINFO};

use super::icons::Rgba;

/// 같은 API 를 두 스레드가 동시에 부르면 한쪽이 빈손이 된다(원본 `_LOCK`·`_ICON_LOCK` 실측) — 한 번에 하나.
static LOCK: Mutex<()> = Mutex::new(());

fn wide(path: &str) -> Vec<u16> {
    path.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn del(h: HBITMAP) {
    if !h.0.is_null() {
        let _ = DeleteObject(HGDIOBJ(h.0));
    }
}

/// 32bpp 위→아래 순서로 비트맵 픽셀을 BGRA 로.
unsafe fn bits(hbm: HBITMAP, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    let hdc = GetDC(None);
    let n = GetDIBits(hdc, hbm, 0, h as u32, Some(buf.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
    ReleaseDC(None, hdc);
    (n != 0).then_some(buf)
}

/// HICON → RGBA. 알파가 없는 옛 아이콘은 마스크로 투명도(원본 `hicon_rgba`). `limit` 보다 큰 아이콘은 `None`. 아이콘은 지우지 않는다.
fn hicon_rgba(hicon: HICON, limit: i32) -> Option<Rgba> {
    if hicon.0.is_null() {
        return None;
    }
    unsafe {
        let mut ii = ICONINFO::default();
        if GetIconInfo(hicon, &mut ii).is_err() || ii.hbmColor.0.is_null() {
            del(ii.hbmColor);
            del(ii.hbmMask);
            return None;
        }
        let out = (|| {
            let mut bm = BITMAP::default();
            GetObjectW(HGDIOBJ(ii.hbmColor.0), std::mem::size_of::<BITMAP>() as i32, Some((&mut bm as *mut BITMAP).cast()));
            let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
            if !(0 < w && w <= limit && 0 < h && h <= limit) {
                return None;
            }
            let col = bits(ii.hbmColor, w, h)?;
            let (px, _) = col.as_chunks::<4>();
            let has_alpha = px.iter().any(|p| p[3] != 0);
            let mask = if has_alpha { None } else { bits(ii.hbmMask, w, h) };
            let mut rgba = Vec::with_capacity(col.len());
            for (i, p) in px.iter().enumerate() {
                let a = if has_alpha {
                    p[3]
                } else if mask.as_ref().is_some_and(|m| m[i * 4] != 0) {
                    0
                } else {
                    255
                };
                rgba.extend_from_slice(&[p[2], p[1], p[0], a]);
            }
            Some(Rgba { w: w as u32, h: h as u32, data: rgba })
        })();
        del(ii.hbmColor);
        del(ii.hbmMask);
        out
    }
}

/// `.ico`/`.exe`/`.dll` 에 든 아이콘 수.
pub fn icon_count(path: &str) -> u32 {
    if path.is_empty() {
        return 0;
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = wide(path);
    unsafe { ExtractIconExW(PCWSTR(w.as_ptr()), -1, None, None, 0) }
}

/// `index` 번 아이콘을 `size` px 로.
pub fn extract_rgba(path: &str, index: i32, size: i32) -> Option<Rgba> {
    if path.is_empty() {
        return None;
    }
    let mut name = [0u16; 260];
    let w: Vec<u16> = path.encode_utf16().collect();
    if w.len() >= name.len() {
        return None; // PrivateExtractIconsW 는 MAX_PATH 까지만
    }
    name[..w.len()].copy_from_slice(&w);
    let mut h = [HICON(std::ptr::null_mut())];
    let mut iid = 0u32;
    let n = {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { PrivateExtractIconsW(&name, index, size, size, Some(&mut h), Some(&mut iid), 0) }
    };
    if n == 0 || n == u32::MAX || h[0].0.is_null() {
        return None;
    }
    let out = hicon_rgba(h[0], 512);
    unsafe {
        let _ = DestroyIcon(h[0]);
    }
    out
}

/// 파일·폴더의 셸 아이콘(큰 아이콘). 호출 스레드마다 COM 을 켠다(원본 `scan_items` 가 워커 스레드에서 `CoInitializeEx`).
pub fn shell_icon_rgba(path: &str) -> Option<Rgba> {
    if path.is_empty() {
        return None;
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = wide(path);
    unsafe {
        let co = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut info = SHFILEINFOW::default();
        let r = SHGetFileInfoW(
            PCWSTR(w.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        let out = if r != 0 && !info.hIcon.0.is_null() { hicon_rgba(info.hIcon, 256) } else { None };
        if !info.hIcon.0.is_null() {
            let _ = DestroyIcon(info.hIcon);
        }
        if co {
            CoUninitialize();
        }
        out
    }
}
