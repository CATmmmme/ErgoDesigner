# 동봉 npm 패키지 라이선스

이 앱 자체의 저작권 표시(R0670, 사용자 2026-11-24): `LICENSE`(MIT) 저작권자는 `Moon`, 표시 글은 `© 2026 Moon. 무상 사용 허락, 보증 없음.`('배경 설정' 맨 아래·`THIRD_PARTY_NOTICES.txt` 머리). 아래는 동봉한 남의 것이다.

design-plan §12 '라이선스' 행의 npm 검사 표 자리. 화면에 파일로 동봉하는 패키지만 적는다(빌드 단계·node_modules 없음). GPL·LGPL·비자유는 금지, 아래는 MIT 이고 lit 만 BSD-3-Clause. 확인일 2026-11-07, 확인 방법은 `npm view <패키지> license` 와 받은 `LICENSE` 파일 첫 줄.

| 패키지 | 판 | 라이선스 | 출처(npm) | 동봉 위치 | 비고 |
|---|---|---|---|---|---|
| mathlive | 0.111.4 | MIT | mathlive.min.js·mathlive-static.css·fonts·LICENSE.txt | `crates/pad-app/web/vendor/mathlive` | 고치지 않고 복사 |
| three | 0.187.0 | MIT | build/three.module.js·three.core.js·examples/jsm/controls/OrbitControls.js·LICENSE (npm three@0.187.0) | `crates/pad-app/web/vendor/three` | 3D 도식(P2-L2). OrbitControls 의 `from 'three'` 한 곳만 상대 경로로 바꿈, tarball sha256·파일 지문은 같은 폴더 vendor.json |
| lit | 3.3.3 | BSD-3-Clause | lit-all.min.js·LICENSE.txt (셀렉터 vendor/lit 그대로, 원출처 cdn.jsdelivr.net/gh/lit/dist@3.3.3) | `crates/pad-app/web/vendor/lit` | 3D 도식 md-scene 의 UI 바탕. 고치지 않고 복사 |
| prosemirror-model | 1.25.12 | MIT | dist/index.js | `crates/pad-app/web/vendor/prosemirror/prosemirror-model` | design-plan 8.6 판 |
| prosemirror-view | 1.42.9 | MIT | dist/index.js, style/prosemirror.css | `…/prosemirror-view` | design-plan 8.6 판 |
| prosemirror-state | 1.4.4 | MIT | dist/index.js | `…/prosemirror-state` | |
| prosemirror-transform | 1.12.5 | MIT | dist/index.js | `…/prosemirror-transform` | |
| prosemirror-keymap | 1.2.3 | MIT | dist/index.js | `…/prosemirror-keymap` | |
| prosemirror-history | 1.5.1 | MIT | dist/index.js | `…/prosemirror-history` | |
| prosemirror-commands | 1.7.2 | MIT | dist/index.js | `…/prosemirror-commands` | |
| prosemirror-schema-basic | 1.2.5 | MIT | dist/index.js | `…/prosemirror-schema-basic` | |
| prosemirror-schema-list | 1.6.0 | MIT | dist/index.js | `…/prosemirror-schema-list` | |
| orderedmap | 2.1.1 | MIT | dist/index.js | `…/orderedmap` | prosemirror-model 의존 |
| rope-sequence | 1.3.4 | MIT | dist/index.js | `…/rope-sequence` | prosemirror-history 의존 |
| w3c-keyname | 2.2.8 | MIT | index.js | `…/w3c-keyname` | prosemirror-keymap 의존 |

ProseMirror 파일은 원본 ESM 에서 맨 이름 import(`from 'prosemirror-state'`)만 상대 경로(`from '../prosemirror-state/index.js'`)로 고쳤다. 패키지마다 `LICENSE`(저작권 Marijn Haverbeke 외)를 같은 폴더에 두었고, 설치본 고지문은 이 표와 그 파일에서 만든다.

Rust 크레이트 중 pad-num 만 아래에 적었다. 나머지 Rust 크레이트(`cargo deny`)와 Python 휠·글꼴 검사는 이 문서의 범위 밖이다(아직 모으지 않았다).

## pad-num 수치 의존성 (Rust)

`crates/pad-num/Cargo.toml` 의 직접 의존성. 확인일 2026-11-09, 확인 방법은 crates.io API(`/api/v1/crates/<이름>/<판>` 의 `license`, `yanked`) 와 이 PC 의 `~/.cargo/registry` 에 받은 원본의 LICENSE 파일. 전이 의존성 120개(Cargo.lock 신규)도 `cargo metadata` 의 SPDX 가 모두 MIT·Apache-2.0·BSD-2/3·Zlib 계열이다(예외는 아래 slsqp·cobyla). 고지 전문은 `scripts/gen_third_party.py` 가 `THIRD_PARTY_NOTICES.txt` 로 만든다.

