//! 풀 때 0 으로 덮는 전역 할당기(R0625 결함 찾기 A).
//! WASM 선형 메모리는 JS 가 통째로 읽을 수 있고, 일반 할당기는 풀린 칸을 지우지 않아 scrypt 의 도출 키·중간 블록·암호 글 사본이 호출이 끝난 뒤에도 남는다
//! (옛 JS 판은 `B.fill(0)`·`V.fill(0)`·`raw.fill(0)` 으로 지웠다). 이 껍데기는 모든 `dealloc`·`realloc` 에서 풀리는 칸을 0 으로 덮어
//! 붙임 JS 의 인자 사본·크레이트 내부 V·B·반환 사본을 한 번에 지운다. 시간은 덮는 바이트 수에 비례한다(scrypt N=32768·r=8 의 V 32 MiB 는 `docs/설계도.md` 'Rust 순수 논리' 측정).
//! 스택(HMAC 패드 등)은 할당기 밖이라 `wipe_stack` 이 따로 덮는다.

use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{compiler_fence, Ordering};

pub struct ZeroingAlloc;

/// 0 으로 덮는다. 곧 풀릴 칸이라 최적화가 "죽은 쓰기"로 지우지 못하게 `black_box` 와 울타리를 둔다
#[inline(never)]
unsafe fn wipe(ptr: *mut u8, len: usize) {
    std::ptr::write_bytes(ptr, 0, len);
    compiler_fence(Ordering::SeqCst);
    black_box(ptr);
}

unsafe impl GlobalAlloc for ZeroingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        System.alloc_zeroed(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        wipe(ptr, layout.size());
        System.dealloc(ptr, layout)
    }

    /// 제자리에서 늘리면 옛 칸을 지울 수 없으므로 새 칸에 복사하고 옛 칸을 덮은 뒤 푼다
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let Ok(new_layout) = Layout::from_size_align(new_size, layout.align()) else { return std::ptr::null_mut() };
        let new_ptr = System.alloc(new_layout);
        if !new_ptr.is_null() {
            std::ptr::copy_nonoverlapping(ptr, new_ptr, layout.size().min(new_size));
            wipe(ptr, layout.size());
            System.dealloc(ptr, layout);
        }
        new_ptr
    }
}

#[global_allocator]
static ALLOC: ZeroingAlloc = ZeroingAlloc;

/// 방금 끝난 호출이 스택에 남긴 값(HMAC 패드·salsa 상태 등)을 덮는다. 스택은 아래로 자라므로 지금 깊이보다 아래 칸을 넓게 쓴다
#[inline(never)]
pub fn wipe_stack() {
    let mut pad = [0u8; 16 * 1024];
    black_box(&mut pad);
}
