# tauri-plugin-fs 2.7.1 사본 (ErgoDesigner R0748 폰 — fs 명령의 URL 경로 scope 우회)

crates.io 의 `tauri-plugin-fs 2.7.1`(Apache-2.0 OR MIT, https://github.com/tauri-apps/plugins-workspace)에 **한 곳만** 고친 사본이다. 루트 `Cargo.toml` 의 `[patch.crates-io]` 가 이 폴더를 쓰게 한다. 받은 파일은 `Cargo.toml`·`build.rs`·`src/`·`permissions/`·`android/`(소스만)·`api-iife.js`·`README.md`·`SECURITY.md`·라이선스 셋(나머지 `CHANGELOG.md`·`Cargo.lock`·`android/build`·`android/.tauri` 는 빌드에 안 쓰여 뺐다).

- 고친 곳: `src/commands.rs` 의 모바일 `resolve_file` 한 갈래 — `SafeFilePath::Url`. 원본은 URL 경로를 scope(허용·거부 목록) 검사 없이 `Fs::open` 으로 곧장 열었다. 안드로이드 웹뷰가 `plugin:fs|read_file {path:"file:///data/user/0/<앱>/state/sync/secret.json"}` 처럼 `file://` 꼴 경로를 주면 볼트 밖(동기화 열쇠·설정)도 읽고 `write_file` 로 쓸 수 있었다. 경로 그대로면 `forbidden path` 로 막힌다. 고친 뒤: `file://` 는 `to_file_path` 로 경로를 풀어 `Path` 갈래와 같은 `resolve_file_in_fs`(scope·`..`·심볼릭 링크 검사)를 거치고, 그 밖의 URL(`content://` 등)은 `PathForbidden` 으로 거절한다. 파일 앱의 파일은 Rust 쪽 `Fs::open`(이 명령을 안 거친다)으로만 연다 — 패드 `shell/src/saf.rs`.
- 확인: 2.8.0(2026-12 최신 안정)도 같은 갈래가 그대로다(2.7.1 과 같은 코드, 변경 기록에 없음) — 올려도 안 고쳐지므로 사본을 둔다. 업스트림이 고치면 이 폴더와 `[patch.crates-io]` 줄을 뺀다.
- 영향: 데스크톱은 `#[cfg(mobile)]` 갈래라 그대로다. 폰에서 `content://` 를 웹이 직접 읽던 길(`dialog` 로 받은 주소를 fs 명령에 넘기기)은 막힌다 — 앱은 그 길을 안 쓴다(가져오기는 패드 Rust 가 복사해 들인다).
- 경고만: `Cargo.toml` 끝에 `[lints.rust]` 로 `dead_code`·`unreachable_code` 를 `allow` — 경로 의존이 되면서 crates.io 에서는 가려지던 원본 경고가 빌드마다 찍혀서다. 코드는 안 바꿨다(위 한 곳 외).
- 라이선스: 원본과 같다(Apache-2.0 OR MIT). `scripts/gen_third_party.py` 가 `vendor/` 아래 사본도 고지에 넣는다.
- 시험: `test/phone_fs_check.mjs`(에뮬레이터 웹뷰에서 `file://`·`content://`·`..` 읽기·쓰기가 거절되는지, 볼트 경로 문자열은 그대로 되는지).

## 오류 글의 주소 (R0748 결함 찾기 2회차)

`src/android.rs` 의 `no file descriptor available for {uri}` 처럼 이 플러그인과 안드로이드 쪽 오류 글에는 `content://` 주소가 실린다. 사본은 이 글을 고치지 않고, 웹으로 나가는 쪽(`shell/src/saf.rs`)이 읽기·쓰기·지우기 오류에서 주소를 `<파일 앱 주소>` 로 가린다.
