// 폰 판 화면(보드 설계서 3.2 `phone_list.js`·7.1 6단계·16절): 판을 카드 목록(읽는 순서, 위에서 아래 한 줄)으로 보이기만 한다.
// 옮기기·크기·지우기·넣기·라이브러리·내보내기·편집 손잡이가 없고, 편집 op 를 보내지 않는다(app.js 도 폰 판은 `rust()` 에서 막는다 — 두 겹).
// 영역 행(row.el)은 판 화면(board.js)과 같이 app.js(makeRow·applyView)가 그리고, 이 파일은 그 요소를 카드 몸에 붙인다 — 계산·표·글·셀렉터 카드의 모습은 데스크톱과 같은 조각을 다시 쓴다.
// board.js 와 같은 겉(mount·update·unmount·painted·selBoard…)을 내서 app.js 가 폰이면 이쪽으로 갈아 끼운다(boardUI 가 둘 중 하나로 이어짐).
// 순수 논리 listOf(카드 차례·묶음 이름)는 DOM 을 모르고 node 시험(tests/board_phone.test.js)이 읽는다.
(function (root) {
  const TAG = { handbook: "k", parts: "p", selector: "s", memo: "n", calc: "c", table: "t", sheet: "h" }; // board.js 와 같은 색 갈래(.bd-tag.k 등)
  const LOOSE = "__loose"; // 카드 밖 영역 상자(파일에 없는 화면 전용 틀 — board.js 와 같은 이름)
  const PASS = "summary, .pl-sheet"; // 읽기만 하는 조작(펼침·가로세로 스크롤)이라 초점 막이에서 뺀다
  const SHEET_ROWS = 200, SHEET_COLS = 26; // 읽기 표 상한: 값이 있는 범위가 이보다 크면 왼쪽 위부터 이만큼만 그리고 그렇다고 알린다 [권장 결재 2026-12-13]
  const BLOCKED = ["click", "dblclick", "pointerdown", "mousedown", "mouseup", "touchstart", "keydown", "keyup", "keypress", "beforeinput", "input", "compositionstart", "compositionend", "contextmenu", "dragstart", "drop"];

  /** 카드 목록: 읽는 순서(order = Rust card_order; 없으면 readingOrder 로 판의 자리대로)의 카드를 한 줄로, 그 카드가 든 묶음 틀(가장 작은 것)이 바뀌는 자리에 묶음 이름 줄을 끼운다.
   *  order 가 있으면 거기 없는 카드(제목·영역 없는 빈 카드)는 뺀다 — 내보내기·번호와 같은 목록. 반환 [{ type: "group", id, label } | { type: "card", card }] */
  function listOf(model, order, readingOrder) {
    if (!model) return [];
    const byId = new Map(model.cards.map((c) => [c.id, c]));
    const cards = Array.isArray(order) && order.length
      ? order.map((id) => byId.get(id)).filter(Boolean)
      : readingOrder(model.cards.filter((c) => c.regions.length || c.title));
    const area = (g) => g.width * g.height;
    const groupOf = (c) => {
      const cx = c.x + c.width / 2, cy = c.y + c.height / 2;
      let best = null;
      for (const g of model.groups) if (cx >= g.x && cx <= g.x + g.width && cy >= g.y && cy <= g.y + g.height && (!best || area(g) < area(best))) best = g;
      return best;
    };
    const out = [];
    let last = null;
    for (const card of cards) {
      const g = groupOf(card);
      if (g && g.id !== last) out.push({ type: "group", id: g.id, label: g.label || "묶음" });
      last = g ? g.id : null;
      out.push({ type: "card", card });
    }
    return out;
  }

  function create(ctx) {
    const { document, host } = ctx;
    const M = root.padBoardModel, F = root.padBoardFilters, C = root.padBoardCards, K = root.padBoardCalc;
    const el = (tag, cls, text) => {
      const e = document.createElement(tag);
      if (cls) e.className = cls;
      if (text !== undefined) e.textContent = text;
      return e;
    };
    let doc = null, model = null, raw = null, order = [];
    const cardEls = new Map(); // 카드 id → 요소
    const hiddenOf = new Map(); // 편람 카드 id → { hidden: 표 번호 → 숨긴 줄 수, pin }(selBoard 가 채운다)
    const foldOf = new Map(); // 카드 id → 이 폰에서 누른 접힘(화면 상태 — 저장 안 함, 파일의 근거 접힘은 처음 값)
    const parts = new Map(); // 부품 영역 id → { key, wb, error, busy } 작업대 응답(화면 전용 — 팩이 이 폰에 있을 때만 받는다)
    let scrollRaf = 0, settle = 0; // settle: 다시 읽은 뒤 자리 맞추기 차례표(손으로 움직이면 올려서 그만둔다)
    // 맨 위에 걸쳐 보이는 카드와 그 위쪽 어긋남 — 다시 읽을 때 같은 카드를 같은 자리에 둔다
    function anchorNow() {
      const top = list.getBoundingClientRect().top;
      for (const [id, c] of cardEls) {
        if (id.startsWith("g:") || !c.isConnected) continue;
        const r = c.getBoundingClientRect();
        if (r.bottom > top + 1) return { id, off: r.top - top };
      }
      return null;
    }

    // ---- 틀 ----
    const top = el("div", "pl-top");
    const mode = el("span", "pl-mode", "보기만");
    mode.title = "폰에서는 판을 보기만 합니다 — 고치기는 PC 의 에르고디자이너에서";
    const count = el("span", "pl-count");
    top.append(mode, count);
    const list = el("div", "pl-list");
    list.setAttribute("role", "region"); // 목록 역할(list)은 쓰지 않는다 — 안에 묶음 제목(h2)·빈 안내(p)가 섞여 listitem 만 있어야 한다는 규칙에 어긋남(결함 찾기 7)
    list.setAttribute("aria-label", "판의 카드");
    list.tabIndex = -1;
    const empty = el("p", "pl-empty", "이 판에는 카드가 없습니다");
    list.append(empty);
    list.addEventListener("scroll", () => {
      if (scrollRaf) return;
      scrollRaf = requestAnimationFrame(() => { scrollRaf = 0; ctx.onView?.(); }); // 보이는 행만 그린다(virtual.sync) — 판이 움직일 때와 같은 길
    }, { passive: true });
    for (const ev of ["wheel", "touchstart", "pointerdown"]) list.addEventListener(ev, () => { settle += 1; }, { passive: true });
    if (root.ResizeObserver) new root.ResizeObserver(() => { if (doc) ctx.onView?.(); }).observe(list);

    // 읽기 전용 막이(둘째 겹): 영역 행의 위임 처리기는 host 에 걸려 있으니 그 앞(capture)에서 카드 몸 안 입력·눌림을 끊는다. 접힘 단추·네이티브 펼침(summary)은 막지 않는다.
    // 브라우저 기본 동작(스크롤·글 고르기·details 펼침)은 막지 않는다 — 전파만 끊는다.
    const guard = (e) => {
      const t = e.target;
      if (!doc || !t?.closest || !t.closest(".pl-body") || t.closest(".pl-fold")) return;
      e.stopPropagation();
    };
    for (const type of BLOCKED) host.addEventListener(type, guard, true);
    host.addEventListener("focusin", (e) => {
      const t = e.target;
      if (!doc || !t?.closest || !t.closest(".pl-body") || t.closest(PASS)) return; // 네이티브 펼침(summary)·시트 표 스크롤 상자는 초점을 받아야 키보드로 펼치고 넘긴다
      e.stopPropagation(); // 영역 행이 '정적 글 → 편집 칸' 으로 바꾸지 못하게(app.js focusin)
      t.blur?.(); // 영역 행·입력칸이 초점을 쥐지 않게 — 화면 자판이 뜨지 않고, 초점이 있어야 걸리는 단축키(Enter 로 작업대 열기)도 안 걸린다
    }, true);

    // 읽기 전용 다듬기(결함 찾기 7): 눌러도 못 고치게 pointer-events 로 막는 대신 글 상자(.ProseMirror)는 contenteditable=false, 수식 보기(.mathview)는 '고치기' 단추 역할·초점 자리를 뺀다
    // → 길게 눌러 글 고르기·복사는 되고 화면 자판은 안 뜬다. 앱이 행을 다시 그리면(속성·자식이 바뀌면) 한 프레임 뒤 다시 다듬는다.
    function sweep() {
      for (const n of list.querySelectorAll('.pl-body [contenteditable]:not([contenteditable="false"])')) n.setAttribute("contenteditable", "false");
      // 영역 행(.region)은 앱이 초점을 줄 수 있게(tabindex) 둔 것인데, 눌러서 초점이 들어오면 아래 focusin 막이가 곧바로 떼어 놓아 글 고르기(길게·두 번 눌러 고르기)까지 취소된다 — 읽기 전용에서는 초점 자리 자체를 뺀다
      for (const n of list.querySelectorAll(".pl-body .region[tabindex]")) n.removeAttribute("tabindex");
      for (const n of list.querySelectorAll('.pl-body [role="textbox"]')) { n.removeAttribute("role"); n.removeAttribute("aria-multiline"); }
      for (const n of list.querySelectorAll(".pl-body :is(.mathview, .reaction-name)")) for (const a of ["role", "tabindex", "aria-label"]) if (n.hasAttribute(a)) n.removeAttribute(a);
      // 인용 카드의 '활용' 한 줄은 입력 칸이라 숨기므로(CSS) 저장된 글을 옆에 글로 보인다(결함 찾기 1 과 같은 까닭)
      for (const inp of list.querySelectorAll(".pl-body .cite-use input")) {
        let v = inp.parentElement.querySelector(".pl-use");
        if (!v) { v = el("span", "pl-use"); inp.parentElement.append(v); }
        const t = inp.value.trim() || "(적지 않음)";
        if (v.textContent !== t) v.textContent = t;
      }
    }
    let sweepRaf = 0;
    if (root.MutationObserver) new root.MutationObserver(() => {
      if (!doc || sweepRaf) return;
      sweepRaf = requestAnimationFrame(() => { sweepRaf = 0; if (doc) sweep(); });
    }).observe(list, { subtree: true, childList: true, attributes: true, attributeFilter: ["contenteditable", "tabindex", "role", "aria-label"] });

    // ---- 카드 ----
    const rowOf = (regionId) => doc?.rows.get(regionId) ?? null;
    const cardOf = (id) => model?.cards.find((c) => c.id === id) || null;
    const toolOfCard = (card) => rowOf(card.regions[0])?.view?.selector?.tool_id ?? null;
    const headTitle = (card) => {
      if (card.title) return card.title;
      const tool = toolOfCard(card);
      return (tool && ctx.toolTitle?.(tool)) || M.titleOf(card);
    };
    const chosenModel = (card) => {
      const sel = rowOf(card.regions[0])?.view?.selector;
      return (sel?.selection && typeof sel.selection === "object" && sel.selection.model) || rowOf(card.regions[0])?.result?.selector?.report?.model || null;
    };
    const foldedNow = (card) => (foldOf.has(card.id) ? foldOf.get(card.id) : F.folded(card.view, card.kind)); // 근거 접힘이 있는 종류: 접힘 = 결론만
    const closedNow = (card) => !F.hasFold(card.kind) && foldOf.get(card.id) === true; // 접힘이 없는 종류(계산·메모…): 누르면 몸 전체를 접는다

    function makeCard(id) {
      const card = el("section", "pl-card");
      card.dataset.card = id;
      card.setAttribute("role", "group");
      const head = el("h3", "pl-head");
      const fold = el("button", "pl-fold");
      fold.type = "button";
      const tag = el("span", "bd-tag");
      const title = el("span", "pl-title");
      const info = el("span", "pl-info");
      const chev = el("span", "pl-chev");
      chev.setAttribute("aria-hidden", "true");
      fold.append(tag, title, info, chev);
      fold.addEventListener("click", () => {
        const c = cardOf(id);
        if (!c) return;
        foldOf.set(id, F.hasFold(c.kind) ? !foldedNow(c) : !closedNow(c));
        render();
        ctx.onView?.();
      });
      head.append(fold);
      const body = el("div", "pl-body bd-body"); // bd-body: 판 화면의 '카드 안 영역 행' 규칙(폭 풀기·좁은 카드 줄바꿈·접힘)을 그대로 쓴다
      card.append(head, body);
      Object.assign(card, { _fold: fold, _tag: tag, _title: title, _info: info, _chev: chev, _body: body, _panel: null, _inputs: null, _mark: null });
      return card;
    }
    function attach(cEl, regionIds) {
      const want = [];
      for (const x of [cEl._inputs, cEl._mark, cEl._panel]) if (x) want.push(x);
      for (const id of regionIds) { const row = rowOf(id); if (row) { const x = cEl._loose?.get(id); if (x) want.push(x); want.push(cEl._sheets?.get(id) ?? row.el); } } // 시트 영역 자리에는 읽기 표, 나머지 영역은 그대로(결함 찾기 2회차)
      const keep = new Set(want);
      for (const child of [...cEl._body.children]) if (!keep.has(child)) child.remove();
      want.forEach((n, i) => { if (cEl._body.children[i] !== n) cEl._body.insertBefore(n, cEl._body.children[i] || null); });
      cEl.classList.toggle("bd-nobody", want.length === 0);
    }
    // 머리 한 줄 옆 요약: 편람 = 한 구간·숨긴 줄 수, 선정기 = 고른 형번(사람이 고른 것은 '고른 것', 엔진이 앞세운 것은 '추천'), 표 = 숨긴 줄 수
    function infoOf(card, cEl) {
      if (card.kind === "handbook") {
        const hb = hiddenOf.get(card.id);
        const h = [...(hb?.hidden.values() ?? [])].reduce((a, b) => a + b, 0);
        return [hb?.pin ? "한 구간" : "", h ? `${h}줄 숨김` : ""].filter(Boolean).join(" · ");
      }
      if (card.kind === "selector") {
        const m = chosenModel(card);
        const own = rowOf(card.regions[0])?.view?.selector?.selection?.model;
        return m ? `${own ? "고른 것" : "추천"} ${m}` : "";
      }
      if (card.kind === "table" && cEl._tv?.hidden) return `${cEl._tv.hidden}줄 숨김`;
      return "";
    }
    function paintHead(card, cEl) {
      const folded = F.hasFold(card.kind) ? foldedNow(card) : closedNow(card);
      cEl.classList.toggle("bd-folded", F.hasFold(card.kind) && foldedNow(card));
      cEl.classList.toggle("pl-closed", closedNow(card));
      cEl.classList.toggle("bd-nosteps", card.kind === "calc" && !!K?.stepsFolded?.(card.view));
      cEl.dataset.kind = card.kind;
      cEl._tag.className = `bd-tag ${TAG[card.kind] || ""}`;
      cEl._tag.textContent = M.KIND_LABEL[card.kind] || "카드";
      const name = headTitle(card);
      cEl._title.textContent = name;
      cEl._info.textContent = infoOf(card, cEl);
      const canFold = card.id === LOOSE ? false : true;
      cEl._fold.disabled = !canFold;
      cEl._fold.setAttribute("aria-expanded", String(!folded));
      cEl._fold.removeAttribute("aria-label"); // 이름은 머리 글(종류·제목·요약)에서 — aria-label 이 그것을 덮지 않게. 펼침 상태는 aria-expanded 가 읽힌다(결함 찾기 7)
      cEl._fold.title = `${F.hasFold(card.kind) ? "근거" : "내용"} ${folded ? "펼치기" : "접기"}`;
      cEl._chev.textContent = folded ? "▸" : "▾";
    }
    // 표 카드: 판의 줄·열 거르기(view)를 따라 숨긴 줄·열을 가린다(칩 없음 — board.js hideCells 와 같은 규칙)
    function tableOf(card) {
      const spec = rowOf(card.regions[0])?.view?.kind === "table" ? rowOf(card.regions[0]).view.spec : null;
      if (!spec || !Array.isArray(spec.columns) || !Array.isArray(spec.cells)) return null;
      return { columns: spec.columns.map((c) => String(c?.name ?? "")), rows: spec.cells };
    }
    function hideCells(cEl) {
      const tv = cEl._tv;
      if (!tv) return;
      const rows = new Set(tv.rows), cols = new Set(tv.cols);
      const set = (e, off) => { if (off !== (e.style.display === "none")) e.style.display = off ? "none" : ""; };
      for (const c of cEl._body.querySelectorAll(".pad-table th[data-col], .pad-table td[data-col]")) {
        const r = Number(c.dataset.row);
        set(c, !cols.has(Number(c.dataset.col)));
        if (r >= 2 && c.parentElement) set(c.parentElement, !rows.has(r - 2));
      }
    }
    function paintTable(card, cEl) {
      const t = tableOf(card);
      cEl._tv = t ? F.tableView(card.view, 0, t) : null;
      if (cEl._tv && !cEl._obs && root.MutationObserver) { // 표 영역이 다시 그려지면 숨김을 다시 건다(style 만 바꾸므로 되먹임 없음)
        cEl._obs = new root.MutationObserver(() => hideCells(cEl));
        cEl._obs.observe(cEl._body, { childList: true, subtree: true });
      }
      hideCells(cEl);
    }
    // ---- 저장된 입력(선정기·편람·부품 카드, 결함 찾기 1) ----
    // 입력 칸·고르는 칸은 읽기 전용이라 숨기므로, 영역에 저장된 입력(selector.inputs: {pin, text})을 한 줄 글로 보인다 — 팩이 없어도(이름표·선택지 라벨은 도구 정의가 있을 때만, 없으면 핀 이름과 저장 글 그대로).
    // 저장 글은 패드 식 글이라 글 리터럴의 따옴표는 벗기고, 선택지(tool.inputs[].options)가 있으면 그 라벨로 바꾼다. 엔진을 부르지 않고 다시 계산하지 않는다.
    const unquote = (t) => { const x = String(t ?? "").trim(); if (!/^".*"$/.test(x)) return x; try { return JSON.parse(x); } catch { return x.slice(1, -1); } };
    function inputsText(ids) {
      const parts = [];
      for (const id of ids) {
        const sel = rowOf(id)?.view?.selector;
        if (!sel || !Array.isArray(sel.inputs)) continue;
        const tool = ctx.tool?.(sel.tool_id) ?? null;
        for (const i of sel.inputs) {
          if (!i || typeof i.pin !== "string" || i.text == null || String(i.text).trim() === "") continue;
          const def = Array.isArray(tool?.inputs) ? tool.inputs.find((d) => d?.key === i.pin) : null;
          const raw = unquote(i.text), opt = Array.isArray(def?.options) ? def.options.find((o) => String(o?.value) === raw) : null;
          parts.push(`${def?.label || i.pin} ${opt?.label ?? raw}`);
        }
      }
      return parts.join(" · ");
    }
    // 엔진이 이 영역을 계산한 적이 없는가(팩 없음·신뢰 안 함·지원 안 함·오류): 결과에 엔진에 보낸 입력(selector.inputs)이 없다. 폰은 이 경우 카드마다 '가져오세요' 를 띄우지 않고 짧은 표시만 한다(결함 찾기 8).
    const noEngineRow = (r) => !!r?.result && !r.result.selector?.inputs;
    const noEngine = (card) => ["handbook", "parts", "selector"].includes(card.kind) && card.regions.some((id) => noEngineRow(rowOf(id)));
    function paintExtras(card, cEl) {
      const text = card.id !== LOOSE && ["handbook", "parts", "selector"].includes(card.kind) ? inputsText(card.regions) : "";
      if (text) {
        if (!cEl._inputs) { cEl._inputs = el("p", "pl-inputs"); cEl._inputs.append(el("span", "pl-inputs-k", "입력"), el("span", "pl-inputs-v")); }
        cEl._inputs.lastChild.textContent = text;
      } else cEl._inputs = null;
      const off = card.id !== LOOSE && noEngine(card);
      cEl.classList.toggle("pl-noengine", off);
      if (off) { if (!cEl._mark) cEl._mark = el("p", "pl-mark", "엔진 없음 — 저장된 값"); } else cEl._mark = null;
      // 카드 밖 영역(LOOSE)은 카드 종류가 없어 영역마다 같은 글을 그 영역 앞에 붙인다(입력 칸은 CSS 가 숨기므로 대체 글이 없으면 빈칸이 된다, 결함 찾기 2회차)
      if (card.id !== LOOSE) { cEl._loose = null; return; }
      const prev = cEl._loose, next = new Map();
      for (const id of card.regions) {
        const row = rowOf(id);
        if (row?.view?.kind !== "selector") continue;
        const t = inputsText([id]), eo = noEngineRow(row);
        if (eo) row.el.dataset.plNoengine = "1"; else delete row.el.dataset.plNoengine; // class 는 앱이 영역을 다시 그릴 때 덮어쓰므로 data 속성으로
        if (!t && !eo) continue;
        const w = prev?.get(id) ?? el("div", "pl-loose");
        w.replaceChildren();
        if (t) { const q = el("p", "pl-inputs"); q.append(el("span", "pl-inputs-k", "입력"), el("span", "pl-inputs-v", t)); w.append(q); }
        if (eo) w.append(el("p", "pl-mark", "엔진 없음 — 저장된 값"));
        next.set(id, w);
      }
      cEl._loose = next;
    }
    // 시트 카드(결함 찾기 2): 캔버스 격자는 휠·끌기·키로만 넘어가 폰에서 처음 범위 밖 칸을 못 본다 → 읽기 전용 HTML 표. 값이 있는 범위만(상한 200행×26열), 넘치면 이 상자 안에서 스크롤한다.
    function sheetPanel(row) {
      const S = root.padSheet;
      if (!S || !row) return null;
      const spec = row.view.spec || {}, result = row.result?.sheet;
      const used = Object.entries(spec.cells || {}).filter(([, v]) => v !== "").map(([a]) => S.parseAddress(a)).filter(Boolean);
      const box = el("div", "pl-sheet");
      if (!used.length) { box.append(el("p", "pl-sheet-note", "빈 시트")); return box; }
      const b = used.reduce((m, q) => ({ r0: Math.min(m.r0, q.r), r1: Math.max(m.r1, q.r), c0: Math.min(m.c0, q.c), c1: Math.max(m.c1, q.c) }), { r0: Infinity, r1: -1, c0: Infinity, c1: -1 });
      const r1 = Math.min(b.r1, b.r0 + SHEET_ROWS - 1), c1 = Math.min(b.c1, b.c0 + SHEET_COLS - 1);
      // 숨긴 행·열(spec.rows["3"]=0·spec.cols["B"]=0, 데스크톱 격자와 같은 키)은 그리지 않는다
      const zero = (o, f) => new Set(Object.entries(o || {}).filter(([, v]) => v === 0).map(([k]) => f(k)));
      const hideR = zero(spec.rows, (k) => Number(k) - 1), hideC = zero(spec.cols, (k) => S.parseAddress(`${k}1`)?.c);
      const table = el("table", "pl-sheet-t"), head = el("thead"), body = el("tbody"), hr = el("tr");
      hr.append(el("th"));
      for (let c = b.c0; c <= c1; c++) { if (hideC.has(c)) continue; const th = el("th", "", S.column(c)); th.scope = "col"; hr.append(th); }
      head.append(hr);
      for (let r = b.r0; r <= r1; r++) {
        if (hideR.has(r)) continue;
        const tr = el("tr"), th = el("th", "", String(r + 1)); th.scope = "row"; tr.append(th);
        for (let c = b.c0; c <= c1; c++) {
          if (hideC.has(c)) continue;
          const d = S.display(spec, result, S.address({ r, c })), td = el("td", d.error ? "sheet-error" : "", d.text);
          if (d.error) td.append(el("small", "pl-sheet-err", String(d.error))); // title 은 터치에서 안 보여 칸 아래 작은 글로
          tr.append(td);
        }
        body.append(tr);
      }
      table.append(head, body);
      table.setAttribute("aria-label", `시트 ${S.address({ r: b.r0, c: b.c0 })}:${S.address({ r: b.r1, c: b.c1 })}`);
      box.tabIndex = 0; box.setAttribute("role", "region"); box.setAttribute("aria-label", "시트 표(가로·세로로 넘겨 봅니다)");
      box.append(table);
      const wrap = el("div", "pl-sheet-wrap");
      wrap.append(box);
      if (r1 < b.r1 || c1 < b.c1) wrap.append(el("p", "pl-sheet-note", `값이 있는 범위 ${S.address({ r: b.r0, c: b.c0 })}:${S.address({ r: b.r1, c: b.c1 })} 중 ${S.address({ r: b.r0, c: b.c0 })}:${S.address({ r: r1, c: c1 })} 만 보입니다`));
      return wrap;
    }

    // 카드 안 시트 영역마다 읽기 표를 만든다 — 시트의 캔버스 행은 attach 가 표로 갈음하고(그 자리에 표) 다른 영역은 그대로 붙는다
    function paintSheets(card, cEl) {
      const next = new Map();
      for (const id of card.regions) { const row = rowOf(id); if (row?.view?.kind === "sheet") { const w = sheetPanel(row); if (w) next.set(id, w); } }
      cEl._sheets = next.size ? next : null;
    }

    // 부품 카드: 이 폰에 팩이 있으면 작업대 응답(selector_workbench)의 후보 표, 없으면(보통) 저장된 쓴 줄(★ 스냅숏)만 — 후보를 구하지 못했다는 한 줄이 같이 선다.
    // 후보를 못 받는 것이 정상이라 오류를 알림으로 올리지 않고(엔진의 원문은 버린다) 카드 안 한 줄로만 둔다. 편집 손잡이(별표·칩·작업대)는 막이·CSS 가 죽인다.
    function paintParts(card, cEl) {
      const id = card.regions[0], row = rowOf(id), sel = row?.view?.selector;
      if (!sel || !C) { cEl._panel = null; return; }
      const key = JSON.stringify([sel.tool_id, row.result?.selector?.inputs ?? null, sel.workbench ?? null]);
      let st = parts.get(id);
      if (!st) parts.set(id, (st = { key: null, want: null, wb: null, error: "", busy: false }));
      st.want = key;
      if (st.key !== key && !st.busy && row.result && !row.result.error) fetchParts(id, st);
      const used = Array.isArray(sel.used) ? sel.used : [];
      const spec = root.padWbState?.specOf(ctx.tool?.(sel.tool_id) ?? null) ?? null;
      const none = () => null;
      const panel = C.partsPanel(document, { ...st, error: st.wb ? "" : "x" }, spec, card.view, used, new Set(),
        { facet: none, col: none, star: none, workbench: none, workbenchState: () => sel.workbench ?? null });
      if (!st.wb) { const dim = panel.querySelector(".bd-dim"); if (dim) dim.textContent = "후보를 구하지 못해 저장된 쓴 줄만 보입니다"; } // cards.js 가 앞말('후보를 구하지 못했습니다: ')을 붙이므로 같은 말이 겹치지 않게 한 문장으로 바꾼다(결함 찾기 8). 카드 위의 '엔진 없음' 표시와 짝
      if (cEl._panel?.isConnected) cEl._panel.replaceWith(panel);
      cEl._panel = panel;
    }
    function fetchParts(id, st) {
      const docId = doc.id, key = st.want;
      st.busy = true;
      const compare = C.compareOf(rowOf(id)?.view?.selector?.used);
      Promise.resolve(ctx.invoke?.("selector_workbench", { id: docId, region: id, compare }))
        .then((res) => { st.wb = res?.workbench ?? null; st.error = st.wb ? "" : "작업대 응답이 비었습니다"; }, (e) => { st.error = String(e?.message ?? e).replace(/^Error: /, ""); })
        .finally(() => {
          st.busy = false;
          st.key = key;
          if (doc?.id !== docId || parts.get(id) !== st) return;
          const card = model?.cards.find((c) => c.regions[0] === id), cEl = card && cardEls.get(card.id);
          if (cEl) { paintParts(card, cEl); paintExtras(card, cEl); attach(cEl, card.regions); }
        });
    }

    function render() {
      if (!doc || !model) return;
      const items = listOf(model, order, M.readingOrder);
      const looseIds = M.loose(model, [...doc.rows.keys()]);
      if (looseIds.length) items.push({ type: "card", card: { id: LOOSE, kind: "region", regions: looseIds, title: `카드 밖 영역 ${looseIds.length}개`, view: {} } });
      const live = new Set(), nodes = [];
      let cards = 0;
      for (const it of items) {
        if (it.type === "group") {
          let g = cardEls.get(`g:${it.id}`);
          if (!g) { g = el("h2", "pl-group"); cardEls.set(`g:${it.id}`, g); }
          g.textContent = it.label;
          live.add(`g:${it.id}`);
          nodes.push(g);
          continue;
        }
        const card = it.card;
        let cEl = cardEls.get(card.id);
        if (!cEl) { cEl = makeCard(card.id); cardEls.set(card.id, cEl); }
        live.add(card.id);
        cards += 1;
        if (card.kind === "parts" && card.id !== LOOSE) paintParts(card, cEl);
        else if (card.kind === "table" && card.id !== LOOSE) { cEl._panel = null; paintTable(card, cEl); }
        else cEl._panel = null;
        paintSheets(card, cEl);
        paintExtras(card, cEl);
        attach(cEl, card.regions);
        paintHead(card, cEl);
        cEl.setAttribute("aria-label", `${M.KIND_LABEL[card.kind] || "카드"} 카드 ${headTitle(card)}`);
        nodes.push(cEl);
      }
      for (const [id, n] of cardEls) if (!live.has(id)) { n._obs?.disconnect?.(); n.remove(); cardEls.delete(id); foldOf.delete(id); parts.delete(id); }
      nodes.forEach((n, i) => { if (list.children[i] !== n) list.insertBefore(n, list.children[i] || null); });
      empty.hidden = cards > 0;
      if (empty.hidden === false && list.firstChild !== empty) list.prepend(empty);
      count.textContent = cards ? `카드 ${cards}장` : "";
    }

    // 편람 카드의 표 거르기(app.js paintSel → selectorview 의 opts.board): 판의 view 를 읽기만 한다 — 칩·한 구간 고르기 단추는 주지 않는다(chips·onPin 없음).
    function selBoard(row) {
      const id = row?.view?.id;
      if (!doc || !model || !id || (row.docId && row.docId !== doc.id)) return null;
      const card = cardOf(model.owner.get(id));
      if (!card || card.kind !== "handbook") return null;
      const hid = { hidden: new Map(), pin: false };
      hiddenOf.set(card.id, hid);
      return {
        table(n, t, used, tables) {
          const tv = F.tableView(card.view, n, t, used, tables);
          hid.hidden.set(n, tv.hidden);
          if (tv.pin === "here") hid.pin = true;
          if (tv.pin === "other" && !tv.rows.length) return { hide: true };
          return { rows: new Set(tv.rows), cols: tv.cols, chips: null, pinAt: tv.pin === "here" ? F.pinIndex(card.view, n, t) : -1 };
        },
      };
    }
    // 영역을 다시 그린 뒤(app.js paintSel·setResult): 머리 요약·표 숨김을 맞춘다
    function painted(row) {
      const cardId = model?.owner.get(row?.view?.id);
      const card = cardId && cardOf(cardId), cEl = cardId && cardEls.get(cardId);
      if (!card || !cEl) return;
      if (card.kind === "table") paintTable(card, cEl);
      if (card.kind === "parts") paintParts(card, cEl);
      paintSheets(card, cEl);
      paintExtras(card, cEl);
      attach(cEl, card.regions);
      paintHead(card, cEl);
    }

    // ---- 문서 연결(app.js 가 부른다) ----
    function mount(d, board, readingOrder) {
      // 같은 판을 다시 읽은 것이면(바깥 변경 반영 — 앱이 판을 새로 그려 다시 붙인다) 보던 자리와 카드별 접힘을 잇는다(결함 찾기 5). 다른 판이면 처음부터.
      const same = !!doc && doc.id === d.id, keepFold = same ? new Map(foldOf) : null, keepTop = same ? list.scrollTop : 0, anchor = same ? anchorNow() : null;
      unmount();
      doc = d;
      raw = board;
      model = M.read(board);
      order = Array.isArray(readingOrder) ? readingOrder : [];
      if (keepFold) for (const [k, v] of keepFold) foldOf.set(k, v);
      host.classList.add("pl-on");
      host.setAttribute("aria-label", "판(보기만)");
      host.replaceChildren(top, list);
      render();
      for (const c of model?.cards ?? []) if (c.kind === "handbook") for (const r of c.regions) ctx.repaint?.(r); // 판을 붙이기 전에 그린 편람 행은 거르기 없이 그려졌다
      list.scrollTop = keepTop;
      if (keepTop) { // 보이는 행이 자리를 채우며 위쪽 높이가 바뀌므로, 맨 위에 보이던 카드를 기준으로 몇 번 다시 맞춘다(손으로 움직이기 시작하면 그만둔다)
        const mine = ++settle;
        const back = () => {
          if (doc !== d || settle !== mine) return;
          const c = anchor && cardEls.get(anchor.id);
          if (c) { const d2 = c.getBoundingClientRect().top - list.getBoundingClientRect().top - anchor.off; if (Math.abs(d2) > 1) list.scrollTop += d2; }
          else if (Math.abs(list.scrollTop - keepTop) > 1) list.scrollTop = keepTop;
        };
        ctx.onView?.();
        back();
        requestAnimationFrame(() => { back(); requestAnimationFrame(back); });
        for (const ms of [120, 300, 600]) setTimeout(back, ms);
      }
      sweep();
    }
    function update(board, readingOrder) {
      if (!doc) return;
      if (Array.isArray(readingOrder)) order = readingOrder;
      if (board !== undefined && board !== raw) {
        const before = new Map((model?.cards ?? []).map((c) => [c.id, c]));
        raw = board;
        model = M.read(board);
        for (const c of model.cards) {
          const old = before.get(c.id);
          if (c.kind === "handbook" && (!old || JSON.stringify(old.view) !== JSON.stringify(c.view) || old.regions.join() !== c.regions.join())) for (const r of c.regions) ctx.repaint?.(r);
        }
      }
      render();
    }
    function unmount() {
      if (!doc && !host.classList.contains("pl-on")) return;
      for (const n of cardEls.values()) { n._obs?.disconnect?.(); n._body?.replaceChildren(); } // 행 요소는 app.js 가 다시 쓴다
      cardEls.clear();
      hiddenOf.clear();
      foldOf.clear();
      parts.clear();
      list.replaceChildren(empty);
      host.classList.remove("pl-on");
      host.setAttribute("aria-label", "계산서 영역");
      doc = model = raw = null;
      order = [];
    }
    // 영역 id → 그 영역이 든 카드로(찾기·링크): 접힌 카드는 펴고 목록을 그 카드로 민다
    function reveal(regionId) {
      const id = model?.owner.get(regionId);
      const cEl = id && cardEls.get(id);
      if (!cEl) return null;
      if (F.hasFold(cardOf(id).kind) ? foldedNow(cardOf(id)) : closedNow(cardOf(id))) { foldOf.set(id, false); render(); }
      cEl.scrollIntoView({ block: "start" });
      ctx.onView?.();
      return id;
    }

    // 판 화면(board.js)과 같은 겉 — 편집이 없으니 모두 '할 것 없음'이다.
    const NO = () => false;
    return {
      get active() { return !!doc; },
      mount, update, unmount, selBoard, painted, reveal,
      flushPending: () => Promise.resolve(true),
      pending: NO,
      withView: (op) => op,
      routeInsert: (op) => op,
      spotFor: () => ({ x: 0, y: 0 }),
      moveLine: NO, stepsPress: NO, addLine: NO,
      addAt: () => Promise.resolve(false),
      worldAt: () => null,
      scale: () => 1,
      status() {},
      model: () => model,
      cards: () => [...(model?.cards ?? [])],
    };
  }

  const api = { create, listOf, TAG, LOOSE };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardPhone = api;
})(typeof window !== "undefined" ? window : globalThis);
