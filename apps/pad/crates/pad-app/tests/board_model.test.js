// web/board/board_model.js 시험(보드 1단계): 판 읽기·불변식·board_patch·읽는 순서·보는 자리. 기대값은 보드 설계서 2.2·2.4·2.6 과 Rust `pad_file::board::band_order` 에서 정한다.
// 실행: node --test crates/pad-app/tests/board_model.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const M = require(path.join(__dirname, "..", "web", "board", "board_model.js"));

const card = (id, x, y, w = 300, h = 200, extra = {}) => ({ id, type: "card", kind: "memo", x, y, width: w, height: h, regions: [], ...extra });

test("판 읽기: 카드·묶음·선, 영역 주인, 판 없음", () => {
  assert.equal(M.read(null), null);
  assert.equal(M.read("x"), null);
  const m = M.read({ v: 1, nodes: [card("c1", 0, 0, 300, 200, { regions: ["r1", "r2"], kind: "selector", future: 7 }), { id: "g1", type: "group", label: "축", x: -10, y: -10, width: 900, height: 600 }, { id: "n1", type: "text" }], edges: [{ id: "e1" }, 3] });
  assert.equal(m.cards.length, 1);
  assert.equal(m.groups.length, 1);
  assert.equal(m.groups[0].label, "축");
  assert.equal(m.edges.length, 1, "id 없는 선은 그리지 않는다");
  assert.equal(m.owner.get("r2"), "c1");
  assert.equal(m.cards[0].kind, "selector");
  assert.equal(m.cards[0].raw.future, 7, "모르는 키를 지닌 원본 노드");
  assert.deepEqual(m.problems, []);
});

test("판 읽기: 불변식 — 영역은 먼저 온 카드 하나에만, 겹친 id·모르는 종류", () => {
  const m = M.read({ v: 1, nodes: [card("c1", 0, 0, 300, 200, { regions: ["r1"] }), card("c2", 400, 0, 300, 200, { regions: ["r1", "r2"], kind: "모름" }), card("c1", 9, 9)], edges: [] });
  assert.equal(m.cards.length, 2);
  assert.equal(m.owner.get("r1"), "c1");
  assert.deepEqual(m.cards[1].regions, ["r2"]);
  assert.equal(m.cards[1].kind, "region", "모르는 종류는 '그 밖' 카드로 그린다");
  assert.equal(m.problems.length, 2);
  assert.deepEqual(M.loose(m, ["r1", "r2", "r3"]), ["r3"]);
  assert.equal(M.titleOf(m.cards[0]), "메모");
  assert.equal(M.titleOf({ ...m.cards[0], title: "축 하중" }), "축 하중");
});

test("board_patch: 원본 노드를 통째로 보내고 좌표·크기는 정수", () => {
  const m = M.read({ v: 1, nodes: [card("c1", 0, 0, 300, 200, { regions: ["r1"], view: { fold: { evidence: true } } })], edges: [] });
  const op = M.patchCard(m.cards[0], { x: 10.6, y: -3.2 });
  assert.equal(op.op, "board_patch");
  assert.deepEqual(op.nodes.c1, { id: "c1", type: "card", kind: "memo", x: 11, y: -3, width: 300, height: 200, regions: ["r1"], view: { fold: { evidence: true } } });
  assert.equal(m.cards[0].raw.x, 0, "원본은 바꾸지 않는다");
  const moves = M.patchMoves([{ card: m.cards[0], x: 5, y: 6 }]);
  assert.deepEqual([moves.nodes.c1.x, moves.nodes.c1.y, moves.nodes.c1.regions], [5, 6, ["r1"]]);
  assert.deepEqual(M.clampSize(10, 500.4), [M.MIN_W, 500]);
});

test("읽는 순서: 위→아래, 같은 띠(첫 카드 높이 절반 안)는 왼쪽부터 — Rust band_order 와 같다", () => {
  const cards = [card("c3", 500, 90, 300, 200), card("c1", 0, 0, 300, 200), card("c2", 400, 0, 300, 200), card("c4", 0, 400, 300, 100), card("c5", 0, 1000)];
  assert.deepEqual(M.readingOrder(cards).map((c) => c.id), ["c1", "c2", "c3", "c4", "c5"]);
  // 띠 머리 높이 절반(100) 이상 내려오면 새 띠
  assert.deepEqual(M.readingOrder([card("a", 500, 100), card("b", 0, 0)]).map((c) => c.id), ["b", "a"]);
  assert.deepEqual(M.readingOrder([card("a", 0, 99), card("b", 500, 0)]).map((c) => c.id), ["a", "b"], "같은 띠는 왼쪽부터");
  assert.deepEqual(M.readingOrder([card("c2", 0, 0), card("c1", 0, 0)]).map((c) => c.id), ["c1", "c2"], "같은 자리는 id");
});

