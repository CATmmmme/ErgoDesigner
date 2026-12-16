# wry 0.57.3 사본 (ErgoDesigner R0721 — 처음 여는 탭의 오른쪽 띠)

crates.io 의 `wry 0.57.3`(MIT OR Apache-2.0, https://github.com/tauri-apps/wry) 소스에 **한 곳만** 더한 사본이다. 루트 `Cargo.toml` 의 `[patch.crates-io]` 가 이 폴더를 쓰게 한다. 받은 파일은 `Cargo.toml`·`build.rs`·`src/`·`examples/`·`README.md`·라이선스 셋(나머지 `CHANGELOG.md` 등은 빌드에 안 쓰여 뺐다).

- 고친 곳: `src/webview2/mod.rs` `new_in_hwnd` — `create_controller` 바로 뒤, 자식 웹뷰(`is_child`)면 `init_webview`(그 안에서 `SetIsVisible(true)`) **전에** `controller.SetBounds` 로 만들 크기를 건다. `ODYSSEY 패치` 주석으로 표시했다. 원본은 보인 뒤 맨 끝에 `set_bounds` 를 건다.
- 까닭: WebView2 는 컨트롤러를 만들 때 브라우저 창(`Chrome_WidgetWin_1`)을 자기 기본 크기로 만든다(윈도 11 가상 머신 1280×800 화면에서 1066×752). 자리를 걸기 전에 보이면 그 크기로 첫 그림이 그려지고, 자리를 건 뒤에도 그림 면이 한동안 옛 크기로 남는다 — ErgoDesigner 탭(1190×710)을 처음 열 때 오른쪽 124px 띠로 투명한 창 뒤(바탕 화면)가 1~3 프레임 비쳤다.
- 확인(2026-12-02, 서버컴 윈도 11 가상 머신, 자식 창 크기 기록 + 화면 연속 캡처): 고치기 전 `Chrome_WidgetWin_1` 이 1066×752 로 보이는(vis=1) 순간이 탭마다 있었고 띠가 어둡게 3/5·밝게 3/5 탭에서 찍혔다. 고친 뒤 보이는 동안은 늘 1190×710 이고 띠 0(어둡게·밝게 각 5탭). 창 밖에서 만들었다가 옮기는 길(껍데기만 고침)은 밝게에서 띠가 남아 버렸다 — 창 밖에 있는 동안 `Intermediate D3D Window` 가 1066×752 로 남아 있다가 화면 안으로 옮긴 뒤에야 바뀌었다.
- tauri·wry 를 올릴 때 이 순서가 업스트림에서 바뀌었는지 먼저 보고(0.57.4 까지는 같은 순서), 바뀌었으면 이 폴더와 `[patch.crates-io]` 줄을 뺀다.
- 둘째(경고만): `Cargo.toml` 의 `[lints.rust]` 에서 `deprecated`·`unexpected_cfgs` 를 `allow` 로 — 경로 의존이 되면서 crates.io 에서는 가려지던 원본 경고 8개(리눅스 webkitgtk 쪽)가 빌드마다 찍혔다. 코드는 안 바꿨다.
- 라이선스: 원본과 같다(MIT OR Apache-2.0). `scripts/gen_third_party.py` 가 `vendor/` 아래 사본도 고지에 넣는다.
- 0.57.1 → 0.57.3 로 올림(R0748 폰 결함 찾기 1회차, 2026-12-11): 안드로이드 `Ipc.kt` 가 0.57.1 에서는 모든 프레임의 IPC 를 주 프레임 URL 로 보내, 샌드박스 iframe(노트 `.html` 보기)의 스크립트가 주 프레임 권한(`capabilities/phone.json` 전체)을 얻을 수 있었다. 0.57.3 은 `WebMessageListener` 의 `sourceOrigin` 을 써서 다른 출처 프레임을 원격으로 취급한다(0.57.4 의 같은 파일과 동일). 윈도 패치 자리(`new_in_hwnd`)는 0.57.3 에서도 같은 순서라 그대로 다시 넣었다. 올린 사본에서 `Cargo.toml` 은 위 `[lints]` 두 줄만 다르다.
