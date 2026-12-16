;; 시험용: SIMD 명령(v128)이 든 모듈. 팩이 아니다 — 실행기가 SIMD 를 검증에서 거절하는지만 본다. wat2wasm simd.wat -o simd.wasm
(module
  (func (export "f") (result v128) (v128.const i32x4 0 0 0 0)))
