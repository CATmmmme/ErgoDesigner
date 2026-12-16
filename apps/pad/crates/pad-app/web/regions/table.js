// P2-T2: DOM 표 + 입력칸 하나. 계산은 엔진 몫이며 셀 글을 해석하지 않는다.
// 호스트 계약: createGrid(document, spec, {region, apply(op) -> Promise<boolean>, result}).
// apply 는 앱의 문서 큐를 사용해야 한다. 없는 호스트에서는 읽기만 허용한다.
// 허용 파일 범위 때문에 시험도 이 파일에 둔다: node --test web/regions/table.js
(function (root) {
  const LIMITS = Object.freeze({ rows: 1000, columns: 64, text: 4096 }); // Q-T D11 승인값
  const clone = (v) => JSON.parse(JSON.stringify(v));
  function check(spec) {
    if (!spec || !Array.isArray(spec.columns) || !Array.isArray(spec.cells)) throw new Error("표 모양이 없습니다");
    if (spec.columns.length > LIMITS.columns || spec.cells.length > LIMITS.rows) throw new Error("표 크기 상한을 넘었습니다");
    if (spec.columns.some((c) => !c || typeof c.name !== "string" || (c.unit != null && typeof c.unit !== "string"))) throw new Error("열 이름·단위는 문자열이어야 합니다");
    if (spec.cells.some((r) => !Array.isArray(r) || r.length !== spec.columns.length || r.some((s) => typeof s !== "string"))) throw new Error("표 행 길이·셀 문자열을 확인하세요");
    return spec;
  }
  // Excel TSV: 따옴표 속 탭·줄바꿈과 겹따옴표를 보존하고 끝의 줄바꿈 하나만 구분자로 버린다.
  function parseTSV(text) {
    const rows = [[]];
    let cell = "", quoted = false, closed = false;
    const put = () => { rows.at(-1).push(cell); cell = ""; closed = false; };
    for (let i = 0; i < text.length; i++) {
      const ch = text[i];
      if (quoted) {
        if (ch === '"' && text[i + 1] === '"') { cell += '"'; i++; }
        else if (ch === '"') { quoted = false; closed = true; }
        else cell += ch;
      } else if (ch === '"' && cell === "" && !closed) quoted = true;
      else if (ch === "\t") put();
      else if (ch === "\n" || ch === "\r") {
        if (ch === "\r" && text[i + 1] === "\n") i++;
        put(); rows.push([]);
      } else {
        if (closed) throw new Error("TSV 따옴표 뒤에 구분자가 필요합니다");
        cell += ch;
      }
    }
    if (quoted) throw new Error("TSV 따옴표가 닫히지 않았습니다");
    if (cell !== "" || rows.at(-1).length || !/[\r\n]$/.test(text)) put();
    else rows.pop();
    return rows;
  }
  function toTSV(cells) {
    return cells.map((r) => r.map((s) => /[\t\r\n"]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s).join("\t")).join("\r\n");
  }
  function putCells(spec, row, col, block) {
    check(spec);
    if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0 || !block.length) throw new Error("붙여넣을 위치가 없습니다");
    const width = Math.max(...block.map((r) => r.length));
    if (!width || row + block.length > LIMITS.rows || col + width > LIMITS.columns) throw new Error("표 크기 상한을 넘었습니다");
    if (block.some((r) => r.some((s) => typeof s !== "string" || s.length > LIMITS.text))) throw new Error("셀 글 길이 상한을 넘었습니다");
    const next = clone(spec);
    // 이름은 사용자가 직접 정한다. 새 열에 계산에 쓰일 변수 이름을 만들지 않는다.
    while (next.columns.length < col + width) next.columns.push({ name: "", unit: null });
    for (const r of next.cells) while (r.length < next.columns.length) r.push("");
    while (next.cells.length < row + block.length) next.cells.push(Array(next.columns.length).fill(""));
    block.forEach((r, dr) => r.forEach((s, dc) => { next.cells[row + dr][col + dc] = s; }));
    return next;
  }
  const setOp = (region, spec) => ({ op: "kind", kind: "table", region, spec: clone(check(spec)) });
  function move(row, col, key, shift, rows, columns) {
    if (key === "Tab") {
      const n = Math.min(Math.max(row * columns + col + (shift ? -1 : 1), 0), rows * columns - 1);
      return [Math.floor(n / columns), n % columns];
    }
    return [Math.min(Math.max(row + (key === "ArrowUp" || (key === "Enter" && shift) ? -1 : key === "ArrowDown" || key === "Enter" ? 1 : 0), 0), rows - 1),
      Math.min(Math.max(col + (key === "ArrowLeft" ? -1 : key === "ArrowRight" ? 1 : 0), 0), columns - 1)];
  }
  const element = (doc, tag, cls, text) => {
    const el = doc.createElement(tag);
    el.className = cls;
    if (text !== undefined) el.textContent = text;
    return el;
  };
  function style(doc) {
    if (!doc.head || doc.getElementById?.("pad-table-style")) return;
    const link = element(doc, "link", "");
    link.id = "pad-table-style"; link.rel = "stylesheet"; link.href = "regions/table.css";
    doc.head.append(link);
  }
  // 셀별 결과의 입력 계약: result.cells[row][column] = {text} 또는 {error}.
  // 이 계약을 아직 안 주는 C1 응답은 계산 결과를 추측하지 않고 원문을 보인다.
  function display(source, result) {
    return result?.error ? { text: `오류: ${result.error}`, error: true } : { text: result?.text ?? source, error: false };
  }
  function grid(doc, spec, result, editable) {
    const table = element(doc, "table", "pad-table");
    table.setAttribute("aria-label", "표 열 이름·단위·데이터");
    if (editable) table.setAttribute("role", "grid");
    const head = element(doc, "thead", ""), body = element(doc, "tbody", "");
    for (const [r, key, label] of [[0, "name", "열 이름"], [1, "unit", "단위"]]) {
      const tr = element(doc, "tr", "");
      spec.columns.forEach((c, col) => {
        // 열 이름·단위가 틀리면 엔진이 result.columns[col].error 로 알린다 — 칸 오류와 같은 표시
        const bad = result?.columns?.[col]?.error;
        const th = element(doc, "th", bad ? "table-error" : "", c[key] || (editable ? label : ""));
        th.setAttribute("scope", "col");
        th.dataset.row = String(r); th.dataset.col = String(col);
        th.setAttribute("aria-label", `${col + 1}열 ${label}${bad ? ` 오류: ${bad}` : ""}`);
        if (bad) th.setAttribute("aria-invalid", "true");
        tr.append(th);
      });
      head.append(tr);
    }
    spec.cells.forEach((r, row) => {
      const tr = element(doc, "tr", "");
      r.forEach((source, col) => {
        const shown = display(source, result?.cells?.[row]?.[col]);
        const td = element(doc, "td", shown.error ? "table-error" : "", shown.text);
        td.dataset.row = String(row + 2); td.dataset.col = String(col);
        td.setAttribute("aria-label", `${row + 1}행 ${col + 1}열 ${shown.text}`);
        if (shown.error) td.setAttribute("aria-invalid", "true");
        tr.append(td);
      });
      body.append(tr);
    });
    table.append(head, body);
    return table;
  }
  function createGrid(doc, initial, { region, apply, result = null } = {}) {
    style(doc);
    let spec = clone(check(initial)), base = clone(spec), shown = result, active = null, composing = false, deferredBlur = false, sending = false;
    const host = element(doc, "div", "table-editor");
    const note = element(doc, "p", "table-note");
    note.setAttribute("role", "status");
    const input = element(doc, "textarea", "table-input");
    input.hidden = true; input.spellcheck = false;
    let table;
    const editable = typeof apply === "function";
    const dirty = () => JSON.stringify(spec) !== JSON.stringify(base);
    const value = () => active ? active.row < 2 ? spec.columns[active.col][active.row === 0 ? "name" : "unit"] ?? "" : spec.cells[active.row - 2][active.col] : "";
    function saveInput() {
      if (!active || composing) return;
      if (input.value.length > LIMITS.text) throw new Error("셀 글 길이 상한을 넘었습니다");
      if (active.row < 2) spec.columns[active.col][active.row === 0 ? "name" : "unit"] = input.value || (active.row === 1 ? null : "");
      else spec.cells[active.row - 2][active.col] = input.value;
    }
    // 판의 표 카드는 거른 줄·열을 칸에 display:none 으로 숨긴다 — 숨은 칸으로는 초점이 못 가 Enter·화살표가 초점을 잃고 이어 친 글이 버려졌다(보드 3단계 결함 찾기 1회차 5).
    // 이동은 보이는 칸까지 같은 방향으로 건너뛴다(끝까지 없으면 제자리).
    const hiddenAt = (r, c) => {
      const tr = table?.children[r < 2 ? 0 : 1]?.children[r < 2 ? r : r - 2], cell = tr?.children[c];
      return !cell || tr.style?.display === "none" || cell.style?.display === "none";
    };
    function step(row, col, key, shift) {
      const rows = spec.cells.length + 2, columns = spec.columns.length;
      let [r, c] = move(row, col, key, shift, rows, columns);
      for (let i = 0; i < rows * columns && hiddenAt(r, c); i++) {
        const [nr, nc] = move(r, c, key, shift, rows, columns);
        if (nr === r && nc === c) return [row, col];
        [r, c] = [nr, nc];
      }
      return hiddenAt(r, c) ? [row, col] : [r, c];
    }
    function paint() {
      table = grid(doc, spec, shown, true);
      for (const section of table.children) for (const tr of section.children) for (const cell of tr.children) {
        cell.tabIndex = Number(cell.dataset.row) === (active?.row ?? 0) && Number(cell.dataset.col) === (active?.col ?? 0) ? 0 : -1;
        const row = Number(cell.dataset.row), col = Number(cell.dataset.col);
        cell.addEventListener("click", () => open(row, col));
        cell.addEventListener("keydown", (e) => {
          if (isImeKeyEvent(e)) return;
          if (["Enter", "F2"].includes(e.key)) { e.preventDefault(); open(row, col); }
          else if (["Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) {
            const next = step(row, col, e.key, e.shiftKey);
            e.preventDefault(); focusCell(...next);
          }
        });
      }
      host.replaceChildren(table, input, note);
    }
    function focusCell(row, col) {
      active = { row, col };
      for (const section of table.children) for (const tr of section.children) for (const cell of tr.children) {
        const selected = Number(cell.dataset.row) === row && Number(cell.dataset.col) === col;
        cell.tabIndex = selected ? 0 : -1;
        if (selected) cell.focus();
      }
    }
    function open(row, col) {
      if (!editable || sending || composing) return;
      if (!input.hidden) { saveInput(); } // 같은 표 안 클릭은 한 확정에 묶는다.
      active = { row, col };
      const cell = table.children[row < 2 ? 0 : 1].children[row < 2 ? row : row - 2].children[col];
      input.value = value(); input.hidden = false;
      input.setAttribute("aria-label", `${row < 2 ? row === 0 ? "열 이름" : "단위" : `${row - 1}행`} ${col + 1}열 입력`);
      cell.append(input); input.focus();
    }
    async function flush() {
      if (composing || sending) return false;
      try {
        saveInput();
        if (!dirty()) return true;
        sending = true; input.disabled = true;
        const sent = clone(spec);
        const ok = await apply(setOp(region, sent));
        if (ok === false) throw new Error("표 편집을 저장하지 못했습니다");
        base = sent; note.textContent = "";
        return true;
      } catch (e) { note.textContent = String(e.message || e); return false; }
      finally { sending = false; input.disabled = false; }
    }
    async function finish(next, refocus = true) {
      if (!await flush()) return;
      input.hidden = true;
      paint();
      if (next) { focusCell(...next); open(...next); }
      else if (active && refocus) focusCell(active.row, active.col);
    }
    input.addEventListener("compositionstart", () => { composing = true; });
    input.addEventListener("compositionend", () => {
      composing = false;
      if (deferredBlur) { deferredBlur = false; void finish(null, false); }
    });
    input.addEventListener("blur", () => {
      if (input.hidden) return;
      if (composing) deferredBlur = true;
      else void finish(null, false);
    });
    input.addEventListener("keydown", (e) => {
      if (composing || isImeKeyEvent(e)) return;
      if (e.key === "Escape") {
        e.preventDefault(); e.stopPropagation();
        // 저장 실패로 초안 spec 에 남은 현재 칸도 Rust 가 받은 판으로 되돌린다.
        if (active.row < 2 && base.columns[active.col]) {
          const key = active.row === 0 ? "name" : "unit";
          spec.columns[active.col][key] = base.columns[active.col][key];
        } else if (active.row >= 2 && base.cells[active.row - 2]?.[active.col] !== undefined) spec.cells[active.row - 2][active.col] = base.cells[active.row - 2][active.col];
        input.value = value(); input.hidden = true; paint();
        if (active) focusCell(active.row, active.col);
      } else if (["Enter", "Tab", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key) && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault(); e.stopPropagation();
        void finish(step(active.row, active.col, e.key, e.shiftKey));
      } else if ((e.ctrlKey || e.metaKey) && ["z", "y"].includes(e.key.toLowerCase())) e.stopPropagation();
    });
    input.addEventListener("paste", (e) => {
      if (!active || active.row < 2 || composing || sending) return;
      const text = e.clipboardData?.getData("text/plain");
      if (text === undefined) return;
      e.preventDefault(); e.stopPropagation();
      try {
        const next = putCells(spec, active.row - 2, active.col, parseTSV(text));
        spec = next; input.value = value(); void finish();
      } catch (err) { note.textContent = err.message; }
    });
    // 빈 C1 표도 사용자가 이름과 데이터를 입력할 수 있게, 명시적 단추로 첫 열·행을 만든다.
    if (!spec.columns.length && editable) {
      const add = element(doc, "button", "table-start", "첫 열·행 만들기");
      add.addEventListener("click", () => { spec = putCells(spec, 0, 0, [[""]]); paint(); open(0, 0); });
      host.append(add, input, note);
    } else paint();
    if (!editable) note.textContent = "읽기 전용 — 앱 문서 편집 큐 연결이 필요합니다";
    return {
      element: host, input, open, flush,
      update(next, nextResult) {
        shown = nextResult;
        if (!dirty() && (input.hidden || input.value === value()) && !sending) { spec = clone(check(next)); base = clone(spec); active = null; input.hidden = true; paint(); }
      },
      snapshot: () => clone(spec),
      copy: () => toTSV(spec.cells),
      pending: () => dirty() || (!input.hidden && input.value !== value()),
      isComposing: () => composing,
    };
  }
  function print(doc, region, ctx = {}) {
    style(doc);
    const row = element(doc, "div", "pregion table");
    row.append(grid(doc, check(region.spec), ctx.results?.[region.id]?.table, false));
    return row;
  }
  const api = { LIMITS, check, parseTSV, toTSV, putCells, setOp, move, createGrid, print };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padTable = api;
  root.padKinds?.register("table", {
    order: 25, label: "표", // 선정기 선택기(select, 30)는 메뉴 끝에 둔다 — 그 위 Home·End 는 메뉴가 가로채지 않음
    menu: { id: "add-table", icon: "plus", label: "표 영역 더하기", insert: () => ({ kind: "table" }) },
    draw(row) {
      try { check(row.view.spec); } catch { return false; }
      row.mode = "table";
      row.table = createGrid(row.body.ownerDocument || root.document, row.view.spec, { region: row.view.id, apply: row.edit, result: row.result?.table });
      row.body.append(row.table.element);
    },
    // C2 공유 파일 주인이 연결할 생명주기. update 는 undo·redo·셀 결과 변경에도 부른다.
    update: (row) => row.table?.update(row.view.spec, row.result?.table),
    flush: (row) => row.table?.flush(),
    pending: (row) => row.table?.pending() || false,
    print,
  });
})(typeof window !== "undefined" ? window : globalThis);
