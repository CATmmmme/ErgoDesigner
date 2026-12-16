# ErgoNote

마크다운 폴더를 노트 볼트로 쓰는 웹앱 + 내 PC 동기화 서버. 계정·구독 없음. 설치할 꾸러미 없음(Python 3.10+ 표준 라이브러리, 앱은 빌드 없는 정적 파일).
기능·보안·명세는 [SPEC.md](SPEC.md).
라이선스: MIT ([LICENSE](LICENSE)) · 제3자 고지 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt)(`py -3 scripts/gen_third_party.py`).

## 켜기

```
py -3 sync_server.py
```

Rust 판(같은 명령줄·같은 자료 형식, 상주 메모리 약 3MiB):

```
cd server && cargo build --release
server/target/release/ergo-note-server --config sync_config.json --web web
```

창에 뜬 주소(기본 `http://127.0.0.1:8765/`)를 크롬·엣지로 연다. 서버 창 명령: `코드`(새 기기 등록 코드) · `기기` · `해제 <기기ID>` · `정리`. 끄기는 Ctrl+C.

- 설정: `sync_config.example.json` 을 `sync_config.json` 으로 복사해 고친다(또는 `--config 경로`). `--data 폴더`·`--host`·`--port` 는 설정보다 우선.
- 서버 저장 폴더 기본값: `~/OdysseyNotesSync/data`(암호문만 들어간다).
- 같은 저장 폴더를 서버 둘이 같이 열 수 없다(폴더 안 `server.lock` 잠금, 파이썬 판·Rust 판 모두). `--config` 를 안 주면 Rust 판은 실행 파일 옆 → 현재 폴더의 `sync_config.json` 을 찾고, 시작 줄 `설정 파일:` 에 어느 파일을 읽었는지(없으면 기본값) 찍는다.
- 동기화 없이 혼자 쓸 때도 이 서버로 앱을 연다(파일만 준다). PC 폴더 볼트는 설치형 앱(Tauri)에서만 열린다. 브라우저로 연 화면은 "브라우저 안 볼트"(IndexedDB)만 쓴다(화면 시험용).

## 설치형(Windows, Tauri 2)

`web/` 을 그대로 감싼 설치형 앱(`src-tauri/`, 앱 로직은 `web/js` 이고 Rust 는 플러그인 등록 말고 동기화 주소 허용 · 볼트 목록·본문 묶어 읽기 · 저장 임시 파일 디스크 내림 · 기본 앱 열기·큰 미디어 주소 · 트레이·끝내기를 맡는다 — 명령 목록은 `src-tauri/src/main.rs` 의 `generate_handler!`). PC 폴더 볼트는 Tauri 폴더 고르기 대화로 열고(`web/js/vault-tauri.js`), 접근 범위는 고른 폴더만(다시 켜도 기억). 동기화 서버는 그대로 `py -3 sync_server.py` 로 따로 켜고, 앱의 동기화 판에 주소를 넣는다(https, 이 PC 는 http 도).

