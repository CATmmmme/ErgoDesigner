---
name: pad-pack-kit
description: 제조사 카탈로그 PDF 를 패드 계산 팩(.odpack, 서명 필요 없음)으로 만든다 — PDF 쪽 그림·글자 → 표준 카탈로그 JSON → Rust 팩 계산 → 시험 → 묶기 → 팩 만들기 → 패드에서 확인. 제조사 선정 도구의 결과 PDF 를 시험 정답으로 쓰는 단계 포함.
---

# PDF → 패드 팩

`[사용자 2026-12-18]` 이 붙은 값은 사용자가 정했다. 새 팩부터 적용하고 이미 있는 제조사 자료·팩·도구 이름은 바꾸지 않는다. 경로 약속:
`<패드>` = 에르고디자이너 저장소의 `apps/pad`, `<키트>` = `<패드>/packkit` `[사용자 2026-12-18]`, `<작업>` = **저장소 밖** 내 작업 폴더.
**서명은 필요 없다** `[사용자 2026-12-19]` — 팩은 개인이 만들어 개인이 쓴다. 키 만들기·서명 단계가 없다. 서명이 든 옛 팩은 계속 열리고, 서명이 깨졌을 때만 거절된다.

쓰는 때: 카탈로그 PDF 의 식·표·형번으로 패드에서 부를 계산 도구를 만들 때.
쓰지 않는 때: 패드 계산서 안 식으로 충분할 때 · 이미 있는 팩을 고칠 때(그 팩을 만든 사람의 절차를 따른다).

준비물: 파이썬 3.11+ · Rust(stable, 대상 `wasm32-unknown-unknown` — `rustup target add wasm32-unknown-unknown`) · poppler(`pdftoppm`·`pdftotext`·`pdfinfo`) · 이 저장소 사본(8단계가 `<패드>` 의 `pad-sel` 로 wasm 소개를 읽는다) · 패드.

## 시작 전에 정한다 (사람)

1. 팩 이름·도구 id·제조사 id — PACK_RULES.md '이름'. 제조사 카탈로그는 제조사마다 팩 하나이고, 내가 만드는 팩이라 늘 **새 팩**이다. 제조사가 아닌 계산기는 선정기 팩(`SELECTOR`), 편람은 설계북 팩(`BOOK`)에 넣는다(PACK_RULES.md 첫 표).
2. 쪽 범위: 식·표·형번표·계산 예제가 든 쪽.
3. 배포 범위: 제조사 자료가 든 팩은 **만든 사람이 혼자 쓴다**. 팩·JSON·쪽 그림을 공개 저장소에 올리거나 남에게 주지 않는다(PACK_RULES.md '공개 저장소에 넣지 않는 것').
4. 받는 쪽 넣기·빼기: 패드는 팩 여러 개를 한 번에 넣고 뺀다. 옛 팩을 새 팩 여럿으로 쪼갤 때의 조건(도구를 모두 덮음)은 PACK_RULES.md '여러 팩 한 번에 넣고 빼기'.

## 단계

각 단계는 '검사'가 통과해야 다음으로 간다. 1↔4 는 함께 돌려도 된다.