test("겹침·빈자리: 새 카드는 겹치지 않는 자리로 비킨다", () => {
  const cards = [card("c1", 0, 0, 300, 200), card("c2", 280, 100, 100, 100)];
  assert.deepEqual(M.overlaps(cards), [["c1", "c2"]]);
  assert.deepEqual(M.overlaps([card("a", 0, 0, 100, 100), card("b", 100, 0, 100, 100)]), [], "변이 닿기만 하면 겹침이 아니다");
  const spot = M.freeSpot(cards, 260, 160, { x: 0, y: 0 });
  const box = { id: "new", x: spot.x, y: spot.y, width: 260, height: 160 };
  assert.deepEqual(M.overlaps([...cards, box]).filter((p) => p.includes("new")), []);
  assert.deepEqual(M.freeSpot([], 100, 100, { x: 7.4, y: 8 }), { x: 7, y: 8 });
});

test("보는 자리: 맞춰 보기·배율 고정점·보이는 카드", () => {
  const cards = [card("c1", 0, 0, 1000, 500), card("c2", 2000, 1000, 100, 100)];
  const v = M.fit(cards, 1050, 600, 25);
  assert.ok(v.scale > 0 && v.scale <= 1);
  // 감싼 상자가 화면 안
  const b = M.bounds(cards);
  const sx0 = (b.x - v.x) * v.scale, sx1 = (b.x + b.width - v.x) * v.scale;
  const sy0 = (b.y - v.y) * v.scale, sy1 = (b.y + b.height - v.y) * v.scale;
  assert.ok(sx0 >= 0 && sx1 <= 1050 + 1e-9 && sy0 >= 0 && sy1 <= 600 + 1e-9, JSON.stringify({ sx0, sx1, sy0, sy1 }));
  assert.deepEqual(M.fit([card("a", 0, 0, 100, 100)], 1000, 800).scale, 1, "작은 판은 키우지 않는다");
  const z = M.zoomAt({ x: 100, y: 50, scale: 1 }, 200, 100, 2);
  const before = M.toWorld({ x: 100, y: 50, scale: 1 }, 200, 100), after = M.toWorld(z, 200, 100);
  assert.deepEqual(before, after, "누른 점은 배율이 바뀌어도 같은 판 점");
  assert.equal(M.zoomAt({ x: 0, y: 0, scale: 1 }, 0, 0, 99).scale, M.MAX_SCALE);
  assert.deepEqual(M.visible(cards, { x: 0, y: 0, scale: 1 }, 800, 600).map((c) => c.id), ["c1"]);
  assert.deepEqual(M.visible(cards, { x: 0, y: 0, scale: 1 }, 800, 600, 1300).map((c) => c.id), ["c1", "c2"]);
});

test("add_card: 편람은 카드 열쇠 핀에 항목 id(따옴표 글), 메모는 기본 영역", () => {
  const h = M.addCardOp("handbook", { x: 10.2, y: 20 }, { tool: "designbook", pin: "card", entry: "bolt_torque" });
  assert.deepEqual(h, { op: "add_card", kind: "handbook", x: 10, y: 20, width: 360, height: 300, regions: [{ kind: "selector", tool_id: "designbook", inputs: [{ pin: "card", text: "\"bolt_torque\"" }] }] });
  assert.deepEqual(M.addCardOp("memo", { x: 0, y: 0 }), { op: "add_card", kind: "memo", x: 0, y: 0, width: 260, height: 160 });
  assert.deepEqual(M.addCardOp("selector", { x: 0, y: 0 }, { tool: "lmguide" }).regions, [{ kind: "selector", tool_id: "lmguide", inputs: [] }]);
  assert.throws(() => M.addCardOp("parts", { x: 0, y: 0 }));
  assert.ok(M.CARD_KINDS.every((k) => k in M.KIND_LABEL));
});