- 설치: `src-tauri/target/x86_64-pc-windows-gnu/release/bundle/nsis/ErgoNote_0.1.0_x64-setup.exe`(사용자 설치, 관리자 권한 없음).
- 빌드 준비(한 번): Rust stable GNU 툴체인(`rustup default stable-x86_64-pc-windows-gnu`), MinGW-w64 gcc 를 PATH 에, Node 24. 이 폴더에서 `npm ci`.
- 빌드: `npx tauri build --target x86_64-pc-windows-gnu`(처음 약 6분, NSIS 도구는 첫 빌드 때 받아 옴). 개발: `npx tauri dev --target x86_64-pc-windows-gnu`(web/ 을 고치면 창을 새로 고침). 설치 없이 쓰려면 빌드 출력의 `release/ergo-note.exe` 하나만 복사해 띄우면 된다(R0635 — WebView2Loader.dll·라이선스 고지를 exe 안에서 읽음, WebView2 런타임은 윈도 11 에 있음).
- 아이콘: `python3 scripts/make_app_icons.py`(원본 `design/icon/note.svg`·작은 크기용 `note_small.svg`).
- 창 제목 줄(2026-10-25): Windows 기본 틀은 끄고(`decorations: false`) 맨 위 탭 줄·칸 머리를 제목 줄로 쓴다 — 빈 곳 끌기 = 창 옮기기, 두 번 누르기 = 최대화·복원, 오른쪽 위 최소화·최대화·닫기(`web/js/ui/titlebar.js`·`css/titlebar.css`, 웹 판에는 없음). 권한은 창 끌기·최소화·최대화·닫기 넷만 더함. 가장자리 크기 조절·Win+화살표 스냅은 그대로, 최대화 단추 위 스냅 레이아웃 칸은 안 나옴. 창 상태 기억에서 틀 켬/끔은 뺌(옛 저장값으로 기본 틀이 되살아나지 않게).

## 다른 기기에서 쓰기(LAN·Tailscale) — HTTPS

이 PC 밖 주소(`host` 가 `0.0.0.0`·LAN IP·Tailscale IP)로 켜려면 인증서가 꼭 있어야 한다(없으면 서버가 시작을 거부한다. 브라우저도 http 에서는 암호화 기능을 막는다).

- Tailscale: `tailscale cert 내PC.꼬리.ts.net` → 나온 `.crt`·`.key` 경로를 `cert_file`·`key_file` 에. 주소는 `https://내PC.꼬리.ts.net:8765/`.
- 자체 서명(LAN): `openssl req -x509 -newkey rsa:2048 -nodes -days 825 -keyout key.pem -out cert.pem -subj "/CN=내PC" -addext "subjectAltName=IP:192.168.0.10,DNS:내PC"` → 각 기기에서 인증서를 한 번 믿게 한다.

## 기기 등록·동기화

1. 앱 왼쪽 "동기화" → 서버 주소·기기 이름·서버 창의 6자리 코드(5분·한 번만·5번 틀리면 잠김) → 기기 등록.
2. 첫 기기는 볼트 암호를 정하고, 다른 기기는 같은 암호를 넣는다. 잊으면 아무도(서버도) 되살릴 수 없다. "이 기기에서 기억하기" 는 꺼낼 수 없는 키만 저장한다.
3. 자동 동기화(1분마다, 고친 뒤 10초). 충돌하면 `이름 (충돌 기기명 YYYY-MM-DD HH-MM).md` 로 두 판 모두 남는다.
4. 기기 잃어버림: 다른 기기의 동기화 판 → 등록된 기기 → 해제(또는 서버 창 명령 `해제 <기기ID>`, 서버를 멈춘 뒤 `py -3 sync_server.py --revoke <기기ID>` — 서버가 도는 중에는 `--revoke` 가 거절된다).

## 서버 PC 를 열쇠 기기로 붙이기(화면 없는 동기화 도구, Node 22 이상)

서버 PC 가 볼트를 평문 폴더로 받아 두고 거기서 고친 것을 다시 올린다. 서버에는 앞으로도 암호문만 있다. 서버 PC 의 계정·저장 폴더를 가진 사람은 이 폴더로 노트를 읽을 수 있다(SPEC 3.1).

