// 프로젝트 보드 1단계 왼쪽 라이브러리(보드 설계서 3.2·3.3): 편람·부품·선정기·메모를 찾고, 판에 끌어 놓거나 두 번 눌러(또는 Enter) 카드로 넣는다.
// 판 빈 곳을 두 번 누르면 그 자리에 찾기 상자가 뜬다(searchAt). 목록의 원본은 묶인 선정기 엔진의 도구 목록(selector_tools)이다:
//  편람 = 책 창의 카드 부(padWbBook.PARTS 중 고르는 입력이 `card` 인 도구)의 항목 · 부품 = 작업대 절이 pick 인 도구 · 선정기 = 그 밖의 도구(책 창 도구 빼고) · 메모 = 글 영역 하나.
// 3단계: 계산·표·시트 카드도 같은 목록에서 넣는다. 교재·옛 계산서 항목은 5단계(설계서 7.1). 넣기는 board.js 의 addAt(판 점) 하나로 간다.
(function (root) {
  const DRAG_PX = 5; // 끌기로 치는 거리(frame.js 와 같음)
  const POP_MAX = 30; // 찾기 상자에 보이는 항목 수 [AI 제안]
  const KIND_DOT = { handbook: "k", parts: "p", selector: "s", calc: "c", table: "t", sheet: "h", memo: "n" };
  const BASIC = [["calc", "계산"], ["table", "표"], ["sheet", "시트"], ["memo", "메모"]]; // 도구 없이 바로 넣는 카드(3단계: 계산·표·시트가 더해졌다)

  /** 도구 목록 → 라이브러리 항목 [{kind, tool?, pin?, entry?, title, group, maker?}] (순수 — node 시험이 부른다). 부품·선정기 항목은 도구의 maker 를 지닌다(표지·찾기). */
  function itemsOf(tools, book, wb) {
    const items = [];
    const bookTools = new Set((book?.PARTS ?? []).map((p) => p.tool));
    for (const part of book?.PARTS ?? []) {
      if (part.key !== "card") continue;
      const tool = tools.find((t) => t.id === part.tool);
      if (!tool) continue;
      for (const e of book.entriesOf(part, tool, null)) items.push({ kind: "handbook", tool: part.tool, pin: part.key, entry: e.value, title: e.title, group: part.title });
    }
    for (const tool of tools) {
      if (bookTools.has(tool.id)) continue;
      const spec = wb?.specOf?.(tool);
      const item = { kind: spec && wb.isPick(spec) ? "parts" : "selector", tool: tool.id, title: tool.title || tool.id, group: "" };
      if (tool.maker) item.maker = String(tool.maker);
      items.push(item);
    }
    for (const [kind, title] of BASIC) items.push({ kind, title, group: "" });
    return items;
  }
  const norm = (s) => String(s ?? "").toLowerCase().replace(/\s+/g, "");
  /** 찾기: 제목·묶음·도구 id·제조사에 낱말이 모두 든 항목 */
  function search(items, query, kind = null) {
    const words = String(query ?? "").trim().split(/\s+/).filter(Boolean).map(norm);
    return items.filter((it) => (!kind || it.kind === kind) && words.every((w) => norm(`${it.title} ${it.group} ${it.tool ?? ""} ${it.maker ?? ""} ${makerName(it.maker)}`).includes(w)));
  }
  /** 제조사 표지 글과 표지를 뺀 이름(제목이 이미 제조사로 시작하면 그 머리를 뗀다 — 'IKO LM 가이드 선정기' → [IKO] LM 가이드 선정기). 작업대 상태 모듈이 없으면 원래 꼴. */
  const makerName = (m) => (root.padWbState?.makerName ? root.padWbState.makerName(m) : String(m ?? ""));
  const labelOf = (it) => (it.maker && root.padWbState?.titleParts ? root.padWbState.titleParts(it.title, it.maker) : { title: it.title, maker: it.maker ? makerName(it.maker) : "" });

  function create(ctx) {
    const { document } = ctx;
    const GROUPS = [["handbook", "편람"], ["parts", "부품"], ["selector", "선정기"], ...BASIC];
    let items = [];
    let box = null, input = null, list = null, kindFilter = null;
    let pop = null;
    const el = (tag, cls, text) => {
      const e = document.createElement(tag);
      if (cls) e.className = cls;
      if (text !== undefined) e.textContent = text;
      return e;
    };
    const refreshItems = () => { items = itemsOf(ctx.tools(), root.padWbBook, root.padWbState); };

    function itemEl(it) {
      const b = el("button", "bd-item");
      b.type = "button";
      const dot = el("i", `bd-dot ${KIND_DOT[it.kind]}`);
      dot.setAttribute("aria-hidden", "true");
      const name = labelOf(it);
      b.append(dot);
      if (name.maker) b.append(el("span", "bd-maker", name.maker)); // 같은 이름 도구(THK·IKO 'LM 가이드 선정기')를 가르는 작은 표지
      b.append(el("span", "bd-iname", name.title));
      if (it.group) b.append(el("span", "bd-igroup", it.group));
      b.title = `${name.maker ? `${name.maker} ` : ""}${name.title}${it.group ? ` — ${it.group}` : ""} (${ctx.hintOf?.(it) ?? "끌어 놓거나 두 번 눌러 판에 넣기"})`;
      b._item = it;
      return b;
    }
    function paint() {
      if (!list) return;
      const found = search(items, input.value, kindFilter);
      const frag = document.createDocumentFragment();
      for (const [kind, label] of GROUPS) {
        if (kindFilter && kind !== kindFilter) continue;
        const mine = found.filter((it) => it.kind === kind);
        if (!mine.length) continue;
        const h = el("div", "bd-grp", `${label} ${mine.length}`);
        h.setAttribute("role", "heading");
        h.setAttribute("aria-level", "3");
        frag.append(h);
        for (const it of mine) frag.append(itemEl(it));
      }
      if (!frag.childNodes.length) frag.append(el("p", "bd-none", items.length > BASIC.length ? "찾은 것이 없습니다" : "선정기 팩이 없어 계산·표·시트·메모만 넣을 수 있습니다"));
      list.replaceChildren(frag);
    }
    function mount(aside) {
      refreshItems();
      box = aside;
      input = el("input", "bd-search");
      input.type = "search";
      input.placeholder = "찾기 — 볼트, LM 가이드…";
      input.setAttribute("aria-label", "라이브러리 찾기");
      input.addEventListener("input", paint);
      const chips = el("div", "bd-kinds");
      chips.setAttribute("role", "group");
      chips.setAttribute("aria-label", "종류");
      const chipEls = [];
      for (const [kind, label] of [[null, "전체"], ...GROUPS]) {
        const c = el("button", "bd-kind", label);
        c.type = "button";
        c.setAttribute("aria-pressed", String(kind === kindFilter));
        c.addEventListener("click", () => { kindFilter = kind; for (const x of chipEls) x.setAttribute("aria-pressed", String(x === c)); paint(); });
        chipEls.push(c);
        chips.append(c);
      }
      list = el("div", "bd-list");
      list.setAttribute("aria-label", "넣을 것");
      wire(list);
      box.replaceChildren(input, chips, list);
      paint();
    }

    // 목록 항목 누르기: 두 번 누르기·Enter = 보이는 판 가운데 근처에 넣기, 끌기 = 놓은 자리에 넣기.
    function wire(container) {
      container.addEventListener("dblclick", (e) => {
        const b = e.target.closest?.(".bd-item");
        if (b) void ctx.add(b._item, null);
      });
      container.addEventListener("keydown", (e) => {
        if (root.isImeKeyEvent?.(e)) return; // 한글 조합 중 Enter 는 조합 확정(ime.js)
        const b = e.target.closest?.(".bd-item");
        if (b && e.key === "Enter") { e.preventDefault(); void ctx.add(b._item, null); }
      });
      container.addEventListener("pointerdown", (e) => {
        const b = e.target.closest?.(".bd-item");
        if (!b || e.button !== 0) return;
        const start = { x: e.clientX, y: e.clientY };
        let ghost = null;
        b.setPointerCapture?.(e.pointerId);
        const move = (m) => {
          if (!ghost && Math.hypot(m.clientX - start.x, m.clientY - start.y) < DRAG_PX) return;
          if (!ghost) {
            ghost = el("div", "bd-ghost", b._item.title);
            ghost.setAttribute("aria-hidden", "true");
            document.body.append(ghost);
            ctx.host.classList.remove("bd-libopen"); // 좁은 창: 겹쳐 뜬 라이브러리를 접어 판에 놓을 수 있게
          }
          ghost.style.transform = `translate(${m.clientX + 8}px, ${m.clientY + 8}px)`;
        };
        const up = (u) => {
          b.removeEventListener("pointermove", move);
          b.removeEventListener("pointerup", up);
          b.removeEventListener("pointercancel", up);
          if (!ghost) return;
          ghost.remove();
          if (u.type === "pointercancel") return;
          const at = ctx.worldAt(u.clientX, u.clientY);
          if (at) void ctx.add(b._item, at);
        };
        b.addEventListener("pointermove", move);
        b.addEventListener("pointerup", up);
        b.addEventListener("pointercancel", up);
      });
    }

    // 판 빈 곳 두 번 누르기 → 그 자리 찾기 상자(kind 를 주면 그 종류만 — 머리 줄 '＋ 편람' 등).
    function closePop() {
      const p = pop;
      pop = null; // 떼기 전에 비운다 — 찾기 칸에 포커스가 있으면 remove 가 focusout 을 곧바로 내고, 그 처리기가 다시 closePop 을 부른다(두 번 떼기 예외)
      p?.remove();
    }
    function openPop(at, screen, kind = null) {
      closePop();
      refreshItems();
      pop = el("div", "bd-pop");
      pop.setAttribute("role", "dialog");
      pop.setAttribute("aria-label", kind ? `${GROUPS.find((g) => g[0] === kind)[1]} 넣기` : "판에 넣기");
      const q = el("input", "bd-search");
      q.type = "search";
      q.placeholder = "넣을 것 찾기";
      q.setAttribute("aria-label", "넣을 것 찾기");
      const out = el("div", "bd-list");
      const paintPop = () => {
        const found = search(items, q.value, kind).slice(0, POP_MAX);
        out.replaceChildren(...(found.length ? found.map(itemEl) : [el("p", "bd-none", "찾은 것이 없습니다")]));
      };
      const pickAt = (it) => { closePop(); void ctx.add(it, at); };
      out.addEventListener("click", (e) => { const b = e.target.closest?.(".bd-item"); if (b) pickAt(b._item); });
      q.addEventListener("input", paintPop);
      pop.addEventListener("keydown", (e) => {
        if (root.isImeKeyEvent?.(e)) return; // 찾기 칸의 한글 조합 중 Enter·Esc 는 조합 몫(ime.js)
        if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closePop(); ctx.focusBoard?.(); }
        else if (e.key === "Enter" && e.target === q) { e.preventDefault(); const first = out.querySelector(".bd-item"); if (first) pickAt(first._item); }
        else if (e.key === "ArrowDown" && e.target === q) { e.preventDefault(); out.querySelector(".bd-item")?.focus(); }
      });
      pop.addEventListener("focusout", (e) => { if (pop && !pop.contains(e.relatedTarget)) closePop(); });
      pop.append(q, out);
      document.body.append(pop);
      // 화면 안에 들게 자리를 정한다(좁은 창은 가운데 위)
      const w = Math.min(320, document.documentElement.clientWidth - 16);
      const x = screen ? Math.min(Math.max(8, screen.x), document.documentElement.clientWidth - w - 8) : (document.documentElement.clientWidth - w) / 2;
      const y = screen ? Math.min(Math.max(8, screen.y), document.documentElement.clientHeight - 300) : 80;
      Object.assign(pop.style, { left: `${x}px`, top: `${Math.max(8, y)}px`, width: `${w}px` });
      paintPop();
      q.focus();
    }

    return {
      mount,
      refresh() { refreshItems(); paint(); },
      searchAt: (at, screen) => openPop(at, screen),
      open: (kind) => openPop(null, null, kind),
      close: closePop,
      items: () => items,
    };
  }

  const api = { create, itemsOf, search };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardLibrary = api;
})(typeof window !== "undefined" ? window : globalThis);
