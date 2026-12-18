# ErgoNote

마크다운 폴더를 노트 볼트로 쓰는 앱(ErgoDesigner 의 노트 탭). 계정·구독 없음. 앱은 빌드 없는 정적 파일(`web/`)이고 설치형은 Tauri 로 감싼다. 기기 사이 동기화 기능은 R0752 로 걷었다(노트는 볼트 폴더만 쓴다).
기능·보안·명세는 [SPEC.md](SPEC.md).
라이선스: MIT ([LICENSE](LICENSE)) · 제3자 고지 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)(`py -3 scripts/gen_third_party.py`).

## 설치형(Windows, Tauri 2)

`web/` 을 그대로 감싼 설치형 앱(`src-tauri/`, 앱 로직은 `web/js` 이고 Rust 는 플러그인 등록 말고 볼트 목록·본문 묶어 읽기 · 저장 임시 파일 디스크 내림 · 기본 앱 열기·큰 미디어 주소 · 트레이·끝내기를 맡는다 — 명령 목록은 `src-tauri/src/main.rs` 의 `generate_handler!`). PC 폴더 볼트는 Tauri 폴더 고르기 대화로 열고(`web/js/vault-tauri.js`), 접근 범위는 고른 폴더만(다시 켜도 기억).

- 설치: `src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/ErgoNote_0.1.0_x64-setup.exe`(사용자 설치, 관리자 권한 없음).
- 빌드 준비(한 번): Rust stable GNU 툴체인(`rustup default stable-x86_64-pc-windows-gnu`), MinGW-w64 gcc 를 PATH 에, Node 24. 이 폴더에서 `npm ci`.
- 빌드: `npx tauri build --target x86_64-pc-windows-gnu`(처음 약 6분, NSIS 도구는 첫 빌드 때 받아 옴). 개발: `npx tauri dev --target x86_64-pc-windows-gnu`(web/ 을 고치면 창을 새로 고침). 설치 없이 쓰려면 빌드 출력의 `release/ergo-note.exe` 하나만 복사해 띄우면 된다(R0635 — WebView2Loader.dll·라이선스 고지를 exe 안에서 읽음, WebView2 런타임은 윈도 11 에 있음).
- 아이콘: `python3 scripts/make_app_icons.py`(원본 `design/icon/note.svg`·작은 크기용 `note_small.svg`).
- 창 제목 줄(2026-10-25): Windows 기본 틀은 끄고(`decorations: false`) 맨 위 탭 줄·칸 머리를 제목 줄로 쓴다 — 빈 곳 끌기 = 창 옮기기, 두 번 누르기 = 최대화·복원, 오른쪽 위 최소화·최대화·닫기(`web/js/ui/titlebar.js`·`css/titlebar.css`, 웹 판에는 없음). 권한은 창 끌기·최소화·최대화·닫기 넷만 더함. 가장자리 크기 조절·Win+화살표 스냅은 그대로, 최대화 단추 위 스냅 레이아웃 칸은 안 나옴. 창 상태 기억에서 틀 켬/끔은 뺌(옛 저장값으로 기본 틀이 되살아나지 않게).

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
