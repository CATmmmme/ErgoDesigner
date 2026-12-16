// 프로젝트 보드 2단계 카드 속 판 몫(보드 설계서 3.1·3.3): 편람 표의 줄·열 칩 줄, 부품 카드의 후보 표(조건 칩·열 칩·별표).
// 계산하지 않는다 — 칩 상태는 filters.js(순수)가 정하고, 바꾸기는 받은 콜백(board.js → 편집 대기열)으로만 보낸다.
// 부품 표는 작업대 응답(`selector_workbench` → rows[].attrs·facet_counts·total·left)을 그대로 그린다. 조건 칩 = 작업대 `facets`(엔진이 거름), 열 칩 = attrs 키(화면이 거름).
// 고전 스크립트: window.padBoardCards. 짝: filters.js·board.js·board.css.
(function (root) {
  const F = root.padBoardFilters;
  const PARTS_ROWS = 30; // 부품 카드 표에 그리는 줄 수(별표·고른 줄은 그 밖이어도 그린다) [AI 제안]
  const PARTS_TABLE = "후보 형번"; // 부품 카드 쓴 줄 스냅숏의 표 이름(set_selector_evidence used.table) [AI 제안]
  const MODEL_COL = "형번";
  const MAX_COMPARE = 16; // 작업대 compare 상한(pad-app src/workbench.rs MAX_COMPARE)
  const EV_CHECK = "확인 필요"; // 별표할 때의 값이 지금 후보와 다르거나 후보에 없다(문서 화면 '쓴 값'의 경고와 같은 말)

  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const chip = (document, text, on, label, onclick) => {
    const b = ce(document, "button", `bd-chip${on ? " on" : ""}`, text);
    b.type = "button";
    b.setAttribute("aria-pressed", String(!!on));
    if (label) b.setAttribute("aria-label", label);
    b.addEventListener("click", onclick);
    return b;
  };
  const num = (v) => (typeof v === "number" ? (Number.isInteger(v) ? String(v) : String(Math.round(v * 1000) / 1000)) : v === null || v === undefined ? "–" : String(v));

  /** 편람 표 하나의 칩 줄. tv = filters.tableView 결과, t = 응답 표.
   *  on: { row(값), clearRows(), col(열 번호), unpin() }, open: { rows, cols } 화면 펼침(저장 안 함)·onOpen(키, 펼침). */
  function tableChips(document, tv, t, on, open = {}, onOpen = () => {}) {
    if (tv.pin === "other") return null; // 다른 표의 한 구간이 이 표를 가린다 — 이 표의 칩은 먹지 않으니 그리지 않는다(결함 찾기 1회차 7)
    const box = ce(document, "div", "bd-chips");
    if (tv.pin === "here" || tv.pin === "lost") {
      const line = ce(document, "div", "bd-chipline");
      line.append(ce(document, "span", "bd-chiplbl", tv.pin === "here" ? "한 구간" : "고정한 줄을 지금 표에서 못 찾음"));
      line.append(chip(document, "표 전체 보기", false, "표 한 구간을 풀고 표 전체 보기", on.unpin));
      box.append(line);
      return box;
    }
    const cols = Array.isArray(t.columns) ? t.columns.map(String) : [];
    if (tv.chipCol >= 0 && tv.chips.length > 1) {
      const line = ce(document, "div", "bd-chipline");
      line.setAttribute("role", "group");
      const name = cols[tv.chipCol] || "줄";
      line.setAttribute("aria-label", `${name} 줄 거르기`);
      line.append(ce(document, "span", "bd-chiplbl", name));
      const many = tv.chips.length > F.ROW_CHIPS && !open.rows;
      const shown = many ? tv.chips.filter((c, i) => i < F.ROW_CHIPS || c.on) : tv.chips;
      for (const c of shown) line.append(chip(document, c.value || "(빈 칸)", c.on, `${name} ${c.value} 줄 ${c.on ? "숨기기" : "만 보기"}`, () => on.row(c.value)));
      if (many) line.append(chip(document, `+${tv.chips.length - shown.length} 더`, false, "줄 칩 더 보기", () => onOpen("rows", true)));
      if (tv.chips.some((c) => c.on)) line.append(chip(document, "모두", false, "줄 거르기 풀기", on.clearRows));
      box.append(line);
    }
    if (cols.length > 1) {
      const line = ce(document, "div", "bd-chipline");
      line.setAttribute("role", "group");
      line.setAttribute("aria-label", "보일 열");
      const shownN = tv.colChips.filter((c) => c.on).length;
      const tog = chip(document, `열 ${shownN}/${cols.length}${open.cols ? " ▴" : " ▾"}`, false, "보일 열 고르기", () => onOpen("cols", !open.cols));
      tog.classList.add("bd-chiptog");
      tog.setAttribute("aria-expanded", String(!!open.cols));
      line.append(tog);
      if (open.cols) tv.colChips.forEach((c, i) => line.append(chip(document, c.name || `열 ${i + 1}`, c.on, `${c.name} 열 ${c.on ? "숨기기" : "보이기"}`, () => on.col(i))));
      box.append(line);
    }
    return box.children.length ? box : null;
  }

  const raw = (v) => (v === null || v === undefined ? "" : String(v));
  /** 쓴 줄 스냅숏(R0685 꼴): 부품 줄 하나 — 열은 형번 + 모든 attrs 열(보이는 열만이 아니라 전부 — 그때 값 증빙).
   *  칸은 엔진 값 그대로의 글(반올림은 화면에서만 — 결함 찾기 1회차 6), 값 없음은 빈 글 */
  function partsUsed(columns, row, i) {
    return { table: PARTS_TABLE, table_index: 0, row: i, columns: [MODEL_COL, ...columns.map((c) => c.label)], cells: [raw(row.model), ...columns.map((c) => raw(row.attrs?.[c.key]))] };
  }
  const isPartsUsed = (u, model) => !!u && u.table === PARTS_TABLE && Array.isArray(u.cells) && String(u.cells[0]) === String(model);
  /** 별표한 형번들(처음 나온 차례, 같은 형번은 한 번) — 작업대 compare 로 조건 밖이어도 지금 값을 받는다 */
  const usedModels = (used) => [...new Set((Array.isArray(used) ? used : []).filter((u) => u && u.table === PARTS_TABLE && Array.isArray(u.cells) && raw(u.cells[0]) !== "").map((u) => String(u.cells[0])))];
  /** 작업대에 compare 로 보낼 형번: 별표한 것 중 엔진이 받는 것(1~256바이트, 16개까지 — pad-app src/workbench.rs MAX_COMPARE·MAX_MODEL_BYTES) */
  const compareOf = (used) => usedModels(used).filter((m) => new TextEncoder().encode(m).length <= 256).slice(0, MAX_COMPARE);
  /** 스냅숏 u 가 지금 줄의 스냅숏 now 와 같은가: 둘 다 있는 열의 칸 글이 모두 같다.
   *  지금 응답에 없는 열(후보 0개라 attrs 열이 안 잡힌 응답 등 — 결함 찾기 2회차 3)·새로 생긴 열은 따지지 않는다 */
  const sameSnap = (u, now) => Array.isArray(u.columns) && u.columns.every((name, k) => { const j = now.columns.indexOf(String(name)); return j < 0 || now.cells[j] === raw(u.cells[k]); });
  /** 스냅숏 칸 글을 화면 글로(수는 num 과 같은 자리수) */
  const shown = (x) => (x === "" ? "–" : x.trim() !== "" && Number.isFinite(Number(x)) ? num(Number(x)) : x);

  /** 부품 카드 판(접히면 카드 몸 맨 위, 펴면 조건 줄과 결과 사이). st = {wb, error, busy}, spec = 작업대 절(facets), view = 카드 view,
   *  used = 영역 쓴 줄, picked = Set(이은 선정기가 고른 형번), on = { facet(key, value), col(key), star(스냅숏) — 차례가 왔을 때 켜고 끔, workbench() } */
  function partsPanel(document, st, spec, view, used, picked, on, open = {}, onOpen = () => {}) {
    const box = ce(document, "div", "bd-parts");
    const wb = st && st.wb;
    // 후보를 못 받았으면(처음부터·다시 받다가) 까닭을 보이고, 별표 줄은 그래도 쓴 줄 스냅숏으로 그린다(결함 찾기 2회차 1)
    if (!wb) box.append(ce(document, "p", "bd-dim", st?.error ? `후보를 구하지 못했습니다: ${st.error}` : "후보를 구하는 중…"));
    else if (st.error) box.append(ce(document, "p", "bd-dim", `후보를 다시 받지 못해 앞서 받은 후보를 보입니다: ${st.error}`));
    if (!wb && !usedModels(used).length) return box;
    const S = root.padWbState;
    const rows = wb && Array.isArray(wb.rows) ? wb.rows : [];
    const compared = wb && Array.isArray(wb.compare) ? wb.compare.filter((c) => c && c.row && typeof c.row === "object") : [];
    let columns = F.partsColumns(spec?.facets, [...rows, ...compared.map((c) => c.row)]); // 조건 밖 별표 줄의 attrs 열도(후보 0개여도)
    if (!wb) { // 지금 열을 모르면 별표 스냅숏의 열을 그대로 보인다(화면 전용 열 — 열 칩은 없다)
      const names = new Set();
      for (const u of used) if (isPartsUsed(u, u?.cells?.[0]) && Array.isArray(u.columns)) for (const name of u.columns.slice(1)) names.add(String(name));
      columns = [...names].map((name) => ({ key: `스냅숏:${name}`, label: name }));
    }
    const visible = wb ? F.partsVisible(view, columns) : columns.map((c) => c.key);
    const chips = ce(document, "div", "bd-chips");
    const workbench = S ? S.normalize(on.workbenchState()) : { facets: [] };
    for (const f of wb && Array.isArray(spec?.facets) ? spec.facets : []) {
      if (f.type !== "enum" || !S) continue;
      const chosen = (workbench.facets.find((c) => c.key === f.key) || {}).values || [];
      const vals = S.enumValues(wb, f.key, chosen);
      if (vals.length < 2 && !chosen.length) continue;
      const line = ce(document, "div", "bd-chipline");
      line.setAttribute("role", "group");
      line.setAttribute("aria-label", `${f.label} 조건`);
      line.append(ce(document, "span", "bd-chiplbl", f.label));
      for (const v of vals) {
        const b = chip(document, `${v.value} ${v.count}`, v.on, `${f.label} ${v.value} ${v.on ? "조건 빼기" : "조건 넣기"}`, () => on.facet(f.key, v.value));
        if (v.zero && !v.on) { b.classList.add("zero"); b.disabled = true; b.title = "이 값을 고르면 남는 후보가 없습니다"; }
        line.append(b);
      }
      chips.append(line);
    }
    if (wb && columns.length > 1) {
      const line = ce(document, "div", "bd-chipline");
      line.setAttribute("role", "group");
      line.setAttribute("aria-label", "보일 열");
      const tog = chip(document, `열 ${visible.length}/${columns.length}${open.cols ? " ▴" : " ▾"}`, false, "보일 열 고르기", () => onOpen("cols", !open.cols));
      tog.classList.add("bd-chiptog");
      tog.setAttribute("aria-expanded", String(!!open.cols));
      line.append(tog);
      if (open.cols) for (const c of columns) line.append(chip(document, c.label, visible.includes(c.key), `${c.label} 열 ${visible.includes(c.key) ? "숨기기" : "보이기"}`, () => on.col(c.key)));
      chips.append(line);
    }
    if (chips.children.length) box.append(chips);
    // 별표 줄은 조건 칩·30줄 한도·접힘과 상관없이 맨 위에 늘 보이고 거기서 뺄 수 있다(편람 표와 같게 — 결함 찾기 1회차 3).
    // 지금 값: 걸러진 후보(rows) → 조건 밖이면 작업대 compare 줄. 후보에 없거나(팩이 바뀜) 값이 다르면 별표할 때의 값 + '확인 필요'.
    const now = new Map(rows.map((r, i) => [String(r.model), { r, i, in: true }]));
    for (const c of compared) if (!now.has(String(c.model))) now.set(String(c.model), { r: { ...c.row, model: c.model }, i: -1, in: c.in !== false });
    const starred = usedModels(used).map((m) => {
      const u = used.find((x) => isPartsUsed(x, m));
      const hit = now.get(m);
      return { m, u, hit, stale: !hit || !sameSnap(u, partsUsed(columns, hit.r, hit.i)) };
    });
    const starSet = new Set(starred.map((s) => s.m));
    const show = rows.map((r, i) => i).filter((i) => !starSet.has(String(rows[i].model)) && (i < PARTS_ROWS || picked.has(String(rows[i].model))));
    const scroll = ce(document, "div", "bd-pscroll");
    const table = ce(document, "table", "bd-ptable");
    table.setAttribute("aria-label", "후보 형번");
    const hr = ce(document, "tr");
    const th0 = ce(document, "th", "bd-pt-tools");
    th0.append(ce(document, "span", "hb-sr", "쓴 줄"));
    hr.append(th0, ce(document, "th", "", MODEL_COL));
    for (const c of columns) if (visible.includes(c.key)) hr.append(ce(document, "th", "bd-num", c.label));
    table.append(hr);
    const line = (model, marked, snap, cells, tag) => {
      const tr = ce(document, "tr", `${marked ? "hb-marked" : ""}${picked.has(model) ? " bd-picked" : ""}`.trim());
      tr.dataset.model = model;
      const td = ce(document, "td", "bd-pt-tools");
      const star = ce(document, "button", `hb-star${marked ? " on" : ""}`, marked ? "★" : "☆");
      star.type = "button";
      star.dataset.mark = `parts:${model}`;
      star.setAttribute("aria-pressed", String(marked));
      star.setAttribute("aria-label", `쓴 줄 별표 — ${model}`);
      star.title = marked ? "쓴 줄 별표 빼기" : "쓴 줄로 별표(그때 값이 증빙으로 남습니다)";
      star.addEventListener("click", () => on.star(snap));
      td.append(star);
      const name = ce(document, "td", "bd-model", model);
      if (tag) name.append(" ", tag);
      tr.append(td, name);
      for (const c of columns) if (visible.includes(c.key)) tr.append(ce(document, "td", "bd-num", cells(c)));
      table.append(tr);
    };
    for (const s of starred) {
      let tag = null;
      if (s.stale) {
        tag = ce(document, "span", "chip v-checking", EV_CHECK);
        tag.title = !wb ? "지금 후보를 받지 못했습니다 — 별표할 때의 값을 보입니다" : s.hit ? "팩의 지금 값과 다릅니다 — 별표할 때의 값을 보입니다" : "지금 후보에 없는 형번입니다 — 별표할 때의 값을 보입니다";
      } else if (!s.hit.in) tag = ce(document, "span", "bd-dim", "조건 밖");
      const snapCell = (c) => { const k = s.u.columns.indexOf(c.label); return k > 0 ? shown(raw(s.u.cells[k])) : "–"; };
      line(s.m, true, s.u, s.stale ? snapCell : (c) => num(s.hit.r.attrs?.[c.key]), tag);
    }
    for (const i of show) {
      const r = rows[i];
      line(String(r.model ?? ""), false, partsUsed(columns, r, i), (c) => num(r.attrs?.[c.key]), null);
    }
    scroll.append(table);
    box.append(scroll);
    const foot = ce(document, "div", "bd-pfoot");
    const inRows = starred.filter((s) => s.hit && s.hit.i >= 0).length;
    if (rows.length > show.length + inRows) foot.append(ce(document, "span", "bd-dim", `${rows.length}개 중 ${show.length + inRows}줄 — 조건 칩이나 작업대로 좁히세요`));
    if (wb && !rows.length) foot.append(ce(document, "span", "bd-dim", "조건에 맞는 후보가 없습니다"));
    const wbBtn = ce(document, "button", "bd-chip", "작업대 열기");
    wbBtn.type = "button";
    wbBtn.title = "넓은 작업대에서 수 조건·검토·비교";
    wbBtn.addEventListener("click", () => on.workbench());
    foot.append(wbBtn);
    box.append(foot);
    return box;
  }

  const api = { PARTS_ROWS, PARTS_TABLE, tableChips, partsPanel, partsUsed, isPartsUsed, compareOf };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardCards = api;
})(typeof window !== "undefined" ? window : globalThis);