1. 등록: `node scripts/agent_sync.mjs enroll --server <서버 PC 안의 루프백 주소> --name <기기 이름> [--home <상태 폴더>] [--vault <볼트 폴더>]` — 서버가 이 PC 에서만 주는 등록 코드를 받아 기기로 등록하고, 볼트 암호를 터미널에서 묻는다(글자 안 보임, 3번까지). 맞을 때만 상태 폴더의 `key` 를 만든다. 기본값 `--home ~/.local/state/orca-note-agent` · `--vault ~/ergo-vault/note`.
2. 받기·올리기: `node scripts/agent_sync.mjs sync` — 한 번 맞춘다. `--pull-only` 는 받기만(로컬 변경은 올리지 않고, 고친 글은 충돌 사본으로 남긴다). 마지막에 `받음 · 올림 · 충돌 · 건너뜀` 한 줄, 실패는 종료 코드 1. 상태는 `node scripts/agent_sync.mjs status`. `--area note` 로 등록한 것은 볼트가 비어 보이면(알던 것이 20개 미만이면 전부, 이상이면 절반 넘게 사라짐 — 옮긴 것은 뺌) 서버에서 지우지 않고 멈추며, 정말 지운 것이면 `sync --area note --confirm-deletes` 로 한 번만 풀어 준다.
   - 디자이너 동기화의 노트 영역(R0739 4c): `enroll`·`sync` 에 `--area note --vault <볼트 폴더>`(볼트 폴더는 꼭 줘야 해요) 를 주면 디자이너 볼트(확인문 `ergo-designer-vault-check-v1`)의 `note/` 영역만 맞춘다(허브·패드 항목은 건드리지 않음, 옛 노트·허브 볼트는 '다른 앱' 으로 거절). 옛 노트 동기화로 등록한 상태 폴더와는 섞지 않는다 — 다른 `--home` 으로 새로 등록한다.
3. 떼기: 상태 폴더의 `key` 를 지우고 앱의 동기화 → 등록된 기기에서 이 기기를 해제한다. 볼트 폴더의 평문 사본은 따로 지운다.

## 시험

```
py -3 -m unittest discover -s tests
```

Python 시험(서버·짝짓기·HTTPS) + Node 24 로 JS 시험(링크·암호·렌더·캔버스·그래프·diff·두 기기 충돌 e2e)을 같이 돈다. HTTPS 시험은 `openssl` 이 없으면 건너뛴다.

화면 시험(`tests/test_screen.py` → `tests/js/screen.mjs`): 시험 안에서 빈 포트로 앱 서버를 띄우고 머리 없는 Edge(빈 프로필, 브라우저 안 새 볼트)로 배치·글 화면·단축키·다른 보기를 검사한 뒤 서버·Edge·임시 프로필을 지운다. Edge 나 node 가 없으면 건너뛴다(Edge 경로는 `ERGO_EDGE` 로 바꿀 수 있음).

## 폴더

| 경로 | 내용 |
|---|---|
| `web/` | 앱(정적). `js/` 모듈, `css/tokens.css`(공용 색·글꼴, `py -3 scripts/gen_tokens.py` 로 orca-ui/tokens.json 에서 생성, `--check` 로 일치 확인)·`css/theme.css`(노트 별칭·크기·노트 전용 색)·`app.css`, `vendor/codemirror/`(MIT, 버전 고정 `VERSIONS.md`), `vendor/lucide/`(아이콘 ISC, 버전 고정 `VERSIONS.md`, `build_icons.py` → `icons.js`), `vendor/katex/`(수식 KaTeX 0.19.1 MIT, 버전 고정 `VERSIONS.md`), `vendor/mathjs/`(계산식 mathjs 15.2.0 Apache-2.0, 한 파일 묶음, 버전 고정 `VERSIONS.md`·`LICENSES.txt`) |
| `sync_server.py` | 동기화·앱 서버 |
| `server/` | `sync_server.py` 의 Rust 판(`ergo-note-server`, R0625) — `cargo build --release`, `cargo test`. 파이썬 시험을 이 판에 돌리려면 `ERGO_SERVER_BIN=<실행 파일>` |
| `scripts/agent_sync.mjs`·`scripts/vault_disk.mjs` | 화면 없는 동기화 도구와 그 디스크 볼트(위 '서버 PC 를 열쇠 기기로 붙이기') |
| `tests/` | unittest + `tests/js/*.mjs`(화면 시험 `screen.mjs` 포함) |