| 크레이트 | SPDX(crates.io) | 판 | 비고 |
|---|---|---|---|
| faer | MIT | 0.24.4 | |
| nalgebra | Apache-2.0 | 0.34.2 | crates.io 최신은 0.35.0(Apache-2.0)이나 levenberg-marquardt 0.15.0·ode_solvers 0.6.2·argmin-math 0.5.1 이 `^0.34` 라서 맞춤. statrs 0.19.1 이 0.35 를 끌어와 두 판이 들어가며, 두 판의 행렬형은 서로 바로 넘기지 못한다 |
| levenberg-marquardt | MIT | 0.15.0 | |
| argmin | MIT OR Apache-2.0 | 0.11.0 | 저장소에서 LICENSE-MIT·LICENSE-APACHE 를 받아 고지에 실음(패키지에 전문 없음) |
| argmin-math | MIT OR Apache-2.0 | 0.5.1 | 위와 같음 |
| ode_solvers | Apache-2.0 | 0.6.2 | |
| russell_ode | MIT | 5.0.0 | 기능 없음(mumps·umfpack·open_blas·intel_mkl 끔). russell_lab 5.0.0·russell_sparse 5.1.0 MIT |
| roots | BSD-2-Clause | 0.0.8 | |
| statrs | MIT | 0.19.1 | |
| rustfft | MIT OR Apache-2.0 | 6.4.1 | |
| puruspe | MIT OR Apache-2.0 | 0.4.4 | |
| clarabel | Apache-2.0 | 0.11.1 | |
| slsqp | non-standard (crates.io 표시), 실제 MIT + NLopt(MIT) + SLSQP 원본 BSD-3-Clause(Dieter Kraft) | 1.0.2 | `license-file = "LICENSE.md"`(MIT, Rémi Lafage). NLopt 의 SLSQP C 코드를 옮긴 것이라 NLopt 저작권 고지 의무가 있어 고지문에 싣는다(`scripts/notices/crates/nlopt.txt`). 원본 SLSQP(Kraft 1991)는 ACM 이 BSD 로 풀었으므로 그 저작권 줄과 BSD-3-Clause 전문(조건·면책문)도 같은 파일에 싣는다 |
| cobyla | non-standard (crates.io 표시), 실제 MIT + NLopt 고지 | 1.0.4 | 위와 같음. 코드 머리글에 Powell(1992)·Jean-Sebastien Roy(2004) 저작권 |

패키지에 라이선스 전문 파일이 없어 저장소 파일로 대신 싣는 전이 크레이트(argmin·argmin-math 포함 13개)는 `scripts/notices/crates/<이름>.txt` 에 있고 출처는 `scripts/gen_third_party.py` 의 FALLBACK 주석에 있다.

## pad-file DXF 의존성 (Rust)

`crates/pad-file/Cargo.toml` 의 직접 의존성 `dxf` 0.6.2(W5-5 P3-W3). 확인일 2026-11-10, 확인 방법은 crates.io API(`/api/v1/crates/dxf/0.6.2` 의 `license`=MIT, `yanked`=false)와 `cargo metadata` 의 SPDX. 고지문에 새로 실린 크레이트는 dxf 포함 13개이고 모두 MIT·Apache-2.0·BSD-3-Clause·Unlicense 계열이고 `scripts/gen_third_party.py` 가 `THIRD_PARTY_NOTICES.txt` 에 전문을 실었다.

| 크레이트 | SPDX(crates.io) | 판 | 비고 |
|---|---|---|---|
| dxf | MIT | 0.6.2 | DXF/DXB 읽기·쓰기. 실수를 소수 12자리로 쓴다 |
| image | MIT OR Apache-2.0 | 0.25.10 | dxf 의 의존(bmp 기능만) |
| encoding_rs | (Apache-2.0 OR MIT) AND BSD-3-Clause | 0.8.44 | dxf 의 의존 |
| moxcms · pxfm | BSD-3-Clause OR Apache-2.0 | 0.8.1 · 0.1.30 | image 의 의존 |
| itertools · num · num-iter · num-traits · simdutf8 · byteorder-lite · enum_primitive · core_detect | MIT/Apache-2.0 계열(byteorder-lite 는 Unlicense OR MIT) | itertools 0.14.0, num 0.4.3, num-iter 0.1.46, num-traits 0.1.43, simdutf8 0.1.5, byteorder-lite 0.1.0, enum_primitive 0.1.1(MIT), core_detect 1.0.0 | |

`xml-rs`·`xmltree`·`multiversion_no_op` 은 빌드 전용이라 설치본 고지 대상이 아니다(Cargo.lock 에는 있음, 모두 MIT 또는 Apache-2.0/MIT).

## pad-file P5 의존성 (Rust)

`crates/pad-file/Cargo.toml` 의 직접 의존성 zip·calamine·rust_xlsxwriter·wasmi(W6-11 P5-D9, 쓰는 코드는 뒤 갈래). 확인일 2026-11-13, 확인 방법은 crates.io API(`/api/v1/crates/<이름>/<판>` 의 `license`, `yanked`, `rust_version`)와 `cargo metadata` 의 SPDX. 같은 PC 의 rust 1.99.1 이 모든 MSRV(최대 1.88)를 넘는다. Cargo.lock 에 17개가 더해졌고(다른 판 변동 없음) 모두 MIT·Apache-2.0 계열이며, 고지문에는 윈도 설치본에 닿는 16개(nix 는 zip 의 윈도 밖 대상 전용이라 제외)와 이미 잠금에 있었으나 zopfli 를 통해 새로 닿게 된 bumpalo(MIT OR Apache-2.0)가 실렸다. quick-xml 0.42.0(MIT)은 이미 잠금에 있고 calamine 이 그 판을 쓴다.

