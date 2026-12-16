// 프로젝트 보드 2단계의 줄·열 칩과 근거 접힘(보드 설계서 2.4·3.3·7.1 2단계 줄) — 편람·부품·표 카드가 같이 쓰는 순수 논리.
// DOM 을 모른다: 화면(board/cards.js·selectorview.js 의 board 갈래)이 부르고 node 시험(tests/board_filters.test.js)이 그대로 읽는다.
// 거른 상태는 카드 `view`(파일의 board 층에 저장 — 계산 층은 안 건드림)이고 바꾸기는 언제나 새 view 를 돌려준다(되돌리기 한 번 = board_patch 한 번).
//   view.rows = [{table, col, at, keep[]}]   표 table 의 열(at 번째 · 이름 col) 값이 keep 에 든 줄만 — 칩을 켜면 그 값의 줄만 남는다
//   view.cols = [{table, keep[], at[]}]       편람·표: 표 table 의 보일 열(이름 keep[k] · 번호 at[k] 짝). 항목이 없으면 전부
//   view.cols = [attrs 키…]                   부품: 보일 attrs 키(null·없음이면 전부) — 부품 카드는 표가 하나라 표 번호가 없다
//   view.pin  = {table, row, cells}           표 한 구간: 그 표의 그 줄 하나만(칸 글로 찾는다)
//   view.fold = {evidence, sized}             evidence: true(또는 없음) = 근거 접힘, false = 펼침 · sized: true = 접힌 채 크기를 바꾼 카드(접혀도 저장된 높이 그대로, 없으면 내용 높이)
// 낡은 값은 무시한다(결함 찾기 1회차 1 — 편람 항목·팩이 바뀌어 표가 달라져도 줄이 다 숨지 않게): 지금 표에 없는 표 번호·열·값은 없는 것으로 친다 —
//   열은 번호 자리의 이름이 같으면 그 열, 아니면 같은 이름의 (아직 안 쓴) 첫 열, 그것도 없으면 그 항목을 버린다. 켠 값이 지금 열에 하나도 없으면 거르지 않는다.
//   한 구간은 고정한 표가 없거나 그 표에서 줄을 못 찾으면('lost') 다른 표를 가리지 않는다.
// 이 규칙은 공용 사례 표 tests/fixtures/board_filter_cases.json 이 정답이고, 4단계 Rust 내보내기('본 줄' 표)도 같은 표를 읽는다.
// 쓴 줄(별표, `used`)은 거르기와 상관없이 늘 보인다 — 증빙을 칩 하나로 가리지 않게(사용자 결정 "남긴 줄 + 쓴 줄 별표", 설계서 9절).
(function (root) {
  const ROW_CHIPS = 24; // 줄 칩을 처음 보이는 수(나머지는 '+n 더' 로 펼침) [AI 제안]
  const FOLD_KINDS = Object.freeze(["handbook", "parts", "selector"]); // 근거 접힘이 있는 카드 종류(설계서 2.4 '근거' 열이 있는 것)
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const arr = (v) => (Array.isArray(v) ? v : []);
  const txt = (v) => (v === null || v === undefined ? "" : String(v));
  const sameCells = (a, b) => a.length === b.length && a.every((x, i) => txt(x) === txt(b[i]));
  const clone = (v) => (isObj(v) ? { ...v } : {});
  const namesOf = (table) => arr(table?.columns).map(txt);
  const entryOf = (list, n) => arr(list).find((e) => isObj(e) && e.table === n) ?? null;

  /** 저장된 열(번호 at · 이름 name)을 지금 표의 열 번호로: 번호 자리 이름이 같으면 그 번호, 아니면 같은 이름의 첫 열(taken 은 건너뜀), 없으면 -1 */
  function colIndex(names, at, name, taken = new Set()) {
    if (Number.isInteger(at) && at >= 0 && names[at] === txt(name) && !taken.has(at)) return at;
    return names.findIndex((x, i) => x === txt(name) && !taken.has(i));
  }
  /** 줄 거르기 항목을 지금 표에 맞춰 읽은 것: {c: 열 번호, keep: 지금 열에 있는 켠 값[] | null}. 항목이 낡았거나 없으면 {c: 첫 열, keep: null} */
  function rowFilter(view, n, table) {
    const names = namesOf(table);
    const first = names.length ? 0 : -1;
    const e = entryOf(view?.rows, n);
    if (!e) return { c: first, keep: null };
    const c = colIndex(names, e.at, e.col);
    if (c < 0) return { c: first, keep: null };
    const have = new Set(valuesOf(table, c));
    const keep = arr(e.keep).map(txt).filter((v) => have.has(v));
    return { c, keep: keep.length ? keep : null };
  }
  /** 줄 칩을 거는 열 번호(표에 열이 없으면 -1) */
  const chipCol = (view, n, table) => rowFilter(view, n, table).c;
  /** 열 c 의 값들(처음 나온 차례, 같은 값은 한 번) */
  function valuesOf(table, c) {
    const seen = new Set(), out = [];
    for (const r of arr(table?.rows)) {
      if (!Array.isArray(r)) continue;
      const v = txt(r[c]);
      if (!seen.has(v)) { seen.add(v); out.push(v); }
    }
    return out;
  }
  /** 보일 열 번호(저장된 짝 중 지금 표에 있는 것, 하나도 없으면 전부) */
  function visibleCols(view, n, table) {
    const names = namesOf(table);
    const all = names.map((_, i) => i);
    const e = entryOf(view?.cols, n);
    if (!e || !Array.isArray(e.keep)) return all;
    const at = arr(e.at), taken = new Set();
    e.keep.forEach((name, k) => { const i = colIndex(names, at[k], name, taken); if (i >= 0) taken.add(i); });
    return taken.size ? all.filter((i) => taken.has(i)) : all;
  }
  /** 고정한 줄(view.pin)이 표 n 의 몇째 줄인지: `row` 자리의 칸이 같으면 그 줄, 아니면 칸이 모두 같은 첫 줄, 없으면 -1 */
  function pinIndex(view, n, table) {
    const p = view?.pin;
    if (!isObj(p) || p.table !== n || !Array.isArray(p.cells)) return -1;
    const rows = arr(table?.rows);
    const eq = (r) => Array.isArray(r) && sameCells(r, p.cells);
    return Number.isInteger(p.row) && eq(rows[p.row]) ? p.row : rows.findIndex(eq);
  }
  const pinned = (view) => isObj(view?.pin) && Number.isInteger(view.pin.table);
  /** 한 구간이 지금 살아 있는가: 고정한 표가 있고 그 표에서 줄을 찾음. tables 를 모르면(null) 살아 있는지 알 수 없어 다른 표를 가리지 않는다 */
  function pinLive(view, tables) {
    if (!pinned(view) || !Array.isArray(tables)) return false;
    const t = tables[view.pin.table];
    return isObj(t) && pinIndex(view, view.pin.table, t) >= 0;
  }

  /** 표 n 을 view 대로 거른 모습. used = 쓴 줄 번호 Set(늘 보임), tables = 카드의 표 전부(한 구간이 다른 표를 가리려면 있어야 한다 — 없으면 가리지 않음).
   *  반환 { rows: 보일 줄 번호[], hidden: 숨긴 줄 수, cols: 보일 열 번호[], chipCol, chips: [{value, on}], colChips: [{name, on}], pin: 'none'|'here'|'other'|'lost' } */
  function tableView(view, n, table, used = new Set(), tables = null) {
    const all = arr(table?.rows).map((r, i) => (Array.isArray(r) ? i : -1)).filter((i) => i >= 0);
    const { c, keep } = rowFilter(view, n, table);
    let pin = "none", rows;
    if (pinned(view)) {
      if (view.pin.table === n) {
        const at = pinIndex(view, n, table);
        pin = at >= 0 ? "here" : "lost";
        if (at >= 0) rows = all.filter((i) => i === at || used.has(i));
      } else if (pinLive(view, tables)) {
        pin = "other";
        rows = all.filter((i) => used.has(i));
      }
    }
    if (!rows) rows = keep ? all.filter((i) => keep.includes(txt(table.rows[i][c])) || used.has(i)) : all;
    const cols = visibleCols(view, n, table);
    return {
      rows, hidden: all.length - rows.length, cols, chipCol: c,
      chips: c >= 0 ? valuesOf(table, c).map((value) => ({ value, on: !!keep && keep.includes(value) })) : [],
      colChips: namesOf(table).map((name, i) => ({ name, on: cols.includes(i) })),
      pin,
    };
  }
  /** 줄 칩 하나를 켜거나 끈 새 view. 낡은 켠 값은 이때 버린다. 켠 칩이 하나도 없으면 그 표의 항목을 뺀다(= 전부 보임) */
  function toggleRow(view, n, table, value) {
    const next = clone(view);
    const { c, keep: cur0 } = rowFilter(view, n, table);
    if (c < 0) return next;
    const cur = cur0 ?? [];
    const keep = cur.includes(txt(value)) ? cur.filter((v) => v !== txt(value)) : [...cur, txt(value)];
    const rest = arr(view?.rows).filter((r) => !(isObj(r) && r.table === n));
    next.rows = keep.length ? [...rest, { table: n, col: namesOf(table)[c], at: c, keep }] : rest;
    if (!next.rows.length) delete next.rows;
    return next;
  }
  /** 표 n 의 줄 칩을 모두 끈 새 view(= 전부 보임) */
  function clearRows(view, n) {
    const next = clone(view);
    next.rows = arr(view?.rows).filter((r) => !(isObj(r) && r.table === n));
    if (!next.rows.length) delete next.rows;
    return next;
  }
  /** 열 i 를 보이거나 숨긴 새 view(이름과 번호를 같이 적는다 — 같은 이름 열이 있어도 가른다). 마지막 남은 열은 숨기지 않는다(같은 view). 전부 보이면 항목을 뺀다 */
  function toggleCol(view, n, table, i) {
    const names = namesOf(table);
    const vis = new Set(visibleCols(view, n, table));
    if (vis.has(i)) { if (vis.size === 1) return view; vis.delete(i); } else vis.add(i);
    const next = clone(view);
    const rest = arr(view?.cols).filter((e) => !(isObj(e) && e.table === n));
    const at = names.map((_, k) => k).filter((k) => vis.has(k));
    next.cols = vis.size === names.length ? rest : [...rest, { table: n, keep: at.map((k) => names[k]), at }];
    if (!next.cols.length) delete next.cols;
    return next;
  }
  /** 표 한 구간: 표 n 의 줄 i 하나만 남긴 새 view(같은 줄을 다시 고르면 풀기) */
  function pinRow(view, n, table, i) {
    const row = arr(table?.rows)[i];
    if (!Array.isArray(row)) return view;
    if (pinned(view) && view.pin.table === n && pinIndex(view, n, table) === i) return unpin(view);
    return { ...clone(view), pin: { table: n, row: i, cells: row.map(txt) } };
  }
  function unpin(view) {
    const next = clone(view);
    delete next.pin;
    return next;
  }
  /** 거른 상태가 있는가(낡았어도) — 발치 '전체 보기' 단추 */
  const filtered = (view) => !!(arr(view?.rows).length || arr(view?.cols).length || isObj(view?.pin));
  /** 거르기(rows·cols·pin)를 모두 푼 새 view — 접힘 등 다른 키는 둔다. 편람 항목을 바꿀 때도 이것(결함 찾기 1회차 1) */
  function clearFilters(view) {
    const next = clone(view);
    delete next.rows;
    delete next.cols;
    delete next.pin;
    return next;
  }

  // ---- 부품 카드(작업대 응답 rows[].attrs) ----
  /** 부품 표의 열: 도구 facets 차례 먼저(이름·단위), 그 뒤 응답에만 있는 attrs 키. 반환 [{key, label}] */
  function partsColumns(facets, rows) {
    const out = [], seen = new Set();
    for (const f of arr(facets)) {
      if (!isObj(f) || typeof f.key !== "string" || seen.has(f.key)) continue;
      seen.add(f.key);
      out.push({ key: f.key, label: f.unit ? `${txt(f.label) || f.key} ${f.unit}` : txt(f.label) || f.key });
    }
    for (const r of arr(rows)) for (const k of Object.keys(isObj(r?.attrs) ? r.attrs : {})) if (!seen.has(k)) { seen.add(k); out.push({ key: k, label: k }); }
    return out;
  }
  /** 보일 부품 열 키(저장된 것 중 지금 있는 것, 없으면 전부) */
  function partsVisible(view, columns) {
    const keys = columns.map((c) => c.key);
    const want = Array.isArray(view?.cols) ? view.cols.filter((k) => typeof k === "string" && keys.includes(k)) : [];
    return want.length ? keys.filter((k) => want.includes(k)) : keys;
  }
  /** 부품 열 하나를 보이거나 숨긴 새 view(마지막 남은 열은 숨기지 않음, 전부 보이면 cols 를 뺀다) */
  function togglePartsCol(view, columns, key) {
    const vis = new Set(partsVisible(view, columns));
    if (vis.has(key)) { if (vis.size === 1) return view; vis.delete(key); } else vis.add(key);
    const next = clone(view);
    if (vis.size === columns.length) delete next.cols;
    else next.cols = columns.map((c) => c.key).filter((k) => vis.has(k));
    return next;
  }

  // ---- 근거 접힘 ----
  const hasFold = (kind) => FOLD_KINDS.includes(kind);
  /** 접혔는가: 접힘이 있는 종류에서 fold.evidence 가 false 가 아니면 접힘(새 카드는 결론만) */
  const folded = (view, kind) => hasFold(kind) && !(isObj(view?.fold) && view.fold.evidence === false);
  function setFolded(view, on) {
    const next = clone(view);
    next.fold = { ...(isObj(view?.fold) ? view.fold : {}), evidence: !!on };
    return next;
  }

  /** 접힌 채 높이를 정한 카드인가 — 접혀도 저장된 높이로 그린다(사용자 2026-12-15 크기 변경) */
  const sized = (view) => isObj(view?.fold) && view.fold.sized === true;
  const setSized = (view) => ({ ...(isObj(view) ? view : {}), fold: { ...(isObj(view?.fold) ? view.fold : {}), sized: true } });

  const api = { ROW_CHIPS, FOLD_KINDS, chipCol, valuesOf, pinIndex, tableView, toggleRow, clearRows, toggleCol, pinRow, unpin, filtered, clearFilters, partsColumns, partsVisible, togglePartsCol, hasFold, folded, setFolded, sized, setSized };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardFilters = api;
})(typeof window !== "undefined" ? window : globalThis);
