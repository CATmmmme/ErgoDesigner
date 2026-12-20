// 작업대 입력 칸 한 개(R0716 ③-1): 부품 작업대의 검토 묶음과 계산·조회 작업대가 같은 칸을 쓴다 — 고를 수 있는 입력은 '기본 — …' 이 첫 보기인 선택 상자,
// 그 밖은 글 입력칸(수는 치다 쉬면 600 ms 뒤·Enter·칸을 떠날 때 확정, 수 글에 단위를 덧붙인다). 칸은 값을 쥐지 않는다 — 입력 핀 글을 onPin 으로 알리고, 화면이 다시 그릴 때 sync(글)로 맞춘다.
// 반복 칸 표(grids)는 문서 영역(app.js)과 작업대가 같이 쓰는 한 벌이다(R0752 2차).
// 고전 스크립트: window.padWbFields. 짝: parts_view.js·tool_view.js·app.js.
(function (root) {
  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  /**
   * 숫자만 친 글에 도구 단위를 붙인다("1500" → "1500 mm"). 식·이미 단위가 있는 글은 그대로.
   * 지수 표기(`2.1e5`, 문법 number 의 exp)도 맨 숫자다 — pad-core selector.rs 의 bare_number 가 그것도 단위 없는 숫자로 거절한다.
   * 작업대 칸·영역 카드 칸(app.js selPairs)이 이 함수 하나를 쓴다. 개수·무차원 핀은 unitSuffix 가 빈 글이라 그대로.
   */
  const unitText = (ctx, text, unit) => {
    const t = String(text).trim();
    return t && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(t) ? `${t}${ctx.helpers.unitSuffix(unit)}` : t;
  };
  /**
   * 입력 명세(selector_tools 의 inputs 항목) 한 개의 칸. 돌려주는 것: label(요소)·el(select|input)·sync(글).
   * onPin(글) — 핀 글이 정해졌다(빈 글 = 핀을 지우고 도구 기본값). 확정 안 된 글이 있으면 el.dataset.dirty = "1"(Ctrl+Z 를 칸에 맡기는 표지, panel.js textUndoOwned).
   */
  function make(document, ctx, input, { onPin }) {
    const key = input.key;
    const label = ce(document, "label", "wb-field");
    label.append(ce(document, "span", "wb-field-l", input.label || key));
    let el;
    if (Array.isArray(input.options) && input.options.length) {
      el = ce(document, "select", "wb-in");
      const first = input.options.find((o) => o.value === input.value) || input.options[0];
      el.append(Object.assign(ce(document, "option", "", `기본 — ${first.label ?? first.value}`), { value: "" }));
      const known = new Set([""]);
      for (const o of input.options) {
        const v = ctx.helpers.choiceText(o.value, input.unit);
        if (known.has(v)) continue;
        known.add(v);
        el.append(Object.assign(ce(document, "option", "", o.label ?? String(o.value)), { value: v }));
      }
      el.known = known;
      el.addEventListener("change", () => onPin(el.value));
    } else {
      el = ce(document, "input", "wb-in");
      el.type = "text";
      el.spellcheck = false;
      el.autocomplete = "off";
      el.placeholder = ctx.helpers.placeholder(input);
      let t = null;
      const commit = () => { clearTimeout(t); onPin(input.kind === "number" ? unitText(ctx, el.value, input.unit) : el.value); el.dataset.dirty = ""; };
      el.addEventListener("input", () => { el.dataset.dirty = "1"; clearTimeout(t); t = setTimeout(commit, 600); });
      el.addEventListener("keydown", (e) => { if (e.key === "Enter" && !root.isImeKeyEvent?.(e)) { e.preventDefault(); commit(); } });
      el.addEventListener("change", commit);
    }
    el.setAttribute("aria-label", `${input.label || key}${input.unit ? ` (${input.unit})` : ""}`);
    el.dataset.fk = `pin:${key}`;
    label.append(el);
    // 값·안내글에 이미 단위가 붙는 숫자 칸(unitText·placeholder)은 옆에 단위를 또 달지 않는다(R0737 polish).
    const unitInside = el.tagName === "INPUT" && input.kind === "number" && !!ctx.helpers.unitSuffix(input.unit);
    const unitEl = input.unit && !unitInside ? ce(document, "span", "wb-field-u", input.unit) : null;
    if (unitEl) label.append(unitEl);
    const sync = (text) => {
      if (document.activeElement === el || el.dataset.dirty === "1") return;
      if (el.tagName === "SELECT" && !el.known.has(text)) { el.append(Object.assign(ce(document, "option", "", text), { value: text })); el.known.add(text); }
      el.value = text;
    };
    return { label, el, sync, unitEl };
  }

  /**
   * 반복 칸 표(명세 `table`: {id, title, row, col}, 감사 2612 지적 2): 같은 id 칸들을 줄(row)×열(col) 격자 하나로 묶는다. 줄·열 차례는 명세에 처음 나온 차례.
   * 문서 영역·판 카드(app.js renderSelInputs)와 작업대(group → parts_view·tool_view)가 이 함수 하나를 쓴다(R0752 2차).
   * items: 칸 목록(쓰는 쪽 객체 그대로), get: {table(it), input(it) → 입력 요소, name(it) → 칸 이름(aria-label — 이름표는 열·행 머리가 대신한다), extra(it) → 칸 옆에 둘 노드들}.
   * 입력 요소는 표 칸으로 옮겨 붙고 it.cell = td 가 달린다(같은 요소라 확정·되돌리기·숫자 자판 길이 그대로).
   * 돌려주는 것: id → {box, order(줄 우선 items = Enter 다음 칸 차례), rows: [{name, tr, cells}], cols: [{name, th, cells}], err(표 아래 오류 글), sync(off)} — cells 는 {td, p: item|null}.
   * sync(off): off(it) 인 칸을 숨기고 보이는 칸이 없는 줄·열·표 자체를 숨긴다(show_when). 칸이 둘 미만인 표는 묶지 않는다(한 줄 칸 그대로).
   */
  function grids(document, items, get) {
    const groups = new Map();
    for (const it of items) {
      const t = get.table(it);
      if (t) (groups.get(t.id) ?? groups.set(t.id, []).get(t.id)).push(it);
    }
    const out = new Map();
    for (const [id, members] of groups) {
      if (members.length < 2) continue;
      const tb = (it) => get.table(it);
      const rowNames = [...new Set(members.map((it) => tb(it).row))];
      const colNames = [...new Set(members.map((it) => tb(it).col))];
      const at = new Map(members.map((it) => [`${tb(it).row}\u0000${tb(it).col}`, it]));
      const title = tb(members.find((it) => tb(it).title) ?? members[0]).title || "";
      const box = ce(document, "div", "sel-grid-box");
      box.setAttribute("role", "group");
      if (title) box.setAttribute("aria-label", title);
      const table = ce(document, "table", "sel-grid");
      const head = ce(document, "tr", "sel-grid-hr");
      head.append(ce(document, "th", "sel-grid-corner", ""));
      const cols = colNames.map((name) => { const th = ce(document, "th", "sel-grid-col", name); th.setAttribute("scope", "col"); head.append(th); return { name, th, cells: [] }; });
      const thead = ce(document, "thead", "");
      thead.append(head);
      const tbody = ce(document, "tbody", "");
      const order = [];
      const rows = rowNames.map((name) => {
        const tr = ce(document, "tr", "sel-grid-row");
        const th = ce(document, "th", "sel-grid-rh", name);
        th.setAttribute("scope", "row");
        tr.append(th);
        const r = { name, tr, cells: [] };
        cols.forEach((c) => {
          const it = at.get(`${name}\u0000${c.name}`);
          const td = ce(document, "td", "sel-grid-cell");
          if (it) {
            const input = get.input(it);
            const label = get.name(it);
            if (label) input.setAttribute("aria-label", label);
            td.append(input, ...get.extra(it)); // 안내 글에 단위가 없는 칸(예: 잇수 '개')은 칸 옆에 단위를 둔다
            it.cell = td;
            order.push(it);
          }
          const cell = { td, p: it || null };
          r.cells.push(cell);
          c.cells.push(cell);
          tr.append(td);
        });
        tbody.append(tr);
        return r;
      });
      table.append(thead, tbody);
      const scroll = ce(document, "div", "sel-grid-scroll"); // 좁은 폭에서는 표만 옆으로 민다(영역 폭을 밀지 않게)
      scroll.append(table);
      const err = ce(document, "p", "sel-err"); // 표 안 칸의 오류 글은 칸이 좁아 표 아래 한 줄로
      err.hidden = true;
      box.append(...(title ? [ce(document, "div", "sel-grid-title", title)] : []), scroll, err);
      const sync = (off) => {
        for (const it of order) get.input(it).hidden = off(it);
        const on = (cells) => cells.some((c) => c.p && !off(c.p));
        for (const r of rows) r.tr.hidden = !on(r.cells);
        for (const c of cols) {
          c.th.hidden = !on(c.cells);
          for (const x of c.cells) x.td.hidden = c.th.hidden;
        }
        box.hidden = !rows.some((r) => !r.tr.hidden);
      };
      out.set(id, { box, order, rows, cols, err, sync });
    }
    return out;
  }

  /**
   * 작업대 묶음 하나의 칸들(parts_view·tool_view): 입력 명세마다 make 로 칸을 만들고, `table` 이 같은 칸은 grids 로 격자 하나에 모아 form 에 붙인다(표는 첫 칸 자리, 계산 칸 chapters 는 묶지 않는다 — 문서 영역과 같은 규칙).
   * 돌려주는 것: {fields: Map 키 → {label, el, sync, unitEl, input}, show(visible)} — show(visible(input) → bool) 은 칸마다 label.hidden 을 정하고(격자 칸은 그 칸만) 격자를 맞춘다.
   */
  function group(document, ctx, form, inputs, onPin) {
    const fields = new Map();
    const made = [];
    for (const input of inputs) {
      const f = { ...make(document, ctx, input, { onPin: (text) => onPin(input.key, text) }), input };
      fields.set(input.key, f);
      made.push(f);
    }
    const tableOf = (f) => (f.input.table && !(Array.isArray(f.input.chapters) && f.input.chapters.length) ? f.input.table : null);
    const tables = grids(document, made, { table: tableOf, input: (f) => f.el, name: (f) => f.el.getAttribute("aria-label"), extra: (f) => (f.unitEl ? [f.unitEl] : []) });
    const placed = new Set();
    for (const f of made) {
      const t = tableOf(f) && tables.get(tableOf(f).id);
      if (!t) form.append(f.label);
      else if (!placed.has(t)) { placed.add(t); form.append(t.box); }
    }
    const show = (visible) => {
      for (const f of made) f.label.hidden = !visible(f.input);
      for (const t of tables.values()) t.sync((f) => f.label.hidden);
    };
    return { fields, show };
  }
  const api = { make, unitText, grids, group };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbFields = api;
})(typeof window !== "undefined" ? window : globalThis);
