;; 시험용 가짜 팩(팩 ABI v1, 호스트 import 0개) — 제조사 값 없음. wat2wasm calcpack.wat -o calcpack.wasm
;; 도구 mini 하나. 입력과 상관없이 같은 계산 결과(길이 x=3 mm 의 두 배 = 6 mm)를 돌려준다 — 팩 가져오기·계산 통합 시험(M8-S9)용.
(module
  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const 8192))
  (data (i32.const 1024) "{\22abi\22: 1, \22pack\22: \22mini\22, \22tools\22: [\22mini\22], \22catalog_files\22: []}")
  (data (i32.const 2048) "{\22ok\22: true, \22verdict\22: \22pass\22, \22complete\22: true, \22verdict_label\22: \22\ec\a0\81\ed\95\a9\22, \22verdict_color\22: \22ok\22, \22headline\22: \22\ec\8b\9c\ed\97\98 \ed\8c\a9 \ea\b3\84\ec\82\b0\22, \22items\22: [{\22key\22: \22twice\22, \22value\22: 6.0, \22unit\22: \22mm\22, \22status\22: \22pass\22, \22value_state\22: \22finite\22}]}")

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
    (i64.or (i64.shl (i64.const 1024) (i64.const 32)) (i64.const 66)))

  (func (export "pack_load_catalog") (param i32 i32 i32 i32) (result i64)
    (i64.const 0))

  (func (export "pack_call") (param $tp i32) (param $tl i32) (param $ip i32) (param $il i32) (result i64)
    (i64.or (i64.shl (i64.const 2048) (i64.const 32)) (i64.const 232)))
)
