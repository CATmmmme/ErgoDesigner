// web/board/filters.js 시험(보드 2단계): 줄·열 칩, 숨긴 수, 표 한 구간, 부품 열, 근거 접힘. 기대값은 보드 설계서 3.3·7.1 2단계 줄과 filters.js 머리 주석의 view 꼴에서 정한다.
// 표는 지어낸 것만 쓴다(카탈로그 값 아님).
// 공용 사례 표 tests/fixtures/board_filter_cases.json 도 읽는다 — 4단계 Rust 내보내기가 같은 표로 같은 답을 내야 한다(보드 설계서 2.4).
// 실행: node --test crates/pad-app/tests/board_filters.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const F = require(path.join(__dirname, "..", "web", "board", "filters.js"));

const T = { columns: ["구분", "a", "b"], rows: [["가", 1, 2], ["나", 3, 4], ["가", 5, 6], ["다", 7, 8], "깨진 줄"] };

test("줄 칩: 첫 열 값마다 하나(처음 나온 차례), 켠 칩 = 그 값 줄만", () => {
  const tv = F.tableView({}, 0, T);
  assert.deepEqual(tv.chips.map((c) => c.value), ["가", "나", "다"]);
  assert.deepEqual(tv.rows, [0, 1, 2, 3], "배열이 아닌 줄은 뺀다");
  assert.equal(tv.hidden, 0);
  const v = F.toggleRow({}, 0, T, "가");
  assert.deepEqual(v, { rows: [{ table: 0, col: "구분", at: 0, keep: ["가"] }] });
  const tv2 = F.tableView(v, 0, T);
  assert.deepEqual(tv2.rows, [0, 2]);
  assert.equal(tv2.hidden, 2);
  assert.deepEqual(tv2.chips.filter((c) => c.on).map((c) => c.value), ["가"]);
  const v2 = F.toggleRow(v, 0, T, "다");
  assert.deepEqual(F.tableView(v2, 0, T).rows, [0, 2, 3]);
  assert.deepEqual(F.toggleRow(F.toggleRow(v2, 0, T, "가"), 0, T, "다"), {}, "켠 칩을 다 끄면 rows 항목이 없다(= 전부)");
});

test("줄 칩: 다른 표 항목은 그대로, '모두' 는 그 표만 푼다, 원래 view 는 안 바뀐다", () => {
  const base = { rows: [{ table: 1, col: "x", keep: ["q"] }], fold: { evidence: false } };
  const v = F.toggleRow(base, 0, T, "나");
  assert.equal(base.rows.length, 1, "새 view 를 돌려준다");
  assert.equal(v.rows.length, 2);
  assert.deepEqual(v.fold, { evidence: false });
  assert.deepEqual(F.clearRows(v, 0).rows, [{ table: 1, col: "x", keep: ["q"] }]);
  assert.deepEqual(F.clearRows({ rows: [{ table: 0, col: "구분", keep: ["가"] }] }, 0), {});
});

test("줄 칩 열: 저장된 열 이름이 지금 표에 있으면 그 열, 없으면 첫 열 · 열 없는 표는 칩 없음", () => {
  assert.equal(F.chipCol({ rows: [{ table: 0, col: "b", keep: ["2"] }] }, 0, T), 2);
  assert.equal(F.chipCol({ rows: [{ table: 0, col: "없는 열", keep: ["2"] }] }, 0, T), 0);
  assert.deepEqual(F.tableView({ rows: [{ table: 0, col: "b", keep: ["6"] }] }, 0, T).rows, [2], "값은 글로 견준다");
  const empty = F.tableView({}, 0, { columns: [], rows: [[1]] });
  assert.equal(empty.chipCol, -1);
  assert.deepEqual(empty.chips, []);
  assert.deepEqual(F.toggleRow({}, 0, { columns: [], rows: [[1]] }, "1"), {});
});

