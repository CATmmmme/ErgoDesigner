// 작업대 '들어갈 자리' 도식 논리 시험(R0716 ③-7): 끌기 → 입력 값 · 되돌리기 한 번 · 끼임 판정 표시 · 키보드. DOM 없음 — 화면은 wb_shots.mjs 장면 22 가 실제 브라우저로 본다.
// 실행: node --test crates/pad-app/tests/fit_view.test.js   자료는 지어낸 것이다(형번·수치는 시험용 값).
const test = require("node:test");
const assert = require("node:assert/strict");
const fit = require("../web/workbench/fit_view.js");

const TOOL = { id: "demo", inputs: [{ key: "hole_dia_mm", value: 20 }, { key: "rod_dia_mm", value: 0 }, { key: "install_length_mm", value: 0 }, { key: "work_length_mm", value: 40 }] };

test("켜는 조건은 입력 키 넷이 다 있는 것(도구 id 를 보지 않는다)", () => {
  assert.equal(fit.has(TOOL), true);
  assert.equal(fit.has({ id: "spring", inputs: TOOL.inputs.slice(1) }), false);
  assert.equal(fit.has(null), false);
});

test("값 읽기: 핀 > 도구 기본값, 0 은 입력 안 함, 식은 끌지 못하는 값", () => {
  const defaults = Object.fromEntries(TOOL.inputs.map((i) => [i.key, i.value]));
  const v = fit.values({ rod_dia_mm: "8 mm", install_length_mm: "L_free" }, defaults);
  assert.deepEqual([v.hole.src, v.hole.v], ["default", 20]);
  assert.deepEqual([v.rod.src, v.rod.v], ["pin", 8]);
  assert.equal(v.h1.src, "expr");
  assert.deepEqual([v.h2.src, v.h2.v], ["default", 40]);
  assert.equal(fit.values({ work_length_mm: "0" }, defaults).h2.src, "none");
  assert.equal(fit.values({}, defaults).rod.src, "none");
});

test("끌기: 가운데 축 거리의 두 배가 지름, 바닥에서의 높이가 길이(0.5 mm 눈금)", () => {
  const lay = fit.layout(fit.values({}, { hole_dia_mm: 20, rod_dia_mm: 0, install_length_mm: 0, work_length_mm: 40 }), null);
  assert.equal(fit.valueAt("hole", lay, lay.cx + 5 * lay.s, 0), 10);
  assert.equal(fit.valueAt("hole", lay, lay.cx - 5.1 * lay.s, 0), 10); // 왼쪽도 같은 지름
  assert.equal(fit.valueAt("h2", lay, 0, lay.base - 12.3 * lay.s), 12.5);
  assert.equal(fit.valueAt("h1", lay, 0, lay.base + 30), 0); // 바닥 아래는 0 에서 멈춤
});

function harness(start) {
  const vals = { ...start };
  const log = { preview: [], commit: [], undo: [] }; // undo = 문서 되돌리기 한 번의 값(commit 마다 한 칸)
  const ctl = fit.controller({
    get: (r) => vals[r],
    preview: (r, v) => log.preview.push([r, v]),
    commit: (r, v) => { log.undo.push({ r, before: vals[r] }); vals[r] = v; log.commit.push([r, v]); },
  });
  return { ctl, vals, log };
}

test("끌기 중엔 미리 보기만, 놓을 때 commit 한 번 = 되돌리기 한 번", () => {
  const { ctl, vals, log } = harness({ h1: 0, h2: 40 });
  const lay = fit.layout(fit.values({}, { hole_dia_mm: 20, rod_dia_mm: 0, install_length_mm: 0, work_length_mm: 40 }), null);
  ctl.begin("h2", lay);
  for (const mm of [38, 35, 31.2, 30.1]) ctl.move(0, lay.base - mm * lay.s);
  assert.equal(log.commit.length, 0, "끄는 동안 입력은 안 바뀐다");
  assert.ok(log.preview.length >= 3);
  assert.equal(vals.h2, 40);
  assert.equal(ctl.end(), true);
  assert.deepEqual(log.commit, [["h2", 30]]);
  assert.equal(log.undo.length, 1);
  assert.equal(log.undo[0].before, 40); // 한 번 되돌리면 끌기 전 값
  assert.equal(ctl.end(), false); // 두 번 놓아도 더 넣지 않는다
});

test("움직이지 않고 놓으면 commit 없음, 취소하면 미리 보기를 걷는다", () => {
  const { ctl, log } = harness({ h2: 40 });
  const lay = fit.layout(fit.values({}, {}), null);
  ctl.begin("h2", lay);
  assert.equal(ctl.end(), false);
  ctl.begin("h2", lay);
  ctl.move(0, lay.base - 20 * lay.s);
  ctl.cancel();
  assert.deepEqual(log.preview.at(-1), ["h2", null]);
  assert.equal(log.commit.length, 0);
});