| # | 단계 | 명령·할 일 | 산출 | 검사 |
|---|---|---|---|---|
| 1 | 쪽 그림·글자 | `pdfinfo <pdf>`(쪽 수) · `sha256sum <pdf>` · 쪽마다 `pdftoppm -r 130 -f <n> -l <n> -singlefile -png <pdf> <노트>/p<n>` · `pdftotext -layout -f <a> -l <b> <pdf> <노트>/text.txt` · `SOURCE.txt` 작성 | `<노트>` = `<작업>/notes/<MAKER>/<series>/` 의 `p<n>.png`·`text.txt`·`SOURCE.txt` | 그림이 쪽마다 있다. 흐린 첨자는 `-r 300` 으로 다시 |
| 2 | 카탈로그 JSON | 그림을 보고 CATALOG_SPEC.md 대로 옮긴다. 식은 그림에서, 글자 파일은 변수 설명·표 대조용. `NOTES.md` 에 읽은 쪽·해석·까닭 | `<작업>/catalog/<MAKER>/<series>.json` · `NOTES.md` | `python <키트>/check_catalog.py <작업>/catalog --pdf-root <PDF 뿌리>` 오류 0 |
| 3 | 독립 재대조 | 2단계를 하지 않은 사람(또는 다른 에이전트)이 그림을 **먼저** 보고 메모한 뒤 JSON 과 견준다. 틀린 곳은 고치고 `AUDIT.md` 에 적는다 | `AUDIT.md`(`## 결과` 아래 첫 줄 `오기: n · 누락: n`) | `check_catalog.py <작업>/catalog --notes-root <작업>/notes` 오류 0(= 오기·누락 0). 남은 `unclear` 는 사람이 답한다 |
| 4 | 선정 결과 PDF (선택) | 제조사 선정 도구가 있으면: 카탈로그 예제나 대표 입력으로 돌려 결과 PDF 를 저장 → 1단계처럼 쪽 그림 → 입력·결과를 사례 파일로. 사용자 이름·회사·제목 칸은 옮기지 않는다 | `<노트>/results/<id>.json`(`tool-result/1`, `use: golden`) | `check_catalog.py <노트>/results` 오류 0 |
| 5 | 계산 크레이트 | `<키트>/rust` 폴더를 통째로 `<작업>/rust` 로 복사한다(pack-core·pycompat 를 함께 쓴다). 그 안 `pack-template` 을 `pack-<이름>` 으로 바꾸고 다음을 모두 고친 뒤 계산을 쓴다: `Cargo.toml` 의 `name`·작업공간 `members` · `src/lib.rs` 의 `TOOLS`·`DATA_GLOBS`·`NEEDED`(다 받아야 계산하는 시리즈)·`load_catalog` 앞머리(`catalog/ACME/`)·`Pack::info()` 의 `pack`(`"acme"`) · 시험 `tests/*.rs` 의 `use pack_template::` → `use pack_<이름>::`. 근거는 JSON 뿐. 식마다 위에 `// 카탈로그: <file> p.<page> 식 (<id>)`. 식을 정리하지 않고 인쇄 순서대로. 카탈로그 값은 코드에 복사하지 않고 `load_catalog` 로 받은 JSON 에서 읽는다. `pack-core/src/abi.rs` 는 고치지 않는다(8단계가 지문을 본다) | `src/lib.rs`(`TOOLS`·`DATA_GLOBS`·`Pack`) · 계산 모듈 | `cargo build -p pack-<이름>` 경고 0 |
| 6 | 시험 | 예제 하나 = 시험 하나. 이름 `golden_`(카탈로그 예제·4단계 사례), `edge_`(0·음수·범위 밖 형번·빈 입력), `regression_`(고친 결함 재현). 허용 오차는 인쇄 자릿수의 반 단위. 실제 카탈로그는 환경 변수 `PACK_CATALOG_DIR`(자료 뿌리 = `catalog/` 가 든 폴더)로만 받고, 없으면 지어낸 값 시험만 돈다 `[사용자 2026-12-18]`. 틀의 `tests/template.rs` 가 본보기 | `tests/*.rs` | `PACK_CATALOG_DIR=<작업> cargo test -p pack-<이름>` 실패 0, 세 종류 모두 있음 |
| 7 | wasm 짓기 | `cargo build -p pack-<이름> --release --target wasm32-unknown-unknown` | `target/wasm32-unknown-unknown/release/pack_<이름>.wasm` | 내보내기 여섯이 다 있다: `for e in pack_abi_version pack_alloc pack_free pack_info pack_load_catalog pack_call; do grep -aq $e <wasm> \|\| echo "없음 $e"; done` 출력 없음 |
| 8 | 묶기 | 도구 정의를 `<작업>/tools/<도구 id>/tool.json` 에 두고 `python <키트>/bundle_pack.py --name <NAME> --title "<화면 제목>" --version <판> --wasm <7단계 wasm> --data <작업> --tools <작업>/tools --src <작업> --out <묶음>` `[사용자 2026-12-18]`. wasm 의 `pack_info()` 는 패드 호스트로 읽는다(처음엔 `<패드>` 에서 `pad-sel` 을 짓는다. 이미 지은 실행기가 있으면 `PAD_WASM_INFO` 로 준다) | `<묶음>/packs/<NAME>/`(아래 '팩 폴더') | 대본이 오류 없이 끝나고 요약 줄의 `tools` 가 만든 도구와 같다. 대본이 ABI 지문·도구 목록·자료 글로브를 대조하고, 어긋나면 폴더를 만들지 않고 멈춘다 |
| 9 | 팩 만들기 (서명 없음) | `python <패드>/scripts/make_packs.py --bundle <묶음> --out <출력>` — 키·비밀번호·tauri-cli 가 필요 없다. 만들기 전에 규약 번호·wasm 지문·파일 목록을 다시 대조한다 | `<출력>/<NAME>-<판>.odpack` | `tar -xzOf <출력>/<NAME>-<판>.odpack pack.json` 의 `requires.pack_api` 가 4이고, `tar -tzf <출력>/<NAME>-<판>.odpack` 의 첫 항목이 `pack.json` 이다(서명 항목 없음) |
| 10 | 패드에서 확인 | 패드 → 팩 가져오기 → `.odpack`. 서명이 없어 확인 창 없이 들어간다. 패드는 tool.json 에 `inputs` 가 있는 도구만 목록에 낸다(본보기 `acme_life` 처럼). 새 도구에 카탈로그 예제 입력을 넣는다 | 패드에 든 팩 | 도구 수가 맞고, 예제 결과가 인쇄값(허용 오차 안)과 같다 |

