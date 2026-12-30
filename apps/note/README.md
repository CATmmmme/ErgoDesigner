# ErgoNote

마크다운 폴더를 노트 볼트로 쓰는 앱(ErgoDesigner 의 노트 탭). 계정·구독 없음. 앱은 빌드 없는 정적 파일(`web/`)이고 디자이너가 싣는다. 기기 사이 동기화 기능은 R0752 로 걷었다(노트는 볼트 폴더만 쓴다).
기능·보안·명세는 [SPEC.md](SPEC.md).
라이선스: MIT ([LICENSE](LICENSE)) · 제3자 고지 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)(`py -3 scripts/gen_third_party.py`).

## 앱에 싣기

`web/` 은 ErgoDesigner 빌드가 `shell/web/note/` 로 비추고, Rust 쪽은 플러그인 `crates/ergo-note-plugin`(명령 목록은 그 `src/lib.rs`)이다. PC 폴더 볼트는 폴더 고르기 대화로 열고(`web/js/vault-tauri.js`), 접근 범위는 고른 폴더만(다시 켜도 기억). 단독 설치형은 접었다(R0748) — `src-tauri/` 는 그때 코드이고 빌드하지 않는다. 빌드·설치 파일은 저장소 루트 `test/build.sh`·`installer/build_suite.py`.

## 시험

```
py -3 -m unittest discover -s tests
```

Python 시험 + Node 24 로 JS 시험(링크·렌더·캔버스·그래프·diff 등)을 같이 돈다.

화면 시험(`tests/test_screen.py` → `tests/js/screen.mjs`): 시험 안에서 빈 포트로 `web/` 정적 서버(`tests/static_server.py`)를 띄우고 머리 없는 Edge(빈 프로필, 브라우저 안 새 볼트)로 배치·글 화면·단축키·다른 보기를 검사한 뒤 서버·Edge·임시 프로필을 지운다. Edge 나 node 가 없으면 건너뛴다(Edge 경로는 `ERGO_EDGE` 로 바꿀 수 있음).

## 폴더

| 경로 | 내용 |
|---|---|
| `web/` | 앱(정적). `js/` 모듈, `css/tokens.css`(공용 색·글꼴, `py -3 scripts/gen_tokens.py` 로 orca-ui/tokens.json 에서 생성, `--check` 로 일치 확인)·`css/theme.css`(노트 별칭·크기·노트 전용 색)·`app.css`, `vendor/codemirror/`(MIT, 버전 고정 `VERSIONS.md`), `vendor/lucide/`(아이콘 ISC, 버전 고정 `VERSIONS.md`, `build_icons.py` → `icons.js`), `vendor/katex/`(수식 KaTeX 0.19.1 MIT, 버전 고정 `VERSIONS.md`), `vendor/mathjs/`(계산식 mathjs 15.2.0 Apache-2.0, 한 파일 묶음, 버전 고정 `VERSIONS.md`·`LICENSES.txt`) |
| `tests/` | unittest + `tests/js/*.mjs`(화면 시험 `screen.mjs` 포함) |