test("쓴 줄(별표)은 거르기·한 구간과 상관없이 늘 보인다", () => {
  const v = F.toggleRow({}, 0, T, "나");
  assert.deepEqual(F.tableView(v, 0, T, new Set([3])).rows, [1, 3]);
  assert.equal(F.tableView(v, 0, T, new Set([3])).hidden, 2);
  const p = F.pinRow({}, 0, T, 0);
  assert.deepEqual(F.tableView(p, 0, T, new Set([3])).rows, [0, 3]);
  assert.deepEqual(F.tableView(p, 1, T, new Set([2]), [T, T]).rows, [2], "다른 표를 고정하면 이 표는 쓴 줄만");
  assert.equal(F.tableView(p, 1, T, new Set(), [T, T]).pin, "other");
  assert.deepEqual(F.tableView(p, 1, T, new Set(), [T, T]).rows, []);
  assert.equal(F.tableView(p, 1, T).pin, "none", "카드 표를 모르면 다른 표를 가리지 않는다");
});

test("열 칩: 숨긴 열은 view.cols, 마지막 열은 못 숨김, 다 보이면 항목 없음", () => {
  const v = F.toggleCol({}, 0, T, 1);
  assert.deepEqual(v, { cols: [{ table: 0, keep: ["구분", "b"], at: [0, 2] }] });
  assert.deepEqual(F.tableView(v, 0, T).cols, [0, 2]);
  assert.deepEqual(F.tableView(v, 0, T).colChips.map((c) => c.on), [true, false, true]);
  let w = F.toggleCol(v, 0, T, 0);
  w = F.toggleCol(w, 0, T, 2);
  assert.deepEqual(F.tableView(w, 0, T).cols, [2]);
  assert.equal(F.toggleCol(w, 0, T, 2), w, "마지막 남은 열");
  assert.deepEqual(F.toggleCol(F.toggleCol(w, 0, T, 0), 0, T, 1), {}, "다 보이면 cols 가 없다");
  assert.deepEqual(F.tableView({ cols: [{ table: 0, keep: ["없음"] }] }, 0, T).cols, [0, 1, 2], "저장된 열이 지금 표에 없으면 전부");
});

test("표 한 구간: 칸 글로 찾고, 같은 줄을 다시 고르면 풀고, 못 찾으면 전체 + 'lost'", () => {
  const p = F.pinRow({}, 0, T, 2);
  assert.deepEqual(p.pin, { table: 0, row: 2, cells: ["가", "5", "6"] });
  const tv = F.tableView(p, 0, T);
  assert.equal(tv.pin, "here");
  assert.deepEqual(tv.rows, [2]);
  assert.equal(tv.hidden, 3);
  assert.deepEqual(F.pinRow(p, 0, T, 2), {}, "같은 줄 = 풀기");
  assert.equal(F.pinRow(p, 0, T, 0).pin.row, 0, "다른 줄 = 옮기기");
  const moved = { columns: T.columns, rows: [["다", 7, 8], ["가", 5, 6]] };
  assert.equal(F.pinIndex(p, 0, moved), 1, "줄 번호가 바뀌어도 칸이 같으면 찾는다");
  const gone = F.tableView(p, 0, { columns: T.columns, rows: [["가", 9, 9]] });
  assert.equal(gone.pin, "lost");
  assert.deepEqual(gone.rows, [0]);
  assert.deepEqual(F.unpin({ pin: p.pin, fold: { evidence: true } }), { fold: { evidence: true } });
  const z = {};
  assert.equal(F.pinRow(z, 0, T, 4), z, "배열이 아닌 줄은 고정하지 않는다");
});

test("부품 열: facets 차례·단위 먼저, 응답에만 있는 attrs 뒤 · 보일 열 고르기", () => {
  const facets = [{ key: "d", label: "지름", unit: "mm" }, { key: "s", label: "계열" }, { key: "d", label: "겹침" }, "x"];
  const rows = [{ model: "A1", attrs: { s: "A", d: 6, extra: 1 } }];
  const cols = F.partsColumns(facets, rows);
  assert.deepEqual(cols, [{ key: "d", label: "지름 mm" }, { key: "s", label: "계열" }, { key: "extra", label: "extra" }]);
  assert.deepEqual(F.partsVisible({}, cols), ["d", "s", "extra"]);
  const v = F.togglePartsCol({}, cols, "s");
  assert.deepEqual(v.cols, ["d", "extra"]);
  assert.deepEqual(F.partsVisible({ cols: ["없음"] }, cols), ["d", "s", "extra"], "저장된 키가 다 없으면 전부");
  const last = F.togglePartsCol(v, cols, "d");
  assert.deepEqual(F.partsVisible(last, cols), ["extra"]);
  assert.equal(F.togglePartsCol(last, cols, "extra"), last, "마지막 열은 못 숨김");
  assert.equal("cols" in F.togglePartsCol(v, cols, "s"), false, "다 보이면 cols 가 없다");
});