test("키보드: 화살표 0.5 mm, Shift 5 mm, 위·오른쪽 +, 아래·왼쪽 −, 다른 키는 무시", () => {
  const { ctl, vals, log } = harness({ hole: 20, h1: 30 });
  assert.equal(ctl.key("hole", { key: "ArrowRight" }), true);
  assert.equal(vals.hole, 20.5);
  ctl.key("h1", { key: "ArrowDown", shiftKey: true });
  assert.equal(vals.h1, 25);
  ctl.key("h1", { key: "ArrowLeft" });
  assert.equal(vals.h1, 24.5);
  assert.equal(ctl.key("h1", { key: "a" }), false);
  assert.equal(log.commit.length, 3);
  const z = harness({ h1: 0.2 });
  z.ctl.key("h1", { key: "ArrowDown", shiftKey: true });
  assert.equal(z.vals.h1, 0); // 음수로 가지 않는다
});

test("끼임 판정은 응답의 검토 칸(fit·travel) 그대로 — 안 본 칸·응답 없음은 표시 없음", () => {
  assert.deepEqual(fit.judge({ checks: { fit: { status: "fail", text: "x" }, travel: { status: "pass" } } }), { fit: "fail", travel: "pass" });
  assert.deepEqual(fit.judge({ checks: { fit: { status: "skipped" } } }), { fit: null, travel: null });
  assert.deepEqual(fit.judge(null), { fit: null, travel: null });
});

test("배치: 줄의 자유 길이 L 이 눈금 범위를 넓히고, 응답에 없는 값은 쓰지 않는다", () => {
  const vals = fit.values({}, {});
  const base = fit.layout(vals, null);
  const big = fit.layout(vals, { attrs: { L: 200 } });
  assert.equal(base.L, 0);
  assert.equal(big.L, 200);
  assert.ok(big.s < base.s);
  assert.equal(fit.layout(vals, { attrs: { L: null } }).L, 0);
});

test("③-8 스프링 치수: OD·ID·Hs 는 유한한 양수만 쓰고 없는 것은 이름으로 알린다", () => {
  const e = fit.extent({ attrs: { L: 80, OD: 16, ID: 10, Hs: 59.3 } });
  assert.deepEqual([e.od, e.id, e.hs, e.missing], [16, 10, 59.3, []]);
  const none = fit.extent({ attrs: { L: 80, OD: null, ID: 0, Hs: "x" } });
  assert.deepEqual([none.od, none.id, none.hs], [0, 0, 0]);
  assert.deepEqual(none.missing, ["바깥지름", "안지름", "밀착 길이"]);
  assert.deepEqual(fit.extent(null).missing, ["바깥지름", "안지름", "밀착 길이"]);
  assert.deepEqual(fit.extent({ attrs: { OD: 16, ID: 10 } }).missing, ["밀착 길이"]);
});

test("③-8 배치: 바깥지름이 크면 가로 눈금이 넓어져 스프링이 도식 안에 들어간다", () => {
  const vals = fit.values({}, { hole_dia_mm: 20 });
  const plain = fit.layout(vals, { attrs: { L: 50 } });
  const wide = fit.layout(vals, { attrs: { L: 50, OD: 80, ID: 76, Hs: 20 } });
  assert.ok(wide.s < plain.s, "가로 80 mm 스프링이 들어가도록 눈금이 줄어든다");
  assert.ok((80 * wide.s) / 2 <= (280 - 48 - 36) / 2 + 1e-9, "바깥 반폭이 도식 안");
  assert.equal(wide.ext.hs, 20);
  assert.equal(plain.ext.od, 0);
});

test("③-8 잡을 자리: 화면에서 지름이 44px 이상이 되게(작게 그려지면 더 크게, 확대돼도 상한)", () => {
  const dia = (scale) => 2 * fit.hitRadius(scale) * scale;
  assert.ok(dia(1) >= 44 && dia(0.8) >= 44 && dia(1.21) >= 44 - 1e-9, "표준 폭에서 44px 이상");
  assert.equal(fit.hitRadius(0), 22); // 크기를 모르면 1 배로 본다
  assert.equal(fit.HIT, 44);
});

test("③-8 잡을 자리가 겹치면 눌린 자리에서 가장 가까운 손잡이를 잡는다(식으로 넣은 값은 뺀다)", () => {
  const pos = { hole: { x: 100, y: 30 }, rod: { x: 70, y: 74 }, h1: { x: 88, y: 20 }, h2: { x: 88, y: 120 } };
  const vals = fit.values({}, { hole_dia_mm: 20, rod_dia_mm: 8, install_length_mm: 30, work_length_mm: 40 });
  assert.equal(fit.nearestRole({ x: 100, y: 30 }, pos, vals), "hole", "구멍 손잡이 한가운데는 위에 겹친 H1 이 아니라 구멍");
  assert.equal(fit.nearestRole({ x: 90, y: 22 }, pos, vals), "h1");
  assert.equal(fit.nearestRole({ x: 90, y: 118 }, pos, vals), "h2");
  const expr = fit.values({ install_length_mm: "Lfree" }, { hole_dia_mm: 20 });
  assert.equal(fit.nearestRole({ x: 88, y: 20 }, pos, expr), "hole", "H1 을 식으로 넣었으면 후보에서 빠진다");
  assert.equal(fit.nearestRole({ x: 0, y: 0 }, {}, vals), null);
});
