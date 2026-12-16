// 겹침 판 공용 틀(R0716 ②-C, 설계안 6.3 #4·6.6): 작업대·책 창·부품 고르기·팩 목록·'쓴 부품'이 같은 틀을 쓴다.
//  · 뒤 문서는 `inert`(마우스·키보드·보조 기기가 닿지 않는다), Tab 은 판 안에서만 돈다, Esc 는 닫는다, 닫으면 연 단추로 초점이 돌아간다.
//  · 단독판은 제목 줄(탭 줄) 아래부터 채워 창 끌기·최소화·닫기 단추를 가리지 않고, 디자이너 탭(`padHost.embedded`)은 웹뷰 전체를 채운다(아래 두 모서리는 껍데기가 R32 로 자르므로 CSS 가 판 아래 쪽 단추를 모서리에서 띄운다).
//  · 한 번에 하나만 뜬다. 판이 열린 동안 탭을 바꾸거나 문서를 닫으면 app.js 가 closeAll 을 먼저 부른다(열린 판이 다른 문서 위에 남지 않게).
//  · Ctrl+Z: 판 안의 글 입력칸에 확정 안 된 글이 있으면 칸이 되돌리고(owns·dirty), 아니면 문서의 되돌리기가 돈다(작업대의 변경은 모두 문서 편집이라 되돌릴 수 있다).
//  · 옆 판(R0716 ③, 설계안 6.4 #3): 넓은 창(DOCK_MIN px 이상)에서 작업대를 문서 옆에 붙여 연다 — 뒤 문서를 막지 않고(inert 없음·Tab 안 가둠) 문서가 판 폭만큼 좁아진다. 좁은 창에서는 단추가 없고 늘 전체 판이다.
//    고른 보기는 기억한다(localStorage padWbDock). 창이 좁아지면 이 판만 전체 판으로 돌아가고, 다시 넓어지면 옆 판으로 간다.
// 고전 스크립트: 브라우저에서는 window.padPanel.
(function (root) {
  const FOCUSABLE = 'a[href],button,input,select,textarea,summary,[tabindex]';
  let top = null;
  const DOCK_KEY = "padWbDock";
  const DOCK_MIN = 1100;
  const wide = () => (root.innerWidth || 0) >= DOCK_MIN;
  const dockPref = () => { try { return root.localStorage?.getItem(DOCK_KEY) === "1"; } catch { return false; } };
  const setDockPref = (on) => { try { root.localStorage?.setItem(DOCK_KEY, on ? "1" : "0"); } catch { /* 저장소가 없으면 이번 판만 */ } };

  const usable = (el) => !el.disabled && !el.hidden && el.tabIndex >= 0 && !el.closest("[hidden],[inert]") && (!el.getClientRects || el.getClientRects().length > 0);
  const stops = (box) => Array.from(box.querySelectorAll(FOCUSABLE)).filter(usable);

  /** 뒤 문서를 막을 요소: 앱 안 전부(단독판은 창 끌기·탭 줄이 든 .topbar 만 남긴다). */
  function behind(document, embedded) {
    const app = document.querySelector(".app");
    if (!app) return [];
    return embedded ? [app] : Array.from(app.children).filter((c) => !c.classList.contains("topbar"));
  }

  /**
   * 판을 연다. 돌려주는 핸들: el·head·body·setTitle·close(reason)·focusFirst.
   * onClose(reason) 이 false 를 돌려주면 닫지 않는다(저장 중 등). reason: "close"|"esc"|"replace"|"doc"(문서·탭이 바뀜)|…
   */
  function open({ document = root.document, title = "", label = "", className = "", returnFocus = null, embedded = !!(root.padHost && root.padHost.embedded), onClose = null } = {}) {
    const keepReturn = top ? top.returnTo : null;
    if (top) top.close("replace");
    const el = document.createElement("div");
    el.className = `wb-panel${className ? ` ${className}` : ""}${embedded ? " embedded" : ""}`;
    el.setAttribute("role", "dialog");
    el.setAttribute("data-motion", "pop"); // 들어옴·나감(R0721, motion.js) — 옆 판은 열 때 바로 옆으로 붙으므로 보기 바꿈에는 다시 돌리지 않는다
    el.setAttribute("aria-modal", "true");
    el.setAttribute("aria-label", label || title || "판");
    const head = document.createElement("header");
    head.className = "wb-head";
    const h = document.createElement("h2");
    h.className = "wb-title";
    h.textContent = title;
    head.append(h);
    const body = document.createElement("div");
    body.className = "wb-body";
    el.append(head, body);
    document.body.append(el);

    const blocked = behind(document, embedded).map((n) => [n, n.inert]);
    for (const [n] of blocked) n.inert = true;
    const returnTo = returnFocus || keepReturn || document.activeElement;
    let closed = false;
    let fresh = true;
    root.requestAnimationFrame?.(() => { fresh = false; });
    const cleanups = [];

    const handle = {
      el, head, body, returnTo, title: h, docked: false,
      /** 옆 판(on)·전체 판(off)으로 바꾼다. 옆 판은 뒤 문서를 막지 않는다. */
      dock(on) {
        if (closed || on === handle.docked) return;
        handle.docked = on;
        if (fresh) el.setAttribute("data-motion", on ? "slide-right" : "pop"); // 처음 그리기 전(기억한 보기로 열림)에만 — 열린 판의 보기 바꿈에는 움직임을 다시 돌리지 않는다
        el.classList.toggle("docked", on);
        document.body.classList.toggle("wb-docked", on);
        el.setAttribute("aria-modal", String(!on));
        for (const [n, was] of blocked) n.inert = on ? was : true;
      },
      setTitle(t) { h.textContent = t; if (!label) el.setAttribute("aria-label", t); },
      focusFirst() { (stops(body)[0] || stops(head)[0] || el).focus?.({ preventScroll: true }); },
      close(reason = "close") {
        if (closed) return true;
        if (onClose && onClose(reason) === false) return false;
        closed = true;
        document.removeEventListener("keydown", keydown, true);
        for (const f of cleanups) f();
        document.body.classList.remove("wb-docked");
        if (root.padMotion) { el.inert = true; root.padMotion.remove(el); } else el.remove(); // 나가는 동안 마우스·키보드가 닿지 않는다
        for (const [n, was] of blocked) n.inert = was;
        if (top === handle) top = null;
        if (reason !== "replace" && reason !== "doc" && returnTo && returnTo.isConnected !== false && !returnTo.hidden) returnTo.focus?.({ preventScroll: true });
        return true;
      },
    };
    // 판 밖(앞 문서·질문 창)으로 초점이 새지 않게 Tab 을 가둔다. Esc 는 안쪽이 먼저 쓰면(열린 목록·찾기 지우기 등 defaultPrevented) 닫지 않는다.
    function keydown(e) {
      if (handle.docked && e.key === "Tab") return; // 옆 판은 문서와 함께 쓴다 — 초점을 가두지 않는다
      if (handle.docked && e.key === "Escape" && !root.isImeKeyEvent?.(e) && !el.contains(document.activeElement)) return; // 문서 쪽 Esc 는 문서 몫
      if (e.key === "Tab") {
        if (document.getElementById("ask") && !document.getElementById("ask").hidden) return; // 질문 창이 위에 있으면 질문 창이 자기 초점을 가둔다
        const list = stops(el);
        if (!list.length) { e.preventDefault(); return; }
        const first = list[0], last = list[list.length - 1], active = document.activeElement;
        if (!el.contains(active)) { e.preventDefault(); first.focus(); }
        else if (e.shiftKey && active === first) { e.preventDefault(); last.focus(); }
        else if (!e.shiftKey && active === last) { e.preventDefault(); first.focus(); }
      } else if (e.key === "Escape" && !root.isImeKeyEvent?.(e) && !e.defaultPrevented) {
        if (document.getElementById("ask") && !document.getElementById("ask").hidden) return;
        e.preventDefault();
        e.stopPropagation();
        handle.close("esc");
      }
    }
    document.addEventListener("keydown", keydown, true);
    handle.onClose = (f) => cleanups.push(f);
    top = handle;
    return handle;
  }

  /**
   * 머리에 붙일 '옆 판으로 / 전체 판으로' 단추(좁은 창에서는 숨김). 열 때 기억한 보기가 옆 판이고 창이 넓으면 곧바로 옆 판이 된다. 창 폭이 바뀌면 판이 따라간다.
   */
  function dockButton(handle) {
    const document = handle.el.ownerDocument;
    const b = document.createElement("button");
    b.type = "button";
    b.className = "wb-btn wb-dock-btn";
    const paint = () => {
      b.hidden = !wide();
      b.textContent = handle.docked ? "전체 판으로" : "옆 판으로";
      b.title = handle.docked ? "문서를 가리는 전체 판으로 바꿉니다" : "문서 옆에 붙여 문서 변수를 보며 입력합니다";
      b.setAttribute("aria-pressed", String(handle.docked));
    };
    b.addEventListener("click", () => { handle.dock(!handle.docked); setDockPref(handle.docked); paint(); if (!handle.docked) handle.focusFirst(); });
    const follow = () => { if (handle.docked && !wide()) handle.dock(false); else if (!handle.docked && wide() && dockPref()) handle.dock(true); paint(); };
    root.addEventListener("resize", follow);
    handle.onClose(() => root.removeEventListener("resize", follow));
    if (wide() && dockPref()) handle.dock(true);
    paint();
    return b;
  }

  const current = () => top;
  const isOpen = () => top !== null;
  /** 탭 바꾸기·문서 닫기·팩 바뀜 때: 열린 판을 닫는다(돌려줄 초점은 없다). */
  const closeAll = (reason = "doc") => (top ? top.close(reason) : true);
  /** 판 안의 요소인가. */
  const owns = (el) => !!top && !!el && top.el.contains(el);
  /** 판 안의 글 입력칸이 확정 안 된 글을 들고 있는가(Ctrl+Z 를 칸에 맡길지) — 칸이 data-dirty="1" 을 걸어 둔다. */
  const textUndoOwned = (el) => owns(el) && !!el.matches && el.matches("input,textarea") && el.dataset.dirty === "1";

  const api = { open, dockButton, current, isOpen, closeAll, owns, textUndoOwned, stops };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padPanel = api;
})(typeof window !== "undefined" ? window : globalThis);
