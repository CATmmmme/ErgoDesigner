// 출처: apps/note/web/js/ui/titlebar.js (노트의 한 줄 제목·창 단추).
// Tauri 내장 data-tauri-drag-region 처리가 빈 곳 끌기·두 번 누르기 최대화를 맡는다.
(() => {
  const DRAG_ATTR = "data-tauri-drag-region";
  const DRAG_SEL = ".topbar, .tabrow, .tabs, .ribbon, .ribbon-top, .ribbon-scroll, .ribbon-sep";
  const frameApi = (w) => {
    if (w?.padHost?.embedded) return null; // ErgoDesigner 탭 안(R0714): 창 틀·제목 줄은 껍데기가 맡는다 — 창 단추를 그리지 않는다
    const api = w?.__TAURI__?.window;
    return typeof api?.getCurrentWindow === "function" ? api : null;
  };
  const isDragSpot = (el) => !!(el && typeof el.matches === "function" && el.matches(DRAG_SEL));
  const GLYPH = {
    min: [["path", { d: "M0 5.5h10" }]],
    max: [["rect", { x: "0.5", y: "0.5", width: "9", height: "9" }]],
    restore: [["rect", { x: "0.5", y: "2.5", width: "7", height: "7" }], ["path", { d: "M2.5 2.5V0.5h7v7h-2" }]],
    close: [["path", { d: "M0.5 0.5l9 9M9.5 0.5l-9 9" }]],
  };
  function glyph(doc, name) {
    const svg = doc.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 10 10");
    svg.setAttribute("class", "wc-glyph wc-" + name + "-glyph");
    svg.setAttribute("aria-hidden", "true");
    for (const [tag, attrs] of GLYPH[name]) {
      const el = doc.createElementNS("http://www.w3.org/2000/svg", tag);
      for (const [key, value] of Object.entries(attrs)) el.setAttribute(key, value);
      svg.append(el);
    }
    return svg;
  }
  function button(doc, name, label, icons, action) {
    const el = doc.createElement("button");
    el.type = "button";
    el.className = "wc-btn wc-" + name;
    el.title = label;
    el.setAttribute("aria-label", label);
    el.tabIndex = -1;
    el.append(...icons.map((icon) => glyph(doc, icon)));
    el.addEventListener("mousedown", (event) => event.preventDefault()); // 창 조작은 질문·편집기의 원래 초점을 유지한다
    el.addEventListener("click", async () => { try { await action(); } catch { /* 다음 조작 때 다시 시도 */ } });
    return el;
  }
  let started = false;
  function initTitlebar(w) {
    const api = frameApi(w);
    if (!api || started) return false; // 웹 판에는 DOM·이벤트도 더하지 않는다
    started = true;
    const doc = w.document, root = doc.documentElement, win = api.getCurrentWindow();
    root.dataset.frame = "tauri";
    w.addEventListener("mousedown", (event) => {
      if (event.button === 0 && isDragSpot(event.target)) event.target.setAttribute(DRAG_ATTR, "");
    }, true);
    const max = button(doc, "max", "최대화", ["max", "restore"], () => win.toggleMaximize());
    const bar = doc.createElement("div");
    bar.className = "wincontrols";
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", "창 단추");
    bar.append(button(doc, "min", "최소화", ["min"], () => win.minimize()), max,
      // close() → app.js onCloseRequested → 트레이로 숨기기(끝내기는 트레이 메뉴). 직접 destroy하지 않는다.
      button(doc, "close", "닫기", ["close"], () => win.close()));
    doc.body.append(bar);
    const syncMax = async () => {
      let maximized = false;
      try { maximized = await win.isMaximized(); } catch { /* 모르면 보통 창으로 */ }
      root.toggleAttribute("data-maximized", maximized);
      max.title = maximized ? "이전 크기로" : "최대화";
      max.setAttribute("aria-label", max.title);
    };
    syncMax();
    try { Promise.resolve(win.onResized(syncMax)).catch(() => {}); } catch { /* 상태 알림 실패에도 창 단추는 유지 */ }
    return true;
  }
  window.padTitlebar = { DRAG_ATTR, DRAG_SEL, frameApi, isDragSpot, initTitlebar };
  initTitlebar(window);
})();