test("근거 접힘: 편람·부품·선정기만, 기본은 접힘, false 만 펼침", () => {
  for (const k of ["handbook", "parts", "selector"]) {
    assert.equal(F.folded({}, k), true, k);
    assert.equal(F.folded({ fold: { evidence: false } }, k), false, k);
  }
  for (const k of ["calc", "memo", "region"]) assert.equal(F.folded({}, k), false, k);
  const v = F.setFolded({ fold: { other: 1 }, pin: null }, false);
  assert.deepEqual(v, { fold: { other: 1, evidence: false }, pin: null });
  assert.deepEqual(F.setFolded(v, true).fold, { other: 1, evidence: true });
  assert.equal(F.folded(F.setFolded({}, true), "handbook"), true);
});

const CASES = require(path.join(__dirname, "fixtures", "board_filter_cases.json")).cases;
test("공용 사례 표(board_filter_cases.json): 보일 줄·숨긴 수·보일 열·한 구간", () => {
  assert.ok(CASES.length >= 10);
  for (const c of CASES) {
    c.tables.forEach((t, n) => {
      const tv = F.tableView(c.view, n, t, new Set(c.used[String(n)] ?? []), c.tables);
      const e = c.expect[n];
      assert.deepEqual({ rows: tv.rows, hidden: tv.hidden, cols: tv.cols, pin: tv.pin }, e, `${c.name} — 표 ${n}`);
    });
  }
});

const STAR_CASES = require(path.join(__dirname, "fixtures", "board_filter_cases.json")).star_cases;
test("공용 사례 표 star_cases: 쓴 줄 스냅숏이 가리키는 줄(스냅숏 하나당 줄 하나) — Rust export::marked_rows 와 같은 답", () => {
  const SV = require(path.join(__dirname, "..", "web", "selectorview.js"));
  assert.ok(STAR_CASES.length >= 6);
  for (const c of STAR_CASES) {
    const ev = SV.evidenceOf({ used: c.used }, c.tables);
    c.tables.forEach((t, n) => assert.deepEqual([...ev.forTable(n, t).rows].sort((a, b) => a - b), c.expect[n], `${c.name} — 표 ${n}`));
  }
});

// 결함 찾기 1회차 1(재현 f1·f4b·f4c): 편람 항목이 바뀌어 표가 달라지면 옛 view 가 새 표의 줄을 다 숨겼다
test("낡은 view: 다른 항목 표에 옛 줄 칩·열·한 구간이 남아도 줄이 다 숨지 않고, 다시 켜면 낡은 값은 버린다", () => {
  const old = { columns: ["Size", "d"], rows: [["M6", 1], ["M8", 2]] };
  let v = F.toggleRow({}, 0, old, "M8");
  v = F.toggleCol(v, 0, old, 1);
  v = F.pinRow(v, 1, { columns: ["k"], rows: [["p"]] }, 0);
  const now = [{ columns: ["Dia.", "x"], rows: [["10", 1], ["12", 2], ["14", 3]] }];
  const tv = F.tableView(v, 0, now[0], new Set(), now);
  assert.deepEqual(tv.rows, [0, 1, 2]);
  assert.deepEqual(tv.cols, [0, 1]);
  assert.equal(tv.pin, "none", "없는 표에 고정한 한 구간은 무시");
  assert.ok(tv.chips.every((c) => !c.on));
  const w = F.toggleRow(v, 0, now[0], "12");
  assert.deepEqual(w.rows, [{ table: 0, col: "Dia.", at: 0, keep: ["12"] }], "옛 열 값은 따라오지 않는다");
  assert.equal(F.filtered(v), true);
  assert.deepEqual(F.clearFilters({ ...v, fold: { evidence: false } }), { fold: { evidence: false } });
  assert.equal(F.filtered({ fold: { evidence: true } }), false);
});

