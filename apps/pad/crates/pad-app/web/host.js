// 호스트 어댑터(R0714): 패드 화면이 Rust 에 부르는 길을 한 곳에 모은다 — 화면 코드는 같고, 담는 그릇만 둘이다:
//  · 패드 단독판(pad-desktop 실행 파일)  · ErgoDesigner 의 '패드' 탭(껍데기가 같은 플러그인을 싣고, 모든 웹뷰에 `window.__ergo` 를 넣는다 — shell/src/page_init.js)
// 패드 명령은 어디서나 플러그인 `plugin:pad|<명령>`(권한은 pad:default 를 받은 웹뷰만). 화면은 예전 이름(`invoke("doc_open")`) 그대로 부르고, 이 파일이 `__TAURI__.core` 를 `invoke` 에 접두를 붙인 새 객체로 한 번만 갈아 끼운다
// (그래서 호출 자리 수십 곳과 시험의 대역 `invoke` 가 그대로다). 단독판 실행 파일에만 있는 명령(트레이·끝내기 — HOST_COMMANDS)은 접두 없이 그대로 간다.
// 탭 안(`embedded`)에는 그 명령이 없다 — 화면은 `padHost.hostAvailable` 로 트레이·창 닫기 가로채기·창 제목 바꾸기를 만들지 않는다(창 틀·제목 줄도 껍데기가 맡는다). 웹(브라우저) 판은 둘 다 false.
(function (root) {
  const PREFIX = "plugin:pad|";
  /** 단독판 실행 파일의 명령(플러그인 밖) */
  const HOST_COMMANDS = ["tray_sync", "reveal_main"];

  /** 이름 → 실제로 부를 이름. 이미 플러그인 길(`plugin:…|…`)이거나 단독판 명령이면 그대로 */
  const wire = (cmd) => (typeof cmd !== "string" || cmd.includes("|") || HOST_COMMANDS.includes(cmd) ? cmd : PREFIX + cmd);

  /** w 에 어댑터를 단다: `core.invoke` 에 접두를 붙이고 `w.padHost` 를 만든다. 두 번 불러도 한 번만 붙는다. */
  function install(w) {
    const tauri = w.__TAURI__;
    const core = tauri && tauri.core;
    if (core && typeof core.invoke === "function" && !core.invoke.padWired) {
      const raw = core.invoke;
      const invoke = (cmd, ...rest) => raw.call(core, wire(cmd), ...rest);
      invoke.padWired = true;
      // `__TAURI__.core` 는 얼린 모듈 객체라 `invoke` 를 덮어쓸 수 없다(실제 Tauri 전역 스크립트) — 같은 내용에 `invoke` 만 바꾼 새 객체로 갈아 끼운다. 이벤트 같은 다른 모듈은 자기 안의 원래 invoke 를 쓰므로 그대로다.
      tauri.core = Object.freeze({ ...core, invoke });
    }
    const embedded = !!w.__ergo;
    w.padHost = { embedded, hostAvailable: !!core && !embedded };
    return w.padHost;
  }

  if (typeof module === "object" && module.exports) {
    module.exports = { install, wire, HOST_COMMANDS, PREFIX };
  } else {
    install(root);
  }
})(typeof window !== "undefined" ? window : globalThis);