test("판에서 영역 넣기(결함 찾기 1회차 4): 카드에 든 영역 뒤면 그 카드에 붙이고, 아니면 새 카드 하나", () => {
  const model = M.read({ v: 1, nodes: [{ id: "c1", type: "card", kind: "calc", x: 0, y: 0, width: 300, height: 180, regions: ["r1", "r2"] }], edges: [] });
  assert.deepEqual(M.routeInsert(model, { op: "insert_region", after: "r1" }, { x: 0, y: 0 }, "calc"), { op: "insert_region", after: "r1", card: "c1" });
  assert.deepEqual(M.routeInsert(model, { op: "insert_region", below: "r2", kind: "text" }, { x: 0, y: 0 }, "memo"), { op: "insert_region", below: "r2", kind: "text", card: "c1" });
  // 고른 영역이 없거나(부품·설계북 창) 카드 밖 영역이면 보이는 자리에 새 카드
  assert.deepEqual(M.routeInsert(model, { op: "insert_region", kind: "selector", tool_id: "lm" }, { x: 10.4, y: 20.6 }, "parts"),
    { op: "add_card", kind: "parts", x: 10, y: 21, width: 420, height: 280, regions: [{ kind: "selector", tool_id: "lm" }] });
  assert.equal(M.routeInsert(model, { op: "insert_region", after: "rX", kind: "cite", spec: { a: 1 } }, { x: 0, y: 0 }, "cite").op, "add_card");
  assert.deepEqual(M.routeInsert(model, { op: "insert_region", after: null }, { x: 0, y: 0 }, "calc").regions, [{}]);
  const kinds = { isPick: (t) => t === "lm", isBook: (t) => t === "designbook" };
  assert.deepEqual(
    [{ kind: "selector", tool_id: "lm" }, { kind: "selector", tool_id: "designbook" }, { kind: "selector", tool_id: "bolt" }, {}, { kind: "text" }, { kind: "cite" }, { kind: "mechanism" }].map((o) => M.cardKindOf(o, kinds)),
    ["parts", "handbook", "selector", "calc", "memo", "cite", "region"],
  );
});

// ---- 2단계: 선(값 선·pick 선)과 끝점 ----
test("값 선: 정의한 카드 → 읽는 카드, 같은 짝은 하나, 같은 카드 안·카드 밖·두 번 정의는 선 없음", () => {
  const m = M.read({ v: 1, nodes: [card("c1", 0, 0, 300, 200, { regions: ["r1"], kind: "parts" }), card("c2", 400, 0, 300, 200, { regions: ["r2", "r3"], kind: "calc" }), card("c3", 0, 400, 300, 200, { regions: ["r4"], kind: "calc" }), card("c4", 400, 400, 300, 200, { regions: ["r5"], kind: "calc" })], edges: [] });
  const names = new Map([
    ["r1", { defines: ["r1"], reads: [] }], // 셀렉터 영역: 결과 이름 = 영역 id
    ["r2", { defines: ["F"], reads: ["r1"] }],
    ["r3", { defines: ["G"], reads: ["F", "r1"] }], // 같은 카드 안 F 는 선 없음, r1 은 c1→c2 에 합침
    ["r4", { defines: ["H", "X"], reads: ["G", "F", "없는 이름"] }],
    ["r5", { defines: ["X"], reads: ["X2"] }],
    ["r9", { defines: ["Y"], reads: ["r1"] }], // 판에 없는 영역
    ["r6", { defines: [], reads: ["X"] }],
  ]);
  assert.deepEqual(M.valueLinks(m, names), [{ from: "c1", to: "c2", names: ["r1"] }, { from: "c2", to: "c3", names: ["F", "G"] }]);
  names.set("r5", { defines: ["Z"], reads: ["X"] });
  assert.deepEqual(M.valueLinks(m, names).map((l) => `${l.from}>${l.to}`), ["c1>c2", "c2>c3", "c3>c4"]);
  names.set("r2", { defines: ["F", "X"], reads: ["r1"] }); // X 를 두 카드가 정의 → 엔진 오류, 선 없음
  assert.deepEqual(M.valueLinks(m, names).map((l) => `${l.from}>${l.to}`), ["c1>c2", "c2>c3"]);
  assert.deepEqual(M.valueLinks(null, names), []);
});

