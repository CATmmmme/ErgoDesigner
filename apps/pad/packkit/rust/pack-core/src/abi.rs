//! WASM 내보내기(`wasm32-unknown-unknown`, 호스트 import 0). 호스트가 선형 메모리에 글자를 써 넣고 한 번 부른다.
//!
//! | 내보내기 | 인자 | 반환 |
//! |---|---|---|
//! | `pack_abi_version` | – | `u32` |
//! | `pack_alloc` | `len: u32` | `ptr: u32` — 호스트가 글자를 쓸 칸 |
//! | `pack_free` | `ptr: u32, len: u32` | – — `pack_alloc` 칸·반환 글자 칸 해제 |
//! | `pack_info` | – | 글자 `u64` |
//! | `pack_load_catalog` | 이름 `(ptr,len)`, 내용 `(ptr,len)` | `0`(성공) 또는 오류 글자 `u64` |
//! | `pack_call` | 도구 `(ptr,len)`, 입력 JSON `(ptr,len)` | 결과 JSON 글자 `u64` |
//!
//! 글자 `u64` = `(ptr << 32) | len`. 호스트가 읽고 `pack_free(ptr, len)` 으로 돌려준다. 입력 칸은 호스트가 `pack_free` 한다.
//! 내보내기 함수는 `export_pack!(PackType)` 가 팩 크레이트 안에 만든다(cdylib 이 심볼을 지니도록). `unsafe` 는 이 파일의 도우미 안에만 있다.

/// 반환 글자 칸을 호스트에 넘긴다(`pack_free` 로 돌려받는다).
pub fn give(text: String) -> u64 {
    let boxed = text.into_bytes().into_boxed_slice();
    let len = boxed.len() as u64;
    let ptr = Box::into_raw(boxed) as *mut u8 as usize as u64;
    (ptr << 32) | len
}

/// 호스트가 쓴 칸을 바이트로 본다.
pub fn bytes<'a>(ptr: u32, len: u32) -> &'a [u8] {
    // SAFETY: 호스트가 `pack_alloc` 으로 받은 칸에 글자를 쓰고 이 호출 동안 건드리지 않는다는 ABI 약속이다.
    unsafe { std::slice::from_raw_parts(ptr as usize as *const u8, len as usize) }
}

/// 호스트가 쓴 칸을 UTF-8 글자로 본다(아니면 빈 글자).
pub fn text<'a>(ptr: u32, len: u32) -> &'a str {
    std::str::from_utf8(bytes(ptr, len)).unwrap_or("")
}

/// `pack_alloc`.
pub fn alloc(len: u32) -> u32 {
    let boxed = vec![0u8; len as usize].into_boxed_slice();
    Box::into_raw(boxed) as *mut u8 as usize as u32
}

/// `pack_free`.
pub fn free(ptr: u32, len: u32) {
    // SAFETY: `alloc`·`give` 가 낸 칸(길이 같음)만 한 번 돌려받는다.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as usize as *mut u8, len as usize)) });
}

/// 팩 크레이트의 wasm 전용 모듈(`#[allow(unsafe_code)]`) 안에서 ABI v1 내보내기 여섯 개를 만든다. `$pack` 은 [`crate::PackApi`] 를 구현한 타입.
#[macro_export]
macro_rules! export_pack {
    ($pack:ty) => {
        ::std::thread_local! {
            static PACK: ::std::cell::RefCell<$pack> = ::std::cell::RefCell::new(<$pack as ::std::default::Default>::default());
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_abi_version() -> u32 {
            $crate::ABI_VERSION
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_alloc(len: u32) -> u32 {
            $crate::abi::alloc(len)
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_free(ptr: u32, len: u32) {
            $crate::abi::free(ptr, len)
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_info() -> u64 {
            $crate::abi::give(<$pack as $crate::PackApi>::info())
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_load_catalog(name_ptr: u32, name_len: u32, data_ptr: u32, data_len: u32) -> u64 {
            let (name, data) = (
                $crate::abi::text(name_ptr, name_len),
                $crate::abi::bytes(data_ptr, data_len),
            );
            match PACK.with(|p| <$pack as $crate::PackApi>::load_catalog(&mut p.borrow_mut(), name, data)) {
                Ok(()) => 0,
                Err(e) => $crate::abi::give(e),
            }
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn pack_call(tool_ptr: u32, tool_len: u32, in_ptr: u32, in_len: u32) -> u64 {
            $crate::abi::give(PACK.with(|p| {
                <$pack as $crate::PackApi>::call(
                    &p.borrow(),
                    $crate::abi::text(tool_ptr, tool_len),
                    $crate::abi::text(in_ptr, in_len),
                )
            }))
        }
    };
}
