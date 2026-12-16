;; 시험용 적대적 가짜 팩(팩 ABI v1, 호스트 import 0개) — 제조사 값 없음. wat2wasm hostile.wat -o hostile.wasm
;; 팩이 돌려주는 (ptr, len) 이 거짓일 때 호스트가 무너지지 않는지, 호출 깊이가 실행기마다 어떻게 다른지 본다.
;; pack_call 은 도구 이름 첫 글자로 갈린다:
;;   e(echo)     입력 글자를 그대로 돌려준다
;;   h(huge)     (ptr 0, len 0xF0000000) — 선형 메모리보다 훨씬 긴 길이
;;   f(far)      (ptr 0xFFFFFFF0, len 32) — ptr+len 이 u32 를 넘는다
;;   r(rec300)   300 단 재귀한 뒤 입력을 그대로 돌려준다(wasmi 호출 깊이 200 밖, wasmtime 256 KiB 안)
;;   s(shallow)  100 단 재귀한 뒤 입력을 그대로 돌려준다(둘 다 안)
(module
  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const 4096))
  (data (i32.const 1024) "{\"abi\": 1, \"pack\": \"bad\", \"tools\": [\"echo\", \"huge\", \"far\", \"rec300\", \"shallow\"], \"catalog_files\": []}")

  (func (export "pack_abi_version") (result i32) (i32.const 1))

  (func (export "pack_alloc") (param $len i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $bump))
    (global.set $bump (i32.add (local.get $p) (local.get $len)))
    (local.get $p))

  (func (export "pack_free") (param i32 i32))

  (func (export "pack_info") (result i64)
    (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const 101)))

  (func (export "pack_load_catalog") (param i32 i32 i32 i32) (result i64) (i64.const 0))

  (func $rec (param $n i32) (result i32)
    (if (result i32) (i32.eqz (local.get $n))
      (then (i32.const 0))
      (else (i32.add (call $rec (i32.sub (local.get $n) (i32.const 1))) (i32.const 1)))))

  (func $echo (param $ip i32) (param $il i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (local.get $ip)) (i64.const 32)) (i64.extend_i32_u (local.get $il))))

  (func (export "pack_call") (param $tp i32) (param $tl i32) (param $ip i32) (param $il i32) (result i64)
    (local $c i32)
    (local.set $c (i32.load8_u (local.get $tp)))
    (if (i32.eq (local.get $c) (i32.const 101))
      (then (return (call $echo (local.get $ip) (local.get $il)))))
    (if (i32.eq (local.get $c) (i32.const 104))
      (then (return (i64.or (i64.shl (i64.const 0) (i64.const 32)) (i64.const 0xF0000000)))))
    (if (i32.eq (local.get $c) (i32.const 102))
      (then (return (i64.or (i64.shl (i64.const 0xFFFFFFF0) (i64.const 32)) (i64.const 32)))))
    (if (i32.eq (local.get $c) (i32.const 114))
      (then (drop (call $rec (i32.const 300))) (return (call $echo (local.get $ip) (local.get $il)))))
    (if (i32.eq (local.get $c) (i32.const 115))
      (then (drop (call $rec (i32.const 100))) (return (call $echo (local.get $ip) (local.get $il)))))
    (i64.const 0))
)
