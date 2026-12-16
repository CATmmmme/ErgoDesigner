;; 시험용 가짜 팩(팩 ABI v1, 호스트 import 0개) — 제조사 값 없음. wat2wasm minipack.wat -o minipack.wasm
;; pack_call 은 도구 이름 첫 글자로 갈린다:
;;   e(echo)  입력 글자를 그대로 돌려준다
;;   c(cats)  이 인스턴스에 올라온 카탈로그 파일 수를 {"n":N} 으로 낸다(트랩 뒤 새 인스턴스에 카탈로그가 다시 올라왔는지 본다)
;;   l(loop)  끝없이 돈다(연료 상한)
;;   g(grow)  선형 메모리를 2000쪽(약 125 MiB) 키운다(메모리 상한)
;;   t(trap)  unreachable
;;   d(deep)  끝없는 재귀(스택 깊이)
;;   그 밖    pack_abi 시험용으로 0(빈 결과)을 돌려준다
(module
  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const 4096))
  (global $cats (mut i32) (i32.const 0))
  (data (i32.const 1024) "{\"abi\": 1, \"pack\": \"mini\", \"tools\": [\"echo\", \"echo:candidates\", \"cats\", \"loop\", \"grow\", \"trap\", \"deep\", \"nothing\"], \"catalog_files\": [\"CAT_A\", \"CAT_B\"]}")

  (func (export "pack_abi_version") (result i32) (i32.const 1))

  (func $alloc (export "pack_alloc") (param $len i32) (result i32)
    (local $p i32) (local $end i32) (local $size i32)
    (local.set $p (global.get $bump))
    (local.set $end (i32.add (local.get $p) (local.get $len)))
    (local.set $size (i32.shl (memory.size) (i32.const 16)))
    (if (i32.gt_u (local.get $end) (local.get $size))
      (then
        (drop (memory.grow
          (i32.add (i32.shr_u (i32.sub (local.get $end) (local.get $size)) (i32.const 16)) (i32.const 1))))))
    (global.set $bump (local.get $end))
    (local.get $p))

  (func (export "pack_free") (param i32 i32))

  (func (export "pack_info") (result i64)
    (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const 152)))

  (func (export "pack_load_catalog") (param i32 i32 i32 i32) (result i64)
    (global.set $cats (i32.add (global.get $cats) (i32.const 1)))
    (i64.const 0))

  (func $deep (param i32) (result i32)
    (i32.add (call $deep (i32.add (local.get 0) (i32.const 1))) (i32.const 1)))

  (func (export "pack_call") (param $tp i32) (param $tl i32) (param $ip i32) (param $il i32) (result i64)
    (local $c i32)
    (local.set $c (i32.load8_u (local.get $tp)))
    ;; e
    (if (i32.eq (local.get $c) (i32.const 101))
      (then (return (i64.or (i64.shl (i64.extend_i32_u (local.get $ip)) (i64.const 32)) (i64.extend_i32_u (local.get $il))))))
    ;; c  -> {"n":N}
    (if (i32.eq (local.get $c) (i32.const 99))
      (then
        (i32.store8 (i32.const 2048) (i32.const 123))
        (i32.store8 (i32.const 2049) (i32.const 34))
        (i32.store8 (i32.const 2050) (i32.const 110))
        (i32.store8 (i32.const 2051) (i32.const 34))
        (i32.store8 (i32.const 2052) (i32.const 58))
        (i32.store8 (i32.const 2053) (i32.add (i32.const 48) (global.get $cats)))
        (i32.store8 (i32.const 2054) (i32.const 125))
        (return (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const 7)))))
    ;; l
    (if (i32.eq (local.get $c) (i32.const 108))
      (then (loop $spin (br $spin))))
    ;; g
    (if (i32.eq (local.get $c) (i32.const 103))
      (then (drop (memory.grow (i32.const 2000)))))
    ;; t
    (if (i32.eq (local.get $c) (i32.const 116))
      (then unreachable))
    ;; d
    (if (i32.eq (local.get $c) (i32.const 100))
      (then (drop (call $deep (i32.const 0)))))
    (i64.const 0))
)