// 결함 찾기 1회차 5(재현 f15): 같은 이름 열이 있는 표에서 열 칩이 먹지 않았다
test("같은 이름 열: 열 칩은 번호로 가른다", () => {
  const t = { columns: ["d", "Fr", "Fr", "m"], rows: [[1, 2, 3, 4]] };
  const v = F.toggleCol({}, 0, t, 2);
  assert.deepEqual(F.tableView(v, 0, t).cols, [0, 1, 3]);
  assert.deepEqual(F.tableView(v, 0, t).colChips.map((c) => c.on), [true, true, false, true]);
  const w = F.toggleCol(v, 0, t, 1);
  assert.deepEqual(F.tableView(w, 0, t).cols, [0, 3]);
  assert.deepEqual(F.toggleCol(w, 0, t, 2).cols, [{ table: 0, keep: ["d", "Fr", "m"], at: [0, 2, 3] }]);
});

// 결함 찾기 1회차 6(재현 f6): 부품 별표 스냅숏은 엔진 값 그대로(반올림은 화면에서만) · compare 로 보낼 별표 형번
test("부품 별표 스냅숏: 칸은 엔진 값 그대로의 글, compare 는 별표 형번(같은 것 한 번, 256바이트·16개 한도)", () => {
  globalThis.padBoardFilters = F;
  const C = require(path.join(__dirname, "..", "web", "board", "cards.js"));
  const cols = F.partsColumns([{ key: "d", label: "지름", unit: "mm" }], []);
  const u = C.partsUsed(cols, { model: "가짜 1", attrs: { d: 0.123456789 } }, 3);
  assert.deepEqual(u, { table: "후보 형번", table_index: 0, row: 3, columns: ["형번", "지름 mm"], cells: ["가짜 1", "0.123456789"] });
  assert.deepEqual(C.partsUsed(cols, { model: "가짜 2", attrs: {} }, 0).cells, ["가짜 2", ""], "값 없음은 빈 글");
  const snap = (m) => ({ table: "후보 형번", table_index: 0, row: 0, columns: ["형번"], cells: [m] });
  const many = Array.from({ length: 20 }, (_, i) => snap(`M${i}`));
  assert.deepEqual(C.compareOf([snap("A"), snap("A"), { table: "다른 표", cells: ["B"] }, snap(""), snap("x".repeat(257))]), ["A"]);
  assert.equal(C.compareOf(many).length, 16);
  assert.equal(C.isPartsUsed(snap("A"), "A"), true);
  assert.equal(C.isPartsUsed(null, "A"), false);
});

// 부품 카드 후보 표(cards.partsPanel)를 작은 가짜 DOM 에 그려 본다 — 결함 찾기 2회차 1·3
class El {
  constructor(tag) { Object.assign(this, { tagName: tag, children: [], attrs: {}, dataset: {}, events: {}, className: "", textContent: "" }); this.classList = { add: (c) => { this.className = `${this.className} ${c}`.trim(); } }; }
  append(...nodes) { for (const n of nodes) this.children.push(typeof n === "string" ? { textContent: n, children: [] } : n); }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
}
const fakeDoc = { createElement: (tag) => new El(tag) };
const textOf = (n) => (n.textContent || "") + n.children.map(textOf).join(" ");
const findAll = (n, ok, out = []) => { if (ok(n)) out.push(n); for (const k of n.children || []) findAll(k, ok, out); return out; };
const partsOn = (stars) => ({ facet() {}, col() {}, star: (u) => stars.push(u), workbench() {}, workbenchState: () => null });