### 팩 폴더 (8단계)

```
<묶음>/packs/<NAME>/
  pack.json                          팩 설명(아래)
  app/pack.wasm                      7단계 wasm
  app/<data_globs 경로>               예: app/catalog/ACME/XG.json — wasm 의 data_globs 가 "catalog/ACME/*.json" 일 때
  data/tools/<도구 id>/…             `<작업>/tools/<도구 id>/` 를 그대로 복사(tool.json·그림). tool.json 의 `id`(또는 `web_id`)는 폴더 이름과 같아야 한다. 칸 규격 문서는 아직 없다 — 최소 예(`id`·`title`·`maker`·`inputs`)는 `<키트>/rust/pack-template/example/tools/`
```

`bundle_pack.py` 가 쓰는 pack.json: `pack_format` 1 · `requires.pack_api`(= `<패드>/scripts/pack_api.json`) · `abi_api_sha256` · `tools`·`wasm.calls`·`wasm.data_globs`(= wasm 의 `pack_info()`) · `wasm.sha256` · `wasm.limits`(패드 기본 한도) · `wasm.tool_limits`(선택 — 요청 이름별 `{"max_fuel": N}`, 그 요청만 팩 한도 대신 N 을 쓴다. 키는 `wasm.calls` 안의 이름, N 은 1~5e11. 오래 도는 도구 하나만 올릴 때 쓰고 팩 전체 한도는 건드리지 않는다. 벽시계 30초 한도는 그대로라 N 이 커도 30초를 넘기지 못한다) · `files`(pack.json 을 뺀 모든 파일의 `path`·`bytes`·`sha256`) · `serial`(기본 묶은 시각 `YYYYMMDDHHMM` — 분 단위라 같은 분에 다시 묶으면 같은 값이고, 패드는 serial 이 같은 팩을 '이미 있음'으로 넣지 않는다. 그럴 땐 1분 뒤 다시 묶거나 `--serial` 로 더 큰 값을 준다). 손으로 고치지 않는다 — 고치면 9단계가 멈춘다. `signer_key` 는 쓰지 않는다(서명을 하지 않는다).

## 사람만 하는 일

- `unclear` 에 답하기, 선정 결과 PDF 를 자료(`use: data`)로 쓸지 정하기.
- 배포 범위 판단 — 제조사 자료가 든 팩은 남에게 주지 않는다.

## 끝 기준

1. `check_catalog.py --notes-root … --pdf-root …` 오류 0, `AUDIT.md` 오기·누락 0.
2. `cargo test` 실패 0, `golden_`·`edge_`·`regression_` 이 모두 있음.
3. `.odpack` 의 pack.json 이 pack_api 4 이고 서명 항목이 없다.
4. 패드에 팩이 들어가고(`<제목> 팩(<n>개 계산 항목)을 넣었습니다`, 바꿔 넣으면 `…을 바꿔 넣었습니다`) 새 도구의 예제 결과가 인쇄값과 맞는다. 4 를 사람이 보기 전에는 '시험판'이다.