| 크레이트 | SPDX(crates.io) | 판 | 켠 기능·비고 |
|---|---|---|---|
| zip | MIT | 9.2.2 | 기본 기능 끔, `deflate` 만(암호·bzip2·lzma·ppmd·zstd·xz·time 제외). `=9.2.2` 고정 — crates.io 에 9.5.1 까지 있으나 단계 계획의 판을 따름 |
| calamine | MIT | 0.38.0 | 기능 없음(chrono·picture 끔) |
| rust_xlsxwriter | MIT OR Apache-2.0 | 0.102.0 | 기능 없음 |
| wasmi | MIT/Apache-2.0 | 2.0.4 (2026-11-30: 2.0.2 도 yanked 라 올림 — 2.0.3 의 SIMD store lane 메모리 안전 수정 포함. 앞서 R0625 2026-11-21 에 2.0.0·2.0.1 yanked 로 2.0.2, MSRV 1.86, 같은 라이선스. pad-core·pad-file·pad-sel 셋이 같은 판) | `std`·`validate`·`portable-dispatch`(wat·memory64·auto-dispatch 끔 — 기본 꼬리 호출 디스패치는 최적화 안 된 빌드에서 긴 계산이 스택을 넘겨 루프 방식으로 고정, W9-3). 쓰는 곳은 pad-core `builtin/wasm.rs`(pad-file 은 의존성 시험만). Q-WA ① `[사용자 note-0371]`, 판 2.0.0 은 `[AI 제안]`(MSRV 1.86). 하위 wasmi_core·wasmi_collections·wasmi_ir 는 wasmi 와 같은 판(같은 라이선스), wasmparser 0.228.0(Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT) |
| wasmtime | Apache-2.0 WITH LLVM-exception | =51.0.0 | **M8-S8(R0647, 2026-11-22)부터 `pad-sel` 의 기본 기능이다 — 앱·콘솔이 늘 쓴다** — 셀렉터 팩 WASM 실행기(R0625·R0626, 2026-11-21, 판은 오디세이 결정). crates.io API 확인: yanked 아님, MSRV 1.97.0(이 PC rust 1.99.1), 2026-11-20 판. 기능은 `std`·`runtime`·`cranelift` 만(네트워크·async·WASI·pooling 없음). 기본 빌드에 들어가므로 `gen_third_party.py` 가 wasmtime 계열 crate(cranelift-*·regalloc2·gimli·object·wasmparser 0.263 등) 고지를 `THIRD_PARTY_NOTICES.txt` 에 싣는다(2026-11-22 재생성, crate 410개). |
| 그 밖의 새 하위 | MIT / Apache-2.0 계열 | | atoi_simd 0.18.1·codepage 0.1.3·debug_unsafe 0.1.4·fast-float2 0.2.4·typed-path 0.13.0(calamine), spin 0.9.9·string-interner 0.19.0(wasmi), zopfli 0.8.4(zip, Apache-2.0), nix 0.31.3(MIT, 윈도 밖 대상 전용) |

패키지에 전문 파일이 없는 wasmi 4개·wasmparser·wasmtime 계열 7개(cranelift-assembler-x64·cranelift-bitset·pulley-interpreter·wasmtime-internal-{component-util,core,jit-debug,jit-icache-coherence}, wasmtime 51.0.0 LICENSE 그대로)는 저장소 LICENSE-MIT·LICENSE-APACHE 로 대신 싣는다(`scripts/notices/crates/<이름>.txt`, 출처는 `scripts/gen_third_party.py` FALLBACK 주석).

## anatomy 스킬 일부 복사 (MIT)

기구 도식(`crates/pad-app/web/regions/mechanism_figure.js`·`mechanism_book.js`·`mechanism_gallery.js`·`selector_iso.js`(선정기 등각 도식, kit 은 mechanism_figure.js 것을 그대로 부름), W3-7·R2)은 anatomy 스킬(MIT, Copyright (c) 2026 Ryan)의 `kit/iso-kit.mjs` 에서 카메라(`cameraOf`·`iso`·`depthOf`)·`extrude`(네 단계 음영)·`fitProjection` 과 `iso.css` 의 음영 틀만 필요한 만큼 옮겨 적었다. 패키지 의존은 없다(복사한 코드뿐). 확인일 2026-11-17, 원본 `~/.claude/skills/anatomy/LICENSE` 첫 줄 MIT License. 허가문은 `scripts/notices/anatomy.txt`(그 LICENSE 사본)에 두고 `scripts/gen_third_party.py` 가 설치기 고지 파일 `THIRD_PARTY_NOTICES.txt` 의 '옮겨 적은 코드' 줄과 전문 모음에 싣는다(2026-11-21 — 그 전에는 빠져 있었다, Odyssey `docs/reviews/2026-11-21-app-license.md`).
