// 모든 웹뷰(막대·탭)에 껍데기가 넣는 시작 스크립트 — 페이지가 '준비'를 알리는 자리는 여기 한 곳이다.
// 앱 화면(노트 등)은 이 스크립트를 몰라도 된다. 준비 = 화면이 그려진 때:
//  · 기본: 문서가 다 그려지면(load 뒤 그림 틀 둘).
//  · tabs.json 의 ready_selector 가 있으면(__ERGO_READY__ 자리): load 뒤 그 선택자에 맞는 요소가 생기고 그림 틀 둘이 지난 때 — 앱이 처음 화면을 그린 때를 가리키는 표지.
//    READY_MAX_MS 안에 안 생기면 app_ready:false 로 보고한다(시험이 실패로 읽는다).
// 껍데기 id 는 __ERGO_ID__ 자리에 들어간다("bar" 또는 "tab-<id>" — 웹뷰 이름표와 같다).
(function () {
  const id = "__ERGO_ID__";
  const selector = __ERGO_READY__;
  const look = __ERGO_LOOK__; // 껍데기 자체 화면(막대·설정)만 {theme:"dark"|"light", vars:{"--acc-mid":"#…",…}}, 앱 화면(노트·패드·허브)은 null — 그 화면은 자기 색 파일 줄을 따른다
  const max0 = __ERGO_MAX__; // 이 웹뷰를 만들 때 창이 최대화·전체화면이었나 — 최대화한 채 처음 여는 탭이 둥근 틀로 뜨지 않게(껍데기가 이후 바뀜은 `__setMax` 로 알린다)
  const frame = __ERGO_FRAME__; // 창 모서리 둥글림(윈도만): {side:"top"|"bottom", r:<px>, edge:{dark,light}} — 막대는 위쪽 두 모서리, 보이는 탭은 아래쪽 두 모서리를 맡는다. 아니면 null
  const cellR = __ERGO_CELLR__; // 칸 모서리 반지름(px) — 앱 탭의 단독판 값(24)을 덮는다
  const startedHidden = __ERGO_HIDDEN__; // 창이 숨은 채(`--tray`·트레이) 만든 웹뷰인가
  const READY_MAX_MS = 20000;
  const invoke = (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args);
  const report = (kind, data) => invoke("page_report", { kind, data: data === undefined ? null : data });
  window.__ergo = { id, invoke, report, max: !!max0 }; // max: 창이 최대화·전체화면인가 — 앱 화면이 알고 싶으면 읽는다(둥근 틀은 아래에서 껍데기가 처리하므로 몰라도 된다)
  if (look) {
    // 껍데기가 색 파일을 다시 읽어 모습이 바뀌면 `window.__setLook(look)` 을 부른다(tabs::set_look). 문서 뿌리가 아직 없으면 DOMContentLoaded 에서
    const put = (l) => {
      const r = document.documentElement;
      r.dataset.theme = l.theme;
      for (const [k, v] of Object.entries(l.vars || {})) r.style.setProperty(k, v);
    };
    window.__setLook = (l) => { if (document.documentElement) put(l); else document.addEventListener("DOMContentLoaded", () => put(l)); };
    window.__setLook(look);
  }
  // 앱 탭(노트·패드·허브)의 칸 모서리: 단독판 값(`--loop-r` 24 — 허브는 `--r-pane` 24)을 탭 안에서만 덮는다. 페이지 소스는 안 고친다(단독판은 그대로).
  // 껍데기 자체 화면(look 있음)은 theme.css 가 같은 값을 직접 갖는다. 문서 뿌리에 `!important` 로 얹어 앱 쪽 `:root` 선언보다 앞서게 한다.
  if (!look) {
    const cells = new CSSStyleSheet();
    // 알약 꼴 칸 둘(노트 왼쪽 띠 `.ribbon` · 허브 머리 줄 `.head`)은 R 변수가 아니라 알약 값이라 따로 맞춘다(패드 띠는 이미 `--loop-r`).
    const pill = { "tab-note": ".ribbon", "tab-hub": ".head" }[id];
    // 칸 안 요소는 칸 R 을 넘지 않는다(안이 바깥보다 둥글면 어긋나 보인다): 카드·떠 있는 창 = 칸 R, 그 안 타일·단추·입력칸 = 칸 R − 2. 단독판의 이름 있는 값만 덮는다
    // (`--r-lg`·`--r-card` 18 → 칸 R, `--r-md`·`--r-tile`·`--r` 14·10 → 타일 R; 알약 `--r-pill`·원은 그대로).
    const tile = Math.max(cellR - 2, 0);
    let css = `:root { --loop-r: ${cellR}px !important; --r-pane: ${cellR}px !important; --r-lg: ${cellR}px !important; --r-card: ${cellR}px !important; --r-md: ${tile}px !important; --r-tile: ${tile}px !important; --r: ${tile}px !important; }`;
    if (pill) css += ` ${pill} { border-radius: ${cellR}px !important; }`;
    // 노트 단독판(`--r` 10)에서 원형이던 작은 요소(한 변 ≤ 20: 속성 경고 점 16·색 견본 20·접기 단추 20)는 `--r` 을 줄이면 둥근 네모가 되므로 원으로 되돌린다(같은 탭 `.color-swatch` 는 알약). 패드·허브에는 같은 꼴이 없다.
    if (id === "tab-note") css += " .pv-warn, .nb-swatch, .cm-lp-fold { border-radius: 50% !important; }";
    if (id === "tab-hub") {
      // 허브의 고정 px 규칙(변수 없이 12·16·14·10): 카드·떠 있는 창 = 칸 R, 줄·타일 = 타일 R
      css += ` .t-shortcuts .sc-note, .t-shortcuts.sc-tip, .t-shortcuts.sc-ghost, .t-todo .td-note, .t-todo .td-map { border-radius: ${cellR}px !important; }`
        + ` .mi, .tool-it, .todo-card u, .t-todo .td-tr, .t-todo .td-meet-row, .t-shortcuts .sc-grid-ic, .t-shortcuts .sc-cell { border-radius: ${tile}px !important; }`
        // BOM 표 아래 귀: 허브는 칸 R − 1 − 바닥 여백(16)으로 셈하는데 칸 R 8 이면 음수라 0 으로 눌려 위 귀(`--r-tile`)와 어긋난다 → 위와 같은 타일 R
        + ` :is(.t-bom-compare, .t-bom-check, .t-dwg-edit) { --r-corner: ${tile}px !important; }`;
    }
    cells.replaceSync(css);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, cells];
  }
  // 최대화·전체화면 신호(`window.__setMax`, tabs::push_max): 창 크기가 바뀔 때·탭을 보일 때·준비 보고 때 껍데기가 부른다. 둥근 틀을 쓰는 웹뷰(윈도)는 아래에서 `setMax` 를 덮어 틀도 다시 그린다.
  let setMax = () => {};
  window.__setMax = (on) => { if (window.__ergo) window.__ergo.max = !!on; setMax(on); };
  if (frame) {
    // 창이 투명이고 웹뷰 바탕도 투명이라(tabs.rs) 문서를 둥글게 자른 만큼 모서리 밖이 비쳐 바탕화면이 보인다. 페이지 소스(노트·패드·허브)는 안 고친다 — 자르기만 여기서 입힌다.
    // CSP(style-src 'self')는 인라인 스타일 속성·<style> 만 막고 CSSOM(constructed stylesheet)은 허용한다. 최대화·전체화면이면 R 0·바깥 선 없음(`window.__setMax`, tabs::on_resized).
    const sheet = new CSSStyleSheet();
    let max = !!max0;
    const paint = () => {
      const r = max ? 0 : frame.r;
      const rad = frame.side === "top" ? `${r}px ${r}px 0 0` : `0 0 ${r}px ${r}px`;
      const bw = frame.side === "top" ? "1px 1px 0 1px" : "0 1px 1px 1px";
      const dark = (document.documentElement && document.documentElement.dataset.theme) !== "light";
      // 루트의 배경 그림이 none 이면 body 배경이 캔버스 전체로 번져 자르기 밖까지 칠해진다 — 투명 그림 하나로 막아 body 배경이 body 칸에만 그려지게 한다
      sheet.replaceSync(`html { background-image: linear-gradient(transparent, transparent) !important; background-color: transparent !important; clip-path: inset(0 round ${rad}) !important; }` + (max ? "" :
        ` body::after { content: ""; position: fixed; inset: 0; z-index: 2147483647; pointer-events: none; border: solid ${dark ? frame.edge.dark : frame.edge.light}; border-width: ${bw}; border-radius: ${rad}; }`));
    };
    setMax = (on) => { max = !!on; paint(); };
    document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    paint();
    // 테마가 바뀌면 바깥 선 색을 다시 고른다(껍데기 자체 화면만 data-theme 이 있다)
    new MutationObserver(paint).observe(document, { attributes: true, attributeFilter: ["data-theme"], subtree: true });
  }
  // 찾기 단축키(R0726 연동 3단계, 설계 연동.md §4): SEARCH_CHORD(Ctrl, 맥은 Cmd 와 함께). 앱 코드는 안 바꾼다 — 캡처 단계에서 받아 껍데기에 알리면 껍데기가 찾기 탭을 연다(이미 열려 있으면 입력칸으로 초점).
  // 키는 세 앱(노트·패드·허브)의 키 표·CodeMirror·MathLive·브라우저와 겹치지 않는 첫 빈 조합을 test/hotkey_check.mjs 가 고르고 지킨다(사용자 2026-12-04 '시험으로 고름'). Alt 가 든 조합은 받지 않는다(입력기·자판 전환).
  const SEARCH_CHORD = "ctrl+shift+.";
  const CHORD = (() => {
    const t = SEARCH_CHORD.split("+");
    const key = t[t.length - 1];
    const named = { space: "Space", "/": "Slash", ".": "Period", ";": "Semicolon", ",": "Comma", "\\": "Backslash", "[": "BracketLeft", "]": "BracketRight", "`": "Backquote" };
    const code = /^[a-z]$/.test(key) ? "Key" + key.toUpperCase() : /^[0-9]$/.test(key) ? "Digit" + key : named[key] || "";
    return { shift: t.includes("shift"), key: key === "space" ? " " : key, code };
  })();
  addEventListener("keydown", (e) => {
    if (e.repeat || e.altKey || !(e.ctrlKey || e.metaKey) || e.shiftKey !== CHORD.shift) return;
    // 한글 입력 중에는 key 가 'ㅎ'·Process 이고 Shift 판 부호는 key 가 다른 글자(`.` → `>`)라 code 로 먼저 본다 — 자판 배열이 달라 code 가 안 맞는 글자 키만 key 로도 본다
    if (e.target?.hasAttribute?.("data-keycapture")) return; // 설정의 조합키 칸은 누른 키를 그대로 받는다(R0758)
    if (e.code !== CHORD.code && !(/^[a-z]$/.test(CHORD.key) && String(e.key).toLowerCase() === CHORD.key)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    report("hotkey").catch(() => {});
  }, true);
  // 명령 팔레트(R0746 나3, 설계 연동.md §18): Ctrl+K — 앱 탭이 알린 명령과 탭 이동을 한 팔레트로. 캡처 단계에서 받아 껍데기에 알린다(찾기 키와 같은 길).
  // 노트 편집기에서 글을 고른 채 누르면 링크 걸기(노트 키 표의 Ctrl+K)가 먼저다. 패드의 문서 안 찾기는 Ctrl+F 로 옮겼다(패드 app.js).
  addEventListener("keydown", (e) => {
    if (e.repeat || e.altKey || e.shiftKey || !(e.ctrlKey || e.metaKey)) return;
    if (e.code !== "KeyK" && String(e.key).toLowerCase() !== "k") return;
    if (e.target?.hasAttribute?.("data-keycapture")) return;
    const sel = getSelection && getSelection();
    if (sel && !sel.isCollapsed && e.target && e.target.closest && e.target.closest(".cm-editor")) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    report("palette").catch(() => {});
  }, true);
  // 앱 탭이 `window.__ergoCommands()`(명령 목록: [{id, title, key?}])와 `window.__ergoRun(id)` 를 만들어 두면 껍데기에 알린다 — 열린 뒤·바뀐 때(`__ergoCommandsChanged`)·다시 보일 때
  const pushCommands = () => {
    if (typeof window.__ergoCommands !== "function") return;
    try { const list = window.__ergoCommands(); if (Array.isArray(list)) report("commands", list).catch(() => {}); } catch { /* 앱이 아직 준비 전 */ }
  };
  window.__ergoCommandsChanged = pushCommands;
  // 앱별 설정 한 틀(R0746 나2 2단계, 설계 연동.md §20): 앱 탭이 `window.__ergoSettings()` → {ready, why?, notice?, rows:[…]} 와 `window.__ergoSetSetting(id, value)` 를 만들어 두면 껍데기가 설정 탭에 보인다.
  // 알리는 때는 명령 목록과 같다 — 열린 뒤·앱이 `__ergoSettingsChanged()` 를 부를 때·다시 보일 때. 준비 전이면 앱이 {ready:false, why} 를 알린다(줄 없음 = 값을 보이지도 보내지도 않는다).
  const pushSettings = () => {
    if (typeof window.__ergoSettings !== "function") return;
    try { const st = window.__ergoSettings(); if (st && typeof st === "object") report("settings", st).catch(() => {}); } catch { /* 앱이 아직 준비 전 */ }
  };
  window.__ergoSettingsChanged = pushSettings;
  addEventListener("load", () => setTimeout(() => { pushCommands(); pushSettings(); }, 1500));
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") { pushCommands(); pushSettings(); } });
  // 숨은 창에서는 그림 틀이 안 돌 수 있다 — '준비'가 안 오면 시작 뒤의 일(업데이트 표식·파일 열기·알람)이 기다린 만큼 늦으므로 그림을 기다리지 않는다
  const frames = startedHidden ? (fn) => setTimeout(fn, 0) : (fn) => requestAnimationFrame(() => requestAnimationFrame(fn));
  const done = (appReady) => frames(() => report("ready", { w: innerWidth, h: innerHeight, app_ready: appReady }));
  addEventListener("load", () => {
    if (!selector) return done(true);
    if (document.querySelector(selector)) return done(true);
    const t0 = performance.now();
    const mo = new MutationObserver(() => {
      if (document.querySelector(selector)) { mo.disconnect(); done(true); }
      else if (performance.now() - t0 > READY_MAX_MS) { mo.disconnect(); done(false); }
    });
    mo.observe(document.documentElement, { childList: true, subtree: true });
    setTimeout(() => { if (!document.querySelector(selector)) { mo.disconnect(); done(false); } }, READY_MAX_MS);
  });
})();