test("부품 별표 줄: 후보 0개여도 조건 밖 compare 줄의 attrs 열로 견준다(거짓 '확인 필요' 없음)", () => {
  globalThis.padBoardFilters = F;
  const C = require(path.join(__dirname, "..", "web", "board", "cards.js"));
  const facets = [{ key: "d", label: "d", type: "number" }];
  const u = { table: "후보 형번", table_index: 0, row: 0, columns: ["형번", "d", "L"], cells: ["가짜 S1", "1.5", "20"] };
  const wb = { rows: [], compare: [{ model: "가짜 S1", in: false, row: { model: "가짜 S1", attrs: { d: 1.5, L: 20 } } }] };
  const box = C.partsPanel(fakeDoc, { wb, error: "" }, { facets }, {}, [u], new Set(), partsOn([]));
  const tr = findAll(box, (n) => n.tagName === "tr" && n.dataset?.model === "가짜 S1");
  assert.equal(tr.length, 1);
  assert.ok(/조건 밖/.test(textOf(tr[0])) && !/확인 필요/.test(textOf(tr[0])), textOf(tr[0]));
  const changed = { ...wb, compare: [{ ...wb.compare[0], row: { model: "가짜 S1", attrs: { d: 1.5, L: 25 } } }] };
  assert.ok(/확인 필요/.test(textOf(C.partsPanel(fakeDoc, { wb: changed, error: "" }, { facets }, {}, [u], new Set(), partsOn([])))), "값이 다르면 확인 필요");
});

test("부품 별표 줄: 후보를 못 받아도(STALE_INPUT) 쓴 줄 스냅숏으로 그리고 거기서 뺄 수 있다 · 다시 받다 실패하면 앞 후보를 둔다", () => {
  const C = require(path.join(__dirname, "..", "web", "board", "cards.js"));
  const u = { table: "후보 형번", table_index: 0, row: 0, columns: ["형번", "d"], cells: ["가짜 S1", "1.5"] };
  const stars = [];
  const box = C.partsPanel(fakeDoc, { wb: null, error: "STALE_INPUT: 가짜" }, { facets: [] }, {}, [u], new Set(), partsOn(stars));
  assert.ok(/후보를 구하지 못했습니다: STALE_INPUT/.test(textOf(box)));
  const tr = findAll(box, (n) => n.tagName === "tr" && n.dataset?.model === "가짜 S1")[0];
  assert.ok(tr && /확인 필요/.test(textOf(tr)) && /1\.5/.test(textOf(tr)), tr && textOf(tr));
  const star = findAll(tr, (n) => n.tagName === "button")[0];
  assert.ok(/on/.test(star.className));
  star.events.click[0]();
  assert.deepEqual(stars, [u]);
  assert.equal(findAll(C.partsPanel(fakeDoc, { wb: null, error: "" }, { facets: [] }, {}, [], new Set(), partsOn([])), (n) => n.tagName === "table").length, 0, "별표가 없으면 표 없음");
  const wb = { rows: [{ model: "가짜 S2", attrs: { d: 2 } }], total: 1, left: 1 };
  const kept = C.partsPanel(fakeDoc, { wb, error: "STALE_INPUT: 가짜" }, { facets: [] }, {}, [], new Set(), partsOn([]));
  assert.ok(/앞서 받은 후보/.test(textOf(kept)) && findAll(kept, (n) => n.dataset?.model === "가짜 S2").length === 1);
});

const NUM_SHOW = require(path.join(__dirname, "fixtures", "board_filter_cases.json")).num_show_cases.cases;
test("공용 사례 표 num_show_cases: 판정 표 계산 열 칸 글 — Rust export::screen_calc_cell 과 같은 답", () => {
  const SV = require(path.join(__dirname, "..", "web", "selectorview.js"));
  for (const c of NUM_SHOW) assert.equal(SV.calcCell(c.cell), c.text, JSON.stringify(c.cell));
});

test("edge: 접힌 채 정한 높이 표시(fold.sized)는 접힘·다른 보기 값과 따로 남는다", () => {
  assert.equal(F.sized({}), false);
  assert.equal(F.sized({ fold: { evidence: true } }), false, "옛 판은 내용 높이 그대로");
  const v = F.setSized({ fold: { other: 1 }, pin: null });
  assert.deepEqual(v, { fold: { other: 1, sized: true }, pin: null });
  assert.equal(F.folded(v, "selector"), true, "크기를 바꿔도 접힌 채");
  assert.deepEqual(F.setFolded(v, false).fold, { other: 1, sized: true, evidence: false });
});
