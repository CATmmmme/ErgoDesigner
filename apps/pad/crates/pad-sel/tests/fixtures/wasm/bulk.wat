;; 시험용 가짜 팩(팩 ABI v1, 호스트 import 0개) — 제조사 값 없음. wat2wasm bulk.wat -o bulk.wasm
;; 선형 메모리 한 번에 훑는 대량 명령(memory.fill·memory.copy)을 끝없이 도는 팩: 연료가 바이트 수에 비례해 줄어드는지(명령 하나를 1 로만 세면 연료가 시간 상한 구실을 못 한다)를 본다.
;; pack_call 은 도구 이름 첫 글자로 갈린다:
;;   e(echo)  입력 글자를 그대로 돌려준다
;;   f(fill)  48 MiB 로 키운 메모리를 memory.fill 로 끝없이 채운다
;;   c(copy)  48 MiB 로 키운 메모리의 반을 memory.copy 로 끝없이 옮긴다
(module
  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const 4096))
  (data (i32.const 1024) "{\"abi\": 1, \"pack\": \"bulk\", \"tools\": [\"echo\", \"fill\", \"copy\"], \"catalog_files\": []}")

  (func (export "pack_abi_version") (result i32) (i32.const 1))

  (func (export "pack_alloc") (param $len i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $bump))
    (global.set $bump (i32.add (local.get $p) (local.get $len)))
    (local.get $p))

  (func (export "pack_free") (param i32 i32))

  (func (export "pack_info") (result i64)
    (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const 82)))

  (func (export "pack_load_catalog") (param i32 i32 i32 i32) (result i64) (i64.const 0))

  (func $echo (param $ip i32) (param $il i32) (result i64)
    (i64.or (i64.shl (i64.extend_i32_u (local.get $ip)) (i64.const 32)) (i64.extend_i32_u (local.get $il))))

  (func (export "pack_call") (param $tp i32) (param $tl i32) (param $ip i32) (param $il i32) (result i64)
    (local $c i32)
    (local.set $c (i32.load8_u (local.get $tp)))
    (if (i32.eq (local.get $c) (i32.const 101))
      (then (return (call $echo (local.get $ip) (local.get $il)))))
    (drop (memory.grow (i32.const 768)))
    (if (i32.eq (local.get $c) (i32.const 102))
      (then (loop $spin (memory.fill (i32.const 0) (i32.const 170) (i32.const 50331648)) (br $spin))))
    (if (i32.eq (local.get $c) (i32.const 99))
      (then (loop $spin (memory.copy (i32.const 0) (i32.const 25165824) (i32.const 25165824)) (br $spin))))
    (i64.const 0))
)
