// 창 틀 그리기(DOM): 문서 탭 줄·탭 모음·영역 넣기 메뉴(명령 단추는 index.html 의 왼쪽 띠). 계산은 tabs.js(window.padTabs), 문서와의 연결은 app.js 가 hooks 로 한다.
// 참고처 Fluent 2(PC 프로그램), 시안 mockups/a.html. 시험: tests/tabs.test.js(논리), tests/browser_smoke.mjs(실제 화면·좁은 창).
// app.js 는 window.padFrame 이 있을 때만 여러 문서 탭 화면으로 돈다(없으면 문서 하나 화면 — 시험용 가짜 DOM).
(() => {
  const T = window.padTabs;
  const $ = (id) => document.getElementById(id);
  const icon = (n) => `<svg class="i" aria-hidden="true"><use href="#i-${n}"/></svg>`;
  const EXPORT_ITEMS = [["docx", "Word 문서(docx)"], ["tex", "LaTeX(tex)"], ["md", "Markdown(md)"], ["html", "웹 문서(html)"], ["odpadz", "묶음(.odpadz)"]]; // 탭 메뉴 '내보내기' 항목 = Rust doc_export 의 format
  // 판 파일(.odboard)의 묶음은 .odboardz 다(보드 설계서 6절) — 옛 계산서의 .odpadz 와 짝이 다르다.
  const exportItemsOf = (t) => (/\.odboard$/i.test(t.path || "") ? EXPORT_ITEMS.map((i) => (i[0] === "odpadz" ? ["odboardz", "묶음(.odboardz)"] : i)) : EXPORT_ITEMS);
  const DRAG_PX = 5; // 이만큼 움직여야 끌기로 친다(누르기와 구별)

  let model = T.create();
  let saved = T.parse("");
  let hooks = { activate() {}, closeTab() {}, changed() {} };
  let lastKey = "";
  let lastSig = "";

  // ---- 상태 알림 ----
  const snapshot = (activeId) => model.snapshot(activeId); // activeId 를 주면 그 탭을 현재 탭으로 담는다(닫기 직전 저장)
  function notify() {
    const key = JSON.stringify(snapshot());
    if (key === lastKey) return;
    lastKey = key;
    hooks.changed();
  }

  // ---- 탭 줄 ----
  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };

  function chipEl(g, count) {
    const b = el("button", "gchip");
    b.dataset.gid = g.id;
    b.style.setProperty("--g", `var(--g-${g.color})`);
    if (g.name) b.append(el("span", "gn", g.name));
    if (g.collapsed) b.append(el("span", "gc", String(count)));
    b.setAttribute("aria-expanded", String(!g.collapsed));
    b.setAttribute("aria-label", `탭 모음 ${g.name || "이름 없음"} ${g.collapsed ? "펴기" : "접기"}`);
    b.title = `탭 모음 ${g.name || ""} ${g.collapsed ? "펴기" : "접기"} (오른쪽 클릭: 이름·색)`;
    return b;
  }

  function tabEl(t) {
    const label = model.label(t);
    const box = el("div", `tab${model.active === t.id ? " on" : ""}${t.group ? " in" : ""}${t.dirty ? " dirty" : ""}`);
    box.dataset.id = t.id;
    if (t.group) box.style.setProperty("--g", `var(--g-${model.group(t.group).color})`);
    const main = el("button", "tb");
    main.setAttribute("role", "tab");
    main.setAttribute("aria-selected", String(model.active === t.id));
    main.title = t.path || label;
    main.innerHTML = icon(t.kind === "project" ? "nodes" : t.kind === "mysel" ? "sel" : "doc");
    main.append(el("span", "tt", label));
    if (t.dirty) {
      const d = el("span", "dot");
      d.title = "저장 안 함";
      d.setAttribute("role", "img");
      d.setAttribute("aria-label", "저장 안 함");
      main.append(d);
    }
    const x = el("button", "x");
    x.title = "탭 닫기 (Ctrl+W)";
    x.setAttribute("aria-label", `${label} 닫기`);
    x.innerHTML = icon("close");
    box.append(main, x);
    return box;
  }

  function render() {
    const sig = JSON.stringify([model.tabs.map((t) => [t.id, model.label(t), t.dirty, t.group, t.path]), model.groups, model.active]);
    if (sig === lastSig) return;
    lastSig = sig;
    const frag = document.createDocumentFragment();
    for (const it of model.items()) {
      if (it.chip) frag.append(chipEl(it.chip, it.count));
      else if (!it.hidden) frag.append(tabEl(it.tab));
    }
    $("tabs").replaceChildren(frag);
    revealActive();
  }

  // 현재 탭이 탭 줄 밖으로 밀려 있으면 보이는 자리까지 민다(탭 줄 안에서만 — 창 전체는 건드리지 않는다)
  function revealActive() {
    const box = $("tabs"), on = box.querySelector(".tab.on");
    if (!on) return;
    const b = box.getBoundingClientRect(), t = on.getBoundingClientRect();
    // 탭이 탭 줄보다 넓으면 닫기(x)가 있는 오른쪽 끝을 보인다: 왼쪽으로는 오른쪽 여유만큼만 민다
    if (t.right > b.right) box.scrollLeft += t.right - b.right;
    else if (t.left < b.left) box.scrollLeft -= Math.min(b.left - t.left, b.right - t.right);
  }

  const visibleIds = () => model.items().filter((x) => x.tab && !x.hidden).map((x) => x.tab.id);

  // 패널을 연 뒤 창 높이가 바뀔 수 있으므로 닫는 시점의 띠 배치로 복귀할 곳을 고른다.
  function restoreRibbonFocus(button) {
    let target = button;
    if (button?.closest?.(".ribbon")) {
      const visible = (b) => b && !b.hidden && !b.disabled;
      if (!visible(button)) {
        const more = $("ribbon-more");
        const buttons = [...document.querySelector(".ribbon").querySelectorAll("button")];
        const at = buttons.indexOf(button);
        target = visible(more) ? more : [...buttons.slice(at + 1), ...buttons.slice(0, at)].find(visible);
      }
    }
    target?.focus();
  }

  // ---- 메뉴 ----
  const menus = () => [$("add-pop"), $("ribbon-more-pop"), $("ctx")];
  let opener = null; // 메뉴를 연 단추(닫을 때 포커스를 돌려준다)
  function hideMenus(restore) {
    for (const m of menus()) m.hidden = true;
    $("add-open").setAttribute("aria-expanded", "false");
    $("ribbon-more").setAttribute("aria-expanded", "false");
    if (restore && opener?.isConnected) restoreRibbonFocus(opener);
    opener = null;
  }
  // (x, y) 자리에 메뉴를 열되 창 밖으로 나가지 않게 당긴다. right 면 x 를 메뉴의 오른쪽 끝으로 본다.
  function showMenu(m, x, y, right = false) {
    for (const o of menus()) if (o !== m) o.hidden = true;
    // 최종 가로 자리에서 먼저 잰다. 긴 이름은 남은 폭 안에서 줄바꿈한다.
    const besideRibbon = m === $("add-pop") || m === $("ribbon-more-pop");
    const left = besideRibbon && !right ? Math.max(8, x) : 8;
    m.style.left = `${left}px`;
    m.style.top = "8px";
    m.style.maxWidth = `${innerWidth - left - 8}px`;
    m.hidden = false;
    const r = m.getBoundingClientRect();
    m.style.left = `${Math.max(8, Math.min(right ? x - r.width : x, innerWidth - r.width - 8))}px`;
    m.style.top = `${Math.max(8, Math.min(y, innerHeight - r.height - 8))}px`;
    (m.querySelector(".mi:not(:disabled):not([hidden]), input, select") || m).focus?.();
  }
  // 메뉴 단추는 왼쪽 띠에 있어 메뉴를 띠 오른쪽, 단추와 같은 높이에서 연다(띠를 덮지 않는다).
  const toggleMenu = (m, anchor) => {
    const open = m.hidden;
    hideMenus(false);
    if (!open) return;
    opener = anchor.hidden ? $("ribbon-more") : anchor;
    anchor.setAttribute("aria-expanded", "true");
    const r = opener.getBoundingClientRect();
    showMenu(m, r.right + 2, r.top);
  };
  const item = (label, run, disabled) => {
    const b = el("button", "mi", label);
    b.setAttribute("role", "menuitem");
    b.disabled = !!disabled;
    b.onclick = run;
    return b;
  };

  function bindRibbon() {
    const ribbon = document.querySelector(".ribbon");
    const box = document.querySelector(".ribbon-scroll");
    const more = $("ribbon-more");
    const entries = [...box.children].filter((e) => e !== more);
    const buttons = entries.filter((e) => e.tagName === "BUTTON");
    let hiddenButtons = [];
    const syncActive = () => {
      more.dataset.active = String(hiddenButtons.some((b) => b.getAttribute("aria-expanded") === "true"));
    };
    new MutationObserver(syncActive).observe(box, { subtree: true, attributes: true, attributeFilter: ["aria-expanded"] });
    // 명령 높이는 고정이다. 숨긴 항목을 다시 펼쳐 재면 열린 메뉴의 초점·스크롤이 흔들린다.
    const heights = entries.map((e) => {
      const s = getComputedStyle(e);
      return e.getBoundingClientRect().height + parseFloat(s.marginTop) + parseFloat(s.marginBottom);
    });
    more.hidden = false;
    const moreHeight = more.getBoundingClientRect().height;
    let availableHeight = null;
    const layout = () => {
      const height = box.clientHeight;
      if (height === availableHeight) return;
      availableHeight = height;
      const active = document.activeElement;
      const total = heights.reduce((a, b) => a + b, 0);
      const overflow = total > height;
      const available = height - (overflow ? moreHeight : 0);
      let used = 0, last = -1;
      for (let i = 0; i < entries.length; i++) {
        used += heights[i];
        if (used > available) break;
        if (entries[i].tagName === "BUTTON") last = i;
      }
      entries.forEach((e, i) => { if (e.hidden !== (i > last)) e.hidden = i > last; });
      hiddenButtons = buttons.filter((b) => b.hidden);
      more.hidden = !overflow;
      syncActive();
      if (!$("ribbon-more-pop").hidden) hideMenus(false);
      if (active && buttons.includes(active) && active.hidden) restoreRibbonFocus(active);
      else if (active === more && more.hidden) restoreRibbonFocus(more);
      else if ($("ribbon-more-pop").contains(active)) restoreRibbonFocus(more);
    };
    more.onclick = () => {
      const menu = $("ribbon-more-pop");
      if (menu.hidden) {
        menu.replaceChildren(...hiddenButtons.map((source) => {
          const b = item(source.getAttribute("aria-label"), () => {
            hideMenus(false);
            more.focus();
            source.click();
          }, source.disabled);
          b.dataset.command = source.id;
          b.prepend(source.querySelector("svg").cloneNode(true));
          for (const attr of ["aria-expanded", "aria-controls", "aria-haspopup"]) {
            if (source.hasAttribute(attr)) b.setAttribute(attr, source.getAttribute(attr));
          }
          return b;
        }));
      }
      toggleMenu(menu, more);
    };
    new ResizeObserver(layout).observe(ribbon);
    layout();
  }
  // 오른쪽 클릭 메뉴(탭·모음 이름표).
  function contextMenu(x, y, nodes) {
    const m = $("ctx");
    m.replaceChildren(...nodes);
    opener = document.activeElement;
    showMenu(m, x, y);
  }

  // 모음 이름·색 고치기 창: 이름 칸 + 색 고르기 + 모음 풀기.
  function groupEditor(gid, x, y) {
    const g = model.group(gid);
    if (!g) return;
    const name = el("input", "gname");
    name.maxLength = 40;
    name.placeholder = "모음 이름";
    name.value = g.name;
    name.setAttribute("aria-label", "탭 모음 이름");
    name.oninput = () => {
      model.rename(gid, name.value);
      render();
      notify();
    };
    name.onkeydown = (e) => {
      if (e.key === "Enter" && !isImeKeyEvent(e)) hideMenus(true);
    };
    const sw = el("div", "swatches");
    for (const c of T.COLORS) {
      const b = el("button", "sw");
      b.style.setProperty("--g", `var(--g-${c})`);
      b.title = T.COLOR_LABEL[c];
      b.setAttribute("aria-label", T.COLOR_LABEL[c]);
      b.setAttribute("aria-pressed", String(g.color === c));
      b.onclick = () => {
        model.recolor(gid, c);
        for (const o of sw.children) o.setAttribute("aria-pressed", String(o === b));
        render();
        notify();
      };
      sw.append(b);
    }
    const release = item("모음 풀기", () => {
      for (const t of [...model.members(gid)]) model.ungroup(t.id);
      render();
      notify();
      hideMenus(true);
    });
    contextMenu(x, y, [name, sw, el("div", "mline"), release]);
    name.focus();
    name.select();
  }

  function tabMenu(id, x, y) {
    const t = model.tab(id);
    if (!t) return;
    const after = (fn) => () => {
      fn();
      render();
      notify();
      hideMenus(true);
    };
    const nodes = [];
    if (!t.group) {
      nodes.push(
        item("새 모음에 넣기", () => {
          const gid = model.newGroup(id);
          render();
          notify();
          const chip = $("tabs").querySelector(`[data-gid="${gid}"]`);
          const r = chip ? chip.getBoundingClientRect() : { left: x, bottom: y };
          groupEditor(gid, r.left, r.bottom + 2); // 새 모음은 바로 이름을 짓게 한다
        }),
      );
    }
    for (const g of model.groups) {
      if (g.id !== t.group) nodes.push(item(`${g.name ? `‘${g.name}’` : `이름 없는 ${T.COLOR_LABEL[g.color]}`} 모음에 넣기`, after(() => model.addToGroup(id, g.id))));
    }
    if (t.group) nodes.push(item("모음에서 빼기", after(() => model.ungroup(id))));
    // 문서 내보내기(W7-8 [AI 제안] 이름·자리): 계산서를 다른 형식 파일 하나로. 문서 탭에만, 훅이 있을 때만. 형식 이름은 Rust 명령 doc_export 의 format 값.
    if (hooks.exportDoc && t.kind !== "project" && t.kind !== "mysel") {
      nodes.push(el("div", "mline"));
      for (const [format, label] of exportItemsOf(t)) nodes.push(item(`${label}로 내보내기…`, () => { hideMenus(false); hooks.exportDoc(id, format); }));
    }
    nodes.push(el("div", "mline"), item("탭 닫기", () => { hideMenus(false); hooks.closeTab(id); }));
    contextMenu(x, y, nodes);
  }

  // ---- 탭 줄 이벤트(위임) ----
  function dropIndex(x, dragged) {
    const rest = model.tabs.filter((t) => t.id !== dragged);
    for (const box of $("tabs").querySelectorAll(".tab")) {
      if (box.dataset.id === dragged) continue;
      const r = box.getBoundingClientRect();
      if (x < r.left + r.width / 2) return { at: rest.findIndex((t) => t.id === box.dataset.id), box, side: "before" };
    }
    const last = [...$("tabs").querySelectorAll(".tab")].filter((b) => b.dataset.id !== dragged).at(-1);
    return { at: rest.length, box: last, side: "after" };
  }

  function bindTabs() {
    const tabs = $("tabs");
    tabs.addEventListener("click", (e) => {
      const chip = e.target.closest(".gchip");
      if (chip) {
        model.toggle(chip.dataset.gid);
        render();
        return notify();
      }
      const box = e.target.closest(".tab");
      if (!box) return;
      if (e.target.closest(".x")) hooks.closeTab(box.dataset.id);
      else hooks.activate(box.dataset.id);
    });
    tabs.addEventListener("mousedown", (e) => {
      if (e.button === 1) e.preventDefault(); // 가운데 누르기의 자동 스크롤을 막는다
    });
    tabs.addEventListener("auxclick", (e) => {
      const box = e.target.closest(".tab");
      if (e.button === 1 && box) hooks.closeTab(box.dataset.id);
    });
    tabs.addEventListener("contextmenu", (e) => {
      const chip = e.target.closest(".gchip");
      const box = e.target.closest(".tab");
      if (!chip && !box) return;
      e.preventDefault();
      if (chip) groupEditor(chip.dataset.gid, e.clientX, e.clientY);
      else tabMenu(box.dataset.id, e.clientX, e.clientY);
    });
    // 끌어서 순서 바꾸기: 포인터 이벤트로 직접 한다(HTML5 끌기는 Tauri 창의 파일 끌기 설정과 부딪친다).
    let drag = null;
    const clearMark = () => tabs.querySelectorAll(".drop-before, .drop-after").forEach((b) => b.classList.remove("drop-before", "drop-after"));
    tabs.addEventListener("pointerdown", (e) => {
      const box = e.target.closest(".tab");
      if (e.button !== 0 || !box || e.target.closest(".x")) return;
      drag = { id: box.dataset.id, x: e.clientX, on: false, to: null };
    });
    tabs.addEventListener("pointermove", (e) => {
      if (!drag) return;
      if (!drag.on && Math.abs(e.clientX - drag.x) < DRAG_PX) return;
      if (!drag.on) tabs.setPointerCapture(e.pointerId);
      drag.on = true;
      clearMark();
      drag.to = dropIndex(e.clientX, drag.id);
      drag.to.box?.classList.add(drag.to.side === "before" ? "drop-before" : "drop-after");
    });
    const finish = (e) => {
      const d = drag;
      drag = null;
      if (!d || !d.on) return;
      clearMark();
      if (tabs.hasPointerCapture(e.pointerId)) tabs.releasePointerCapture(e.pointerId);
      if (e.type === "pointerup" && d.to) {
        model.move(d.id, d.to.at);
        lastSig = "";
        render();
        notify();
      }
    };
    tabs.addEventListener("pointerup", finish);
    tabs.addEventListener("pointercancel", finish);
  }

  function bindMenus() {
    $("add-open").onclick = () => toggleMenu($("add-pop"), $("add-open"));
    // 메뉴 단추에서 ↓ 로도 연다(aria-haspopup 단추의 관례)
    for (const [button, menu] of [["add-open", "add-pop"], ["ribbon-more", "ribbon-more-pop"]]) {
      $(button).addEventListener("keydown", (e) => {
        if (e.key !== "ArrowDown" || e.altKey || !$(menu).hidden) return;
        e.preventDefault();
        $(button).click();
      });
    }
    for (const m of menus()) {
      m.addEventListener("click", (e) => {
        if (m !== $("ribbon-more-pop") && e.target.closest("button.mi")) setTimeout(() => hideMenus($("ask").hidden), 0); // 질문을 열었으면 첫 단추의 초점을 뺏지 않는다
      });
    }
    $("pick-tool").addEventListener("change", () => hideMenus(false));
    document.addEventListener("click", (e) => {
      if (!e.target.closest(".menu, #add-open, #ribbon-more")) hideMenus(false);
    });
    window.addEventListener("blur", () => hideMenus(false));
    window.addEventListener("resize", () => hideMenus(false));
    // 메뉴 안 키: ↑↓ 로 고르고 Esc 로 닫는다. 메뉴 밖으로 Tab 하면 닫는다.
    document.addEventListener(
      "keydown",
      (e) => {
        const open = menus().find((m) => !m.hidden);
        if (!open || isImeKeyEvent(e)) return;
        if (e.key === "Escape") {
          e.preventDefault();
          e.stopPropagation();
          return hideMenus(true);
        }
        if (e.key === "Tab" && !open.contains(document.activeElement)) return hideMenus(false);
        if (e.target.tagName === "INPUT") return;
        const stops = [...open.querySelectorAll(".mi:not(:disabled):not([hidden]), select:not(:disabled), .sw")];
        const to = T.menuStep(e.key, stops.indexOf(document.activeElement), stops.length, !!e.target.closest?.('[role="menuitem"], [role="menuitemcheckbox"]'));
        if (to === null) return;
        e.preventDefault();
        stops[to].focus();
      },
      true,
    );
  }

  // ---- 키 단축 ----
  function bindKeys() {
    document.addEventListener(
      "keydown",
      (e) => {
        const s = T.shortcut(e);
        if (!s || !$("ask").hidden) return; // 질문에 답하기 전에는 문서를 바꾸지 않는다
        const ids = visibleIds();
        let go = null;
        if (s.act === "next" || s.act === "prev") go = T.cycle(ids, model.active, s.act === "next" ? 1 : -1);
        else if (s.act === "nth") go = s.n === 9 ? ids.at(-1) : ids[s.n - 1];
        else {
          const b = $(s.act);
          e.preventDefault();
          if (!b.disabled) b.click();
          return;
        }
        e.preventDefault();
        if (go && go !== model.active) hooks.activate(go);
      },
      true,
    );
  }

  window.padFrame = {
    hideMenus,
    restoreRibbonFocus,
    // 이미 열린 문서를 다시 열라는 요청에 보이는 반응(R0746 나): 그 탭을 잠깐 밝힌다(알림 글은 숨은 탭에 쌓이므로 쓰지 않는다).
    flashTab(id) {
      const box = [...$("tabs").querySelectorAll(".tab")].find((t) => t.dataset.id === id);
      if (!box) return;
      box.classList.remove("ergo-flash");
      void box.offsetWidth; // 같은 탭에 다시 와도 처음부터 다시 밝힌다
      box.classList.add("ergo-flash");
      setTimeout(() => box.classList.remove("ergo-flash"), 1800);
    },
    // 한 번 부른다: 화면 연결. hooks = { activate(id), closeTab(id), changed() }.
    mount(h) {
      hooks = h;
      bindTabs();
      bindMenus();
      bindRibbon();
      bindKeys();
      new ResizeObserver(revealActive).observe(document.querySelector(".topbar")); // 창을 줄이면 탭 줄이 좁아져 뒤쪽 현재 탭이 밀려 나간다
      $("tabs").addEventListener(
        "wheel",
        (e) => {
          const box = $("tabs");
          if (e.deltaX || box.scrollWidth <= box.clientWidth) return;
          box.scrollLeft += e.deltaY; // 세로 휠을 가로로(크롬처럼)
          e.preventDefault();
        },
        { passive: false },
      );
      render();
    },
    // 저장된 상태를 적용한다(탭 모음 소속은 그 문서가 열릴 때 경로로 붙는다). 그 사이 열린 탭이 있으면 옮겨 담는다.
    load(text) {
      const state = T.parse(text);
      const old = model.tabs.map((t) => ({ ...t }));
      const act = model.active;
      saved = state;
      model = T.create(state);
      for (const t of old) model.upsert(t);
      model.activate(act);
      lastKey = JSON.stringify(snapshot());
      lastSig = "";
      render();
    },
    restoreList: () => ({ tabs: saved.tabs, active: saved.active }),
    // 문서 하나가 지금 화면의 문서다(info) / 문서가 없다(null). 탭 이름·저장 안 함 표시를 맞춘다.
    track(info) {
      if (info) model.upsert(info);
      model.activate(info ? info.id : null);
      render();
      notify();
    },
    // 탭을 없앤다. 현재 탭이었다면 다음에 볼 탭 id.
    untrack(id) {
      const next = model.remove(id);
      render();
      notify();
      return next;
    },
    has: (id) => !!model.tab(id),
    // 지금 탭이 아닌 문서의 저장 안 함 표시만 바꾼다(떠난 판이 뒤에서 자동 저장된 뒤 — 보드 1단계 결함 찾기 1회차 1).
    setDirty(id, dirty) {
      const t = model.tab(id);
      if (!t || !!t.dirty === dirty) return;
      t.dirty = dirty;
      render();
      notify();
    },
    ids: () => model.tabs.map((t) => t.id),
    // 열린 탭 목록(판 화면의 프로젝트 탭이 읽는다 — 보드 1단계): [{id, path, title, dirty, active}]
    list: () => model.tabs.map((t) => ({ id: t.id, path: t.path ?? null, title: t.title ?? "", dirty: !!t.dirty, active: t.id === model.active })),
    snapshot,
  };
})();