test("pick 선: 판에 있는 선정기→부품 선만, 잇기 후보는 같은 도구·안 이은 것·가까운 차례, 잇기·풀기 op", () => {
  const nodes = [card("s1", 0, 0, 300, 200, { kind: "selector", regions: ["r1"] }), card("p1", 1000, 0, 300, 200, { kind: "parts", regions: ["r2"] }), card("p2", 400, 0, 300, 200, { kind: "parts", regions: ["r3"] }), card("p3", 400, 300, 300, 200, { kind: "parts", regions: ["r4"] })];
  const tool = { r1: "act", r2: "act", r3: "act", r4: "ball" };
  const toolOf = (c) => tool[c.regions[0]];
  let m = M.read({ v: 1, nodes, edges: [{ id: "e3", fromNode: "s1", toNode: "p1", kind: "pick" }, { id: "e4", fromNode: "s1", toNode: "없음", kind: "pick" }, { id: "x", fromNode: "s1", toNode: "p2" }] });
  assert.deepEqual(M.pickLinks(m), [{ id: "e3", from: "s1", to: "p1" }], "끝이 없는 선·종류 없는 선은 뺀다");
  assert.deepEqual(M.pickTargets(m, m.cards[0], toolOf).map((c) => c.id), ["p2"], "이은 p1·다른 도구 p3 는 빠진다");
  assert.deepEqual(M.pickTargets(m, m.cards[1], toolOf), [], "선정기 카드만");
  m = M.read({ v: 1, nodes, edges: [] });
  assert.deepEqual(M.pickTargets(m, m.cards[0], toolOf).map((c) => c.id), ["p2", "p1"]);
  assert.equal(M.edgeId(M.read({ v: 1, nodes, edges: [{ id: "e3", fromNode: "s1", toNode: "p1", kind: "pick" }, { id: "e10", fromNode: "s1", toNode: "p2" }] })), "e11");
  const op = M.linkOp(m, m.cards[0], m.cards[2]);
  assert.deepEqual(op, { op: "board_patch", edges: { e1: { id: "e1", fromNode: "s1", toNode: "p2", fromSide: "right", toSide: "left", kind: "pick" } } });
  assert.deepEqual(M.unlinkOp(["e1", "e2"]), { op: "board_patch", edges: { e1: null, e2: null } });
});

test("끝점·변·곡선: 노트 jsoncanvas 와 같은 꼴, 줄 높이는 상자 안으로", () => {
  const a = { x: 0, y: 0, width: 200, height: 100 }, b = { x: 400, y: 0, width: 200, height: 100 }, c = { x: 0, y: 400, width: 200, height: 100 };
  assert.deepEqual(M.anchor(a, "right"), { x: 200, y: 50 });
  assert.deepEqual(M.anchor(a, "left", 80), { x: 0, y: 80 });
  assert.deepEqual(M.anchor(a, "left", 500), { x: 0, y: 100 }, "줄이 상자 밖이면 가장자리");
  assert.deepEqual(M.anchor(a, "top"), { x: 100, y: 0 });
  assert.deepEqual(M.anchor(a, "bottom"), { x: 100, y: 100 });
  assert.equal(M.nearestSide(a, { x: 1000, y: 50 }), "right");
  assert.deepEqual(M.autoSides(a, b), ["right", "left"]);
  assert.deepEqual(M.autoSides(b, a), ["left", "right"]);
  assert.deepEqual(M.autoSides(a, c), ["bottom", "top"]);
  assert.equal(M.wirePath({ x: 200, y: 50 }, "right", { x: 400, y: 50 }, "left"), "M200 50 C 266.7 50, 333.3 50, 400 50");
  assert.equal(M.wirePath({ x: 0, y: 0 }, "bottom", { x: 0, y: 30 }, "top"), "M0 0 C 0 40, 0 -10, 0 30", "가까우면 휘는 길이 최소 40");
});

test("판 읽기: 카드 view(2단계 거르기·접힘)는 객체만, 없으면 빈 객체 · board_patch 는 view 를 그대로 싣는다", () => {
  const m = M.read({ v: 1, nodes: [card("c1", 0, 0, 300, 200, { view: { fold: { evidence: false } } }), card("c2", 400, 0, 300, 200, { view: [1] })], edges: [] });
  assert.deepEqual(m.cards[0].view, { fold: { evidence: false } });
  assert.deepEqual(m.cards[1].view, {});
  const op = M.patchCard(m.cards[0], { view: { pin: { table: 0, row: 1, cells: ["a"] } } });
  assert.deepEqual(op.nodes.c1.view, { pin: { table: 0, row: 1, cells: ["a"] } });
});
