//! 팩이 돌려준 (ptr, len) 이 거짓일 때 호스트가 그 길이만큼 먼저 메모리를 잡지 않는지 본다(결함 찾기 1회차 #1, R0625·R0626).
//! 시험용 전역 할당기가 한 번에 요청된 가장 큰 크기를 센다 — 이 파일에는 이 시험만 둔다(전역 할당기는 시험 바이너리 전체에 걸린다).
#![cfg(feature = "wasm")]
use pad_sel::wasm::{Backend, Fail, WasmPack};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

static BIGGEST: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: 모든 호출을 `System` 에 그대로 넘기고 요청 크기만 센다.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        BIGGEST.fetch_max(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        BIGGEST.fetch_max(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        BIGGEST.fetch_max(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

const HOSTILE: &[u8] = include_bytes!("fixtures/wasm/hostile.wasm");

fn hostile(backend: Backend) -> WasmPack {
    let tools: BTreeSet<String> = ["echo", "huge", "far", "rec300", "shallow"].iter().map(|t| (*t).to_owned()).collect();
    WasmPack::from_bytes("bad", &tools, &[], HOSTILE, vec![], backend, backend.limits(), 1).unwrap_or_else(|e| panic!("{backend:?}: {e}"))
}

fn backends() -> Vec<Backend> {
    #[cfg(feature = "wasmtime")]
    return vec![Backend::Wasmi, Backend::Wasmtime];
    #[cfg(not(feature = "wasmtime"))]
    vec![Backend::Wasmi]
}

#[test]
fn a_lying_result_length_is_refused_before_anything_that_big_is_allocated() {
    for b in backends() {
        let pack = hostile(b);
        // 선형 메모리 한 쪽(64 KiB)뿐인데 길이가 3.75 GiB 라고 거짓말하는 팩 / ptr+len 이 u32 를 넘는 팩.
        for tool in ["huge", "far"] {
            BIGGEST.store(0, Ordering::Relaxed);
            let result = pack.call(tool, "{}");
            let biggest = BIGGEST.load(Ordering::Relaxed);
            assert!(matches!(result, Err(Fail::Abi(_))), "{b:?} {tool}: {result:?}");
            assert!(biggest < (256 << 20), "{b:?} {tool}: 거짓 길이대로 {biggest} 바이트를 먼저 잡으려 했다");
            assert_eq!(pack.run("echo", "{}"), "{}", "{b:?}: 그 뒤에도 이어서 답한다");
        }
    }
}
