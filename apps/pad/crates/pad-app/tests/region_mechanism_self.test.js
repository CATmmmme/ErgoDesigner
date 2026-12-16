// web/regions/mechanism.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_mechanism_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/mechanism.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { check, makeSpec, rows, sourceText, handoffOp, resultBox, def, states, MECHANISMS } = mod;
class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", hidden: false, disabled: false });
  }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute(k, v) { this.attrs[k] = v; }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  fire(name, ev = {}) { for (const fn of this.events[name] || []) fn(ev); }
  focus() { this.ownerDocument.focused = this; }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document = { focused: null, createElement(tag) { return new Element(tag, this); }, createElementNS(_, tag) { return new Element(tag, this); } };
const flat = (n) => n.textContent + n.children.map(flat).join("");
const find = (n, tag) => [n.tagName === tag ? n : null, ...n.children.flatMap((c) => find(c, tag))].filter(Boolean);
// 인쇄 예제 4-1(교재 p.194~195) 값: 갈래 plus 에서 커플러 20.30°, 로커 57.33°. 가짜 엔진 응답의 모양은 docs/mechanism_calc.md.
const SRC = { author: "Robert L. Norton", book: "Design of Machinery", edition: "6", year: 2020, pages: "191-195", equations: "(4.6a,b), (4.8a,c)", publisher: "McGraw-Hill", note: "" };
const fourBar = (extra = {}) => ({
  ok: true, mechanism: "four_bar", input: { ground_mm: 100, crank_mm: 40, coupler_mm: 120, rocker_mm: 80, theta_deg: 40, branch: "plus" },
  values: [{ key: "coupler_angle_deg", unit: "deg", value: 20.3 }, { key: "rocker_angle_deg", unit: "deg", value: 57.33 }, { key: "transmission_angle_deg", unit: "deg", value: 37.03 }, { key: "grashof", unit: "text", value: "grashof" }],
  source: { coupler_angle_deg: SRC, rocker_angle_deg: SRC, transmission_angle_deg: { ...SRC, pages: "209", equations: "(4.32)" }, grashof: { ...SRC, pages: "56-57", equations: "(2.8)", note: "등호는 change_point" } },
  notes: ["Grashof 판정은 링크 길이의 분류입니다."], ...extra,
});
const slider = () => ({
  ok: true, mechanism: "slider_crank", input: { crank_mm: 40, rod_mm: 120, offset_mm: -20, theta_deg: 60, branch: "open" },
  values: [{ key: "position_mm", unit: "mm", value: 126.84 }, { key: "rod_angle_deg", unit: "deg", value: 152.91 }],
  source: { position_mm: { ...SRC, pages: "196-198", equations: "(4.14)~(4.17)" }, rod_angle_deg: { ...SRC, pages: "196-198", equations: "(4.14)~(4.17)" } }, notes: [],
});
const setup = (spec = { kind: "four_bar", params: { crank_mm: "40 mm" } }, result, edit) => {
  const ops = [];
  const row = { view: { id: "m1", kind: "mechanism", spec }, body: document.createElement("div"), result: result && { mechanism: result }, edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }) };
  def.draw(row);
  return { row, s: states.get(row), ops };
};
const MF = require("../web/regions/mechanism_figure.js");
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const gearReport = (stages) => ({ ok: true, mechanism: "gear_train", input: { stages }, values: [{ key: "speed_ratio", unit: "", value: 0.0667 }], source: {}, notes: [] });

test("golden 4-1: 4절 링크 자세가 링크 길이를 지키고 기하 맞춤이 엔진 로커각과 같다(인쇄 0.01° 오차 안)", () => {
  const m = MF.model("four_bar", "quantitative", fourBar());
  const { B, C } = MF.poseAt(m, 40);
  assert.ok(Math.abs(dist([0, 0], B) - 40) < 1e-9);
  assert.ok(Math.abs(dist([100, 0], C) - 80) < 1e-9);
  assert.ok(Math.abs(dist(B, C) - 120) < 0.05); // 교재 인쇄값 57.33° 반올림 때문에 0.014 mm 남는다
  const fit = MF.fourBarPose(m.input, 40, m.sign);
  assert.ok(dist(fit.C, C) < 0.05, "화면용 맞춤이 엔진 자세와 어긋남");
  assert.equal(MF.poseAt(m, 40.0001) !== null, true);
});
test("golden 4-2: 슬라이더 자세 — 슬라이더 위치가 엔진 숫자 그대로, 맞춤도 같은 값", () => {
  const m = MF.model("slider_crank", "quantitative", slider());
  const { B, S } = MF.poseAt(m, 60);
  assert.ok(Math.abs(B[0] - 20) < 1e-9 && Math.abs(B[1] - 40 * Math.sin(Math.PI / 3)) < 1e-9);
  assert.deepEqual(S, [126.84, -20]);
  assert.ok(dist(B, S) - 120 < 0.5 && Math.abs(dist(B, S) - 120) < 0.5); // 예제 4-2 인쇄 두 자리
  assert.ok(Math.abs(MF.sliderPose(m.input, 60, m.sign).S[0] - 126.84) < 0.05);
});
test("기어열 도식: 맞물림 중심 거리·같은 축 연결·내접은 반지름 차, 회전비는 잇수비", () => {
  const stages = [{ driver_teeth: 14, driven_teeth: 84, mesh: "external" }, { driver_teeth: 14, driven_teeth: 70, mesh: "internal" }];
  const m = MF.model("gear_train", "quantitative", gearReport(stages));
  assert.deepEqual(m.gears.map((g) => [...g.c, g.teeth]), [[0, 0, 14], [98, 0, 84], [98, 0, 14], [98, 56, 70]]);
  assert.deepEqual(m.gears.map((g) => g.ring), [false, false, false, true]);
  const a0 = MF.gearAngles(stages, 0), a1 = MF.gearAngles(stages, 84);
  const d = a1.map((v, i) => (v - a0[i]) / (84 * Math.PI / 180));
  assert.ok(Math.abs(d[0] - 1) < 1e-9 && Math.abs(d[1] + 14 / 84) < 1e-9 && d[2] === d[1]);
  assert.ok(Math.abs(d[3] - d[2] * 14 / 70) < 1e-9); // 내접은 같은 방향
  assert.ok(MF.svgOf(m, 10).length > 5000);
});
test("정성 도식은 계산 없이 고정 모양과 '정성 도식' 표시, 정량은 결과 없으면 없음", () => {
  for (const k of Object.keys(MECHANISMS)) assert.ok(MF.svgOf(MF.model(k, "qualitative", undefined), 0).length > 3000);
  assert.equal(MF.model("four_bar", "quantitative", undefined), null);
  assert.equal(MF.model("four_bar", "quantitative", { ok: false }), null);
  assert.equal(MF.model("four_bar", "quantitative", slider()), null); // 다른 기구 결과는 안 그린다
  assert.equal(MF.model("pendulum", "qualitative", null), null);
  const box = resultBox(document, undefined, "qualitative", "four_bar");
  assert.match(flat(box), /결과 연결 전/);
  const q = resultBox(document, fourBar(), "qualitative", "four_bar");
  assert.match(flat(q), /정성 도식 — 치수·비례 아님/);
  assert.equal(find(q, "svg")[0].attrs["aria-label"], "기구 정성 도식 (치수·비례 아님)");
});
test("세 기구 도식이 뜨고 입력 각을 바꾸면 자세·값 글이 바뀐다, 닿지 않는 각은 거절", () => {
  const cases = [["four_bar", fourBar(), 40, 90], ["slider_crank", slider(), 60, 120], ["gear_train", gearReport([{ driver_teeth: 14, driven_teeth: 42, mesh: "external" }]), 0, 45]];
  for (const [kind, report, t0, t1] of cases) {
    const box = resultBox(document, report, "quantitative", kind);
    assert.equal(find(box, "svg").length, 1);
    const svg = find(box, "svg")[0];
    const rangeEl = find(box, "input")[0];
    assert.ok(find(box, "button").length === 1 && rangeEl.type === "range");
    const before = svg.innerHTML;
    const readout = () => flat(box.children.find((c) => c.tagName === "figure")).replace(/^.*?기구/, "");
    rangeEl.value = String(t1);
    rangeEl.fire("input");
    assert.notEqual(svg.innerHTML, before, `${kind}: 각을 바꿔도 그림이 그대로`);
    assert.match(readout(), kind === "gear_train" ? /입력축 45°/ : /≈/);
    rangeEl.value = String(t0);
    rangeEl.fire("input");
    assert.equal(svg.innerHTML, before, `${kind}: 엔진 자세로 돌아오면 같은 그림`);
  }
  const input = { ground_mm: 100, crank_mm: 40, coupler_mm: 40, rocker_mm: 30, theta_deg: 0, branch: "plus" };
  const C = MF.fourBarPose(input, 0, 1).C;
  const short = fourBar({ input, values: [{ key: "rocker_angle_deg", unit: "deg", value: Math.atan2(C[1], C[0] - 100) * 180 / Math.PI }, { key: "transmission_angle_deg", unit: "deg", value: 50 }] });
  const sb = resultBox(document, short, "quantitative", "four_bar");
  const r = find(sb, "input")[0];
  const was = find(sb, "svg")[0].innerHTML;
  r.value = "180";
  r.fire("input");
  assert.equal(find(sb, "svg")[0].innerHTML, was); // 닿지 않는 각은 그림을 안 바꾼다
  assert.equal(r.value, "0");
});
test("인쇄·멈춘 그림은 막대와 단추 없이 한 장, 값 글은 엔진 값", () => {
  const box = def.print(document, { id: "m1", spec: { kind: "four_bar" }, result: { mechanism: fourBar() } });
  assert.equal(find(box, "input").length + find(box, "button").length, 0);
  assert.match(flat(box), /θ 40° · 로커 57\.33° · 전달각 37\.03°/);
});
test("출처: 책·판·쪽·식 번호가 화면 글에 나오고 같은 출처는 한 각주", () => {
  assert.equal(sourceText(SRC), "Robert L. Norton, Design of Machinery 6판, McGraw-Hill 2020, pp.191-195, 식 (4.6a,b), (4.8a,c)");
  assert.match(sourceText({ ...SRC, pages: "209", equations: "(4.32)", note: "참고" }), /p\.209, 식 \(4\.32\) — 참고$/);
  const { list, notes } = rows(fourBar());
  assert.equal(notes.length, 3);
  assert.deepEqual(list.map((r) => r.ref), [1, 1, 2, 3]);
  const box = resultBox(document, fourBar(), "quantitative", "four_bar");
  const text = flat(box);
  assert.match(text, /로커 각도57\.33deg\[1\]/);
  assert.match(text, /pp\.191-195, 식 \(4\.6a,b\)/);
  assert.match(text, /Grashof 판정은 링크 길이의 분류/);
  assert.equal(find(box, "svg").length, 1);
});
test("출처가 빠진 값은 '출처 없음'으로 드러난다", () => {
  const r = fourBar();
  delete r.source.grashof;
  const text = flat(resultBox(document, r, "quantitative", "four_bar"));
  assert.match(text, /Grashof 판정grashof출처 없음/);
});
test("엔진 오류 코드 out_of_range·infeasible·singular 와 엔진 없음을 알림으로 보인다", () => {
  for (const [code, hint] of [["out_of_range", "범위 밖"], ["infeasible", "조립 불가"], ["singular", "특이 자세"], ["unsupported", "엔진 없음"]]) {
    const box = resultBox(document, { ok: false, code, message: "한국어 메시지" }, "quantitative", "four_bar");
    assert.match(flat(box), new RegExp(`${hint} · ${code}: 한국어 메시지`));
    assert.equal(find(box, "p")[0].attrs.role, "alert");
    assert.match(flat(box), /도식은 계산이 성공해야/);
  }
});
test("값 글은 마크업으로 읽지 않는다", () => {
  const r = fourBar({ notes: ["<img src=x onerror=alert(1)>"] });
  assert.match(flat(resultBox(document, r, "quantitative", "four_bar")), /<img src=x onerror=alert\(1\)>/);
});
test("check·makeSpec: 종류·키·형식, 빈 칸은 키 제거, 보존 키 유지", () => {
  assert.deepEqual(check(undefined), {});
  assert.throws(() => check({ kind: "pendulum" }));
  assert.throws(() => check({ kind: "four_bar", params: { rod_mm: "1 mm" } }));
  assert.throws(() => check({ kind: "four_bar", params: { crank_mm: 40 } }));
  assert.throws(() => check({ kind: "four_bar", params: [] }));
  assert.throws(() => check({ diagram: "fancy" }));
  assert.doesNotThrow(() => check({ kind: "gear_train", params: { stage2_mesh: '"internal"' }, diagram: "qualitative", source: "교재" }));
  assert.deepEqual(makeSpec({ source: "교재", kind: "four_bar" }, "four_bar", { crank_mm: " 40 mm ", rocker_mm: " " }, "quantitative"), { source: "교재", kind: "four_bar", params: { crank_mm: "40 mm" }, diagram: "quantitative" });
  assert.equal("kind" in makeSpec({}, "", {}, undefined), false);
});
test("편집: 입력 칸 change 한 번에 op 한 개, 같은 값은 op 없음", async () => {
  const x = setup();
  assert.equal(Object.keys(x.s.fields).join(), "ground_mm,crank_mm,coupler_mm,rocker_mm,theta_deg,branch");
  assert.equal(x.s.fields.crank_mm.value, "40 mm");
  x.s.fields.crank_mm.fire("change"); // 그대로 -> diagram 키가 더해지므로 한 번은 저장
  await x.s.chain;
  x.s.fields.crank_mm.fire("change");
  await x.s.chain;
  assert.equal(x.ops.length, 1);
  x.s.fields.theta_deg.value = "30 deg";
  x.s.fields.theta_deg.fire("change");
  await x.s.chain;
  assert.deepEqual(x.ops[1], { op: "kind", kind: "mechanism", region: "m1", spec: { kind: "four_bar", params: { crank_mm: "40 mm", theta_deg: "30 deg" }, diagram: "quantitative" } });
  assert.equal(x.s.status.textContent, "저장됨");
});
test("기구를 바꾸면 params 가 비고 새 기구 입력 칸이 선다", async () => {
  const x = setup();
  x.s.kind.value = "gear_train";
  x.s.kind.fire("change");
  await x.s.chain;
  assert.deepEqual(x.ops.at(-1).spec, { kind: "gear_train", params: {}, diagram: "quantitative" });
  assert.ok("stage3_mesh" in x.s.fields && !("crank_mm" in x.s.fields));
  x.s.diagram.value = "qualitative";
  x.s.diagram.fire("change");
  await x.s.chain;
  assert.equal(x.ops.at(-1).spec.diagram, "qualitative");
});
test("저장 실패·연결 전은 알리고 값을 지우지 않는다", async () => {
  const x = setup(undefined, undefined, async () => false);
  x.s.fields.theta_deg.value = "10 deg";
  x.s.fields.theta_deg.fire("change");
  await x.s.chain;
  assert.equal(x.s.status.attrs.role, "alert");
  assert.equal(x.s.fields.theta_deg.value, "10 deg");
  const off = setup(undefined, undefined, null);
  off.s.fields.theta_deg.value = "10 deg";
  off.s.fields.theta_deg.fire("change");
  await off.s.chain;
  assert.match(off.s.status.textContent, /아직 기구 설정을 저장할 수 없습니다/);
});
test("update: 저장 값(undo)으로 칸을 맞추고 새 결과를 그린다", () => {
  const x = setup();
  x.row.view = { ...x.row.view, spec: { kind: "slider_crank", params: { rod_mm: "120 mm" }, diagram: "qualitative" } };
  x.row.result = { mechanism: slider() };
  def.update(x.row);
  assert.equal(x.s.kind.value, "slider_crank");
  assert.equal(x.s.fields.rod_mm.value, "120 mm");
  assert.equal(x.s.diagram.value, "qualitative");
  assert.match(flat(x.s.result), /슬라이더 위치126\.84mm\[1\]/);
});
test("부품 넘기기: 셀렉터 영역 넣기 op, 도구 id 없으면 막음", async () => {
  assert.deepEqual(handoffOp("m1", " ballscrew "), { op: "insert_region", kind: "selector", tool_id: "ballscrew", after: "m1" });
  assert.throws(() => handoffOp("m1", " "));
  const x = setup();
  x.s.pick.fire("click");
  await new Promise((r) => setImmediate(r));
  assert.equal(x.s.status.attrs.role, "alert");
  assert.equal(x.ops.length, 0);
  x.s.tool.value = "ballscrew";
  x.s.pick.fire("click");
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(x.ops[0], { op: "insert_region", kind: "selector", tool_id: "ballscrew", after: "m1" });
  assert.equal(x.s.status.attrs.role, "status");
});
test("인쇄·등록: 값 표·출처·도식, ＋ 메뉴 항목", () => {
  const box = def.print(document, { id: "m1", spec: { kind: "four_bar" }, result: { mechanism: fourBar() } });
  assert.equal(box.className, "pregion mechanism");
  assert.match(flat(box), /4절 링크.*전달각37\.03deg\[2\]/);
  const viaCtx = def.print(document, { id: "m2", spec: { kind: "slider_crank", diagram: "qualitative" } }, { results: { m2: { mechanism: slider() } } });
  assert.match(flat(viaCtx), /슬라이더 위치/);
  assert.match(flat(def.print(document, {})), /결과 연결 전/);
  const kinds = require("../web/kinds.js");
  kinds.register("mechanism", def);
  assert.deepEqual(kinds.menuItems().find((m) => m.of === "mechanism").insert(), { kind: "mechanism" });
});
// ---- 펼쳐 보기(R2): 갤러리가 뜨고, 고르면 영역에 들어가며, 정성 전용 기구는 figure 로 저장된다.
const MG = require("../web/regions/mechanism_gallery.js");
test("펼쳐 보기: 열세 카드·움직임 분류·고르면 onPick", () => {
  const picked = [];
  const g = MG.mount(document, { onPick: (k) => picked.push(k) });
  assert.equal(g.cards.length, 13);
  assert.equal(g.count(), 13);
  for (const c of g.cards) assert.ok(c.pic.innerHTML.length > 3000, `${c.kind} 카드 도식이 비었다`);
  g.apply("rl");
  assert.deepEqual(g.cards.filter((c) => !c.el.hidden).map((c) => c.kind), ["ball_screw", "rack_pinion", "slider_crank", "scotch_yoke", "plate_cam", "cylindrical_cam"]);
  g.apply("ri");
  assert.deepEqual(g.cards.filter((c) => !c.el.hidden).map((c) => c.kind), ["geneva", "ratchet"]);
  g.cards.find((c) => c.kind === "geneva").el.fire("click");
  assert.deepEqual(picked, ["geneva"]);
});
test("BOOK 팩 설명은 info 가 있을 때만 카드에 붙는다", () => {
  const plain = MG.mount(document, {});
  const withInfo = MG.mount(document, { info: (k) => (k === "worm" ? { summary: "웜 설명", source: "출처" } : null) });
  assert.ok(!flat(plain.node).includes("웜 설명"));
  assert.ok(flat(withInfo.node).includes("웜 설명 — 출처"));
});
test("펼쳐 보기에서 고르면 기구 영역이 바뀐다(계산 있는 기구는 kind, 나머지는 figure+정성)", async () => {
  const x = setup({ kind: "four_bar" }, fourBar());
  const btn = find(x.row.body, "button").find((b) => b.className === "mg-toggle");
  btn.fire("click");
  assert.equal(btn.attrs["aria-expanded"], "true");
  const gal = x.s.gallery;
  gal.cards.find((c) => c.kind === "rack_pinion").el.fire("click");
  await x.s.chain;
  assert.deepEqual(x.ops.at(-1).spec, { figure: "rack_pinion", diagram: "qualitative" });
  assert.equal(gal.destroyed, true, "고른 뒤 갤러리는 부서진다");
  assert.equal(x.s.gallery, null);
  assert.equal(x.s.diagram.disabled, true);
  assert.match(flat(x.s.result), /정성 도식/);
  assert.equal(x.s.galBox.hidden, true);
  btn.fire("click");
  x.s.gallery.cards.find((c) => c.kind === "slider_crank").el.fire("click");
  await x.s.chain;
  assert.deepEqual(x.ops.at(-1).spec, { kind: "slider_crank", params: {}, diagram: "quantitative" });
  assert.equal(x.s.diagram.disabled, false);
});
test("figure 설정은 검사를 통과하고 틀린 id 는 거절, 인쇄는 멈춘 도식", () => {
  assert.deepEqual(check({ figure: "worm", diagram: "qualitative" }), { figure: "worm", diagram: "qualitative" });
  assert.throws(() => check({ figure: "pendulum" }), /모르는 기구 도식/);
  const box = def.print(document, { id: "m9", spec: { figure: "ratchet", diagram: "qualitative" } });
  assert.match(flat(box), /래칫/);
  assert.match(flat(box), /정성 도식/);
});
// ---- R4 결함 시험: 가짜 requestAnimationFrame·IntersectionObserver 로 프레임을 직접 돌린다.
const withFrames = async (fn) => {
  const keep = [globalThis.requestAnimationFrame, globalThis.cancelAnimationFrame, globalThis.IntersectionObserver];
  const q = [], observers = [];
  let n = 0, clock = 0;
  globalThis.requestAnimationFrame = (f) => { q.push([++n, f]); return n; };
  globalThis.cancelAnimationFrame = (id) => { const i = q.findIndex((e) => e[0] === id); if (i >= 0) q.splice(i, 1); };
  globalThis.IntersectionObserver = class { constructor(cb) { this.cb = cb; this.els = []; observers.push(this); } observe(e) { this.els.push(e); } disconnect() { this.els = []; this.gone = true; } };
  const env = { pending: () => q.length, step: (k = 1) => { for (let i = 0; i < k; i++) { const batch = q.splice(0); clock += 1000 / 60; for (const [, f] of batch) f(clock); } }, see: (el, isIntersecting) => observers.forEach((o) => o.cb([{ target: el, isIntersecting }])), observers };
  try { await fn(env); } finally { [globalThis.requestAnimationFrame, globalThis.cancelAnimationFrame, globalThis.IntersectionObserver] = keep; }
};
const showAll = (env, g) => g.cards.forEach((c) => env.see(c.el, true));

test("R4-2 갤러리를 닫거나 영역에서 떼면 움직임이 멈추고 예약 프레임이 남지 않는다", () => withFrames(async (env) => {
  const x = setup({ kind: "four_bar" }, fourBar());
  const btn = find(x.row.body, "button").find((b) => b.className === "mg-toggle");
  btn.fire("click");
  const g = x.s.gallery;
  showAll(env, g);
  g.cards[0].el.fire("pointerenter");
  env.step(2);
  assert.ok(g.cards[0].t > 90 && env.pending() === 1, "움직이는 중");
  // 영역이 문서에서 떨어짐(삭제·가상화 접기): 다음 프레임에서 멈춘다.
  g.node.isConnected = false;
  const t = g.cards[0].t;
  env.step(1);
  assert.equal(g.cards[0].t, t, "떼어진 갤러리의 각이 계속 늘었다");
  assert.equal(env.pending(), 0, "떼어진 갤러리에 RAF 예약이 남았다");
  // 닫기: destroy 가 이어져 관찰자를 놓고 예약 프레임을 취소한다.
  const y = setup({ kind: "four_bar" }, fourBar());
  const btn2 = find(y.row.body, "button").find((b) => b.className === "mg-toggle");
  btn2.fire("click");
  const g2 = y.s.gallery;
  showAll(env, g2);
  g2.cards[1].el.fire("focus");
  assert.equal(env.pending(), 1);
  btn2.fire("click");
  assert.equal(g2.destroyed, true);
  assert.equal(env.pending(), 0, "닫았는데 RAF 예약이 남았다");
  assert.equal(g2.cards.some((c) => c.active), false);
  assert.equal(env.observers.at(-1).gone, true);
  // 안 보이는 카드(관찰자가 not intersecting)는 각이 늘지 않는다.
  btn2.fire("click");
  const g3 = y.s.gallery;
  showAll(env, g3);
  g3.cards[2].el.fire("pointerenter");
  env.see(g3.cards[2].el, false);
  const t3 = g3.cards[2].t;
  env.step(3);
  assert.equal(g3.cards[2].t, t3);
  assert.equal(env.pending(), 0);
}));
test("R4-5 갤러리는 한 번에 한 카드만 움직인다(초점 카드와 포인터 카드가 겹치지 않는다)", () => withFrames(async (env) => {
  const g = MG.mount(document, {});
  showAll(env, g);
  const [a, b] = [g.cards[0], g.cards[3]];
  a.el.fire("focus");
  b.el.fire("pointerenter");
  assert.deepEqual(g.cards.filter((c) => c.active).map((c) => c.kind), [b.kind]);
  const [ta, tb] = [a.t, b.t];
  env.step(3);
  assert.equal(a.t, ta, "앞서 초점 두었던 카드가 계속 움직인다");
  assert.ok(b.t > tb);
  b.el.fire("pointerleave");
  assert.equal(g.cards.some((c) => c.active), false);
  env.step(1);
  assert.equal(env.pending(), 0);
}));
test("R4-6 갤러리 Esc 로 닫고 열기 단추로 초점이 돌아온다(선택으로 닫을 때도)", () => withFrames(async () => {
  const x = setup({ kind: "four_bar" }, fourBar());
  const btn = find(x.row.body, "button").find((b) => b.className === "mg-toggle");
  btn.fire("click");
  assert.equal(x.s.galBox.hidden, false);
  x.s.galBox.fire("keydown", { key: "Tab" });
  assert.equal(x.s.galBox.hidden, false, "Esc 가 아닌 키로 닫히면 안 된다");
  x.s.galBox.fire("keydown", { key: "Escape" });
  assert.equal(x.s.galBox.hidden, true);
  assert.equal(btn.attrs["aria-expanded"], "false");
  assert.equal(document.focused, btn);
  document.focused = null;
  btn.fire("click");
  x.s.gallery.cards.find((c) => c.kind === "worm").el.fire("click");
  await x.s.chain;
  assert.equal(document.focused, btn, "선택으로 닫은 뒤 초점이 열기 단추로 돌아오지 않았다");
  assert.equal(x.s.galBox.hidden, true);
}));
test("R4-4 재생 중 막대로 각을 정하면 잔여 속도가 그 자세를 밀어내지 않는다", () => withFrames(async (env) => {
  const m = MF.model("gear_train", "quantitative", gearReport([{ driver_teeth: 14, driven_teeth: 42, mesh: "external" }]));
  const c = MF.mount(document, m, {});
  const ctl = c.node.children[1];
  const [play, range] = ctl.children;
  play.fire("click");
  env.step(40);
  assert.ok(Math.abs(c.state.rate) > 5, "재생 속도가 붙지 않았다");
  range.value = "120";
  range.fire("input");
  assert.equal(c.state.t, 120);
  assert.equal(env.pending(), 0, "예약된 프레임이 남았다");
  env.step(3);
  assert.equal(c.state.t, 120, "막대로 정한 자세가 밀려났다");
  assert.equal(c.state.playing, false);
  assert.equal(c.state.rate, 0);
  play.fire("click"); // 다시 재생은 그 자세에서 시작한다
  env.step(2);
  assert.ok(c.state.t > 120 && c.state.t < 125);
}));
test("R4-1 모르는 figure 는 저장된 채 '모르는 기구' 한 줄로 보이고, 고르기를 비우면 figure 가 빠진다", async () => {
  const x = setup({ figure: "future_gear", diagram: "qualitative" });
  assert.match(flat(x.s.result), /모르는 기구 도식입니다: future_gear/);
  assert.equal(x.s.kind.value, "future_gear");
  assert.ok(x.s.kind.children.some((o) => o.value === "future_gear" && /모르는 기구/.test(o.textContent)));
  assert.match(flat(def.print(document, { id: "m1", spec: { figure: "future_gear", diagram: "qualitative" } })), /모르는 기구 도식입니다/);
  x.row.view = { ...x.row.view, spec: { figure: "worm", diagram: "qualitative" } };
  def.update(x.row);
  assert.equal(x.s.kind.value, "worm");
  assert.ok(!x.s.kind.children.some((o) => o.value === "future_gear"));
  assert.match(flat(x.s.result), /정성 도식/);
  const y = setup({ figure: "future_gear", diagram: "qualitative" });
  y.s.kind.value = "";
  y.s.kind.fire("change");
  await y.s.chain;
  assert.equal("figure" in y.ops.at(-1).spec, false);
  assert.equal(Object.hasOwn(MECHANISMS, "constructor"), false);
  const z = resultBox(document, undefined, "qualitative", "constructor");
  assert.match(flat(z), /모르는 기구 도식입니다: constructor/);
});
test("R4-2 상속 속성 이름(constructor·__proto__ 등)의 figure 는 예외 없이 '모르는 기구' 한 줄", () => {
  for (const id of ["constructor", "__proto__", "toString", "hasOwnProperty"]) {
    const x = setup(JSON.parse(`{"figure":"${id}","diagram":"qualitative"}`));
    assert.match(flat(x.s.result), new RegExp(`모르는 기구 도식입니다: ${id}`));
    assert.match(flat(def.print(document, { id: "m1", spec: JSON.parse(`{"figure":"${id}"}`) })), /모르는 기구 도식입니다/);
  }
  for (const id of ["constructor", "__proto__"]) assert.equal(MF.model(id, "qualitative", null), null);
});
test("R4-1 열기는 관대하다: 빈 문자열·대문자·긴 값·숫자형 figure 도 한 줄로 보이고 나머지 칸은 산다", () => {
  for (const fig of ["", "Ball Screw", "x".repeat(41), 3, null, ["worm"]]) {
    const x = setup({ figure: fig, diagram: "qualitative" });
    assert.match(flat(x.s.result), /모르는 기구 도식입니다/);
    assert.equal(x.s.diagram.value, "qualitative");
    assert.match(flat(def.print(document, { id: "m1", spec: { figure: fig } })), /모르는 기구 도식입니다/);
  }
});
test("R4-3 kind 가 있으면 kind 가 이기고 모르는 figure 는 보존만 한다 — 입력 수정 op 가 나간다", async () => {
  const spec = { kind: "four_bar", figure: "future_gear", params: {}, diagram: "quantitative" };
  const x = setup(spec, fourBar());
  assert.equal(x.s.kind.value, "four_bar");
  assert.match(flat(x.s.result), /grashof|커플러/i);
  assert.doesNotMatch(flat(x.s.result), /모르는 기구 도식/);
  assert.equal(x.s.diagram.disabled, false);
  x.s.fields.crank_mm.value = "45 mm";
  x.s.fields.crank_mm.fire("change");
  await x.s.chain;
  assert.equal(x.ops.length, 1, "입력 수정 op 가 안 나갔다");
  assert.equal(x.ops[0].spec.params.crank_mm, "45 mm");
  assert.equal(x.ops[0].spec.figure, "future_gear");
  // Rust 가 거절할 모양의 figure 는 kind 와 함께 쓰는 op 에서 뺀다.
  const y = setup({ kind: "four_bar", figure: "", params: {}, diagram: "quantitative" }, fourBar());
  y.s.fields.crank_mm.value = "46";
  y.s.fields.crank_mm.fire("change");
  await y.s.chain;
  assert.equal(y.ops.length, 1);
  assert.equal("figure" in y.ops[0].spec, false);
});
// ---- 메커니즘북 두 종류: 펼쳐보기(figure "gallery") 는 13장이 닫히지 않고, 누르면 큰 도식, 인쇄는 정지 13장. 옛 문서(figure 없음)는 기구 고르기 그대로.
const { SPREAD, isSpread, spreads } = mod;
const spreadRow = (spec = { figure: SPREAD }) => { const row = { view: { id: "m7", kind: "mechanism", spec }, body: document.createElement("div") }; def.draw(row); return row; };
test("펼쳐보기: 메뉴에 선정과 짝인 항목, 종류 이름, 옛 문서는 펼쳐보기가 아니다", () => {
  assert.deepEqual(def.menu.map((m) => m.insert()), [{ kind: "mechanism" }, { kind: "mechanism", figure: "gallery" }]);
  assert.equal(def.name({ view: { spec: { figure: SPREAD } } }), ": 메커니즘북 · 펼쳐보기");
  assert.equal(def.name({ view: { spec: { kind: "four_bar" } } }), "");
  assert.equal(isSpread({}), false);
  assert.equal(isSpread({ figure: "worm" }), false);
  assert.equal(isSpread({ kind: "four_bar", figure: SPREAD }), false);
});
test("펼쳐보기: 13장이 격자로 뜨고 기구 고르기 칸은 없으며, 카드를 눌러도 닫히거나 영역이 바뀌지 않고 큰 도식이 선다", () => withFrames(async (env) => {
  const row = spreadRow();
  const g = spreads.get(row);
  assert.equal(g.cards.length, 13);
  assert.equal(states.has(row), false, "기구 고르기 상태가 없다");
  assert.equal(find(row.body, "select").length, 0);
  showAll(env, g);
  g.cards.find((c) => c.kind === "worm").el.fire("click");
  assert.equal(g.destroyed, false);
  assert.equal(g.detail.kind, "worm");
  assert.equal(find(g.detail.box, "input").some((i) => i.className === "mf-range"), true, "큰 도식에 입력 각 막대");
  g.cards.find((c) => c.kind === "geneva").el.fire("click");
  assert.equal(g.detail.kind, "geneva", "큰 도식은 한 장");
  assert.equal(find(g.node, "section").filter((n) => n.className === "mg-detail").length, 1);
}));
test("펼쳐보기: 동시에 도는 카드는 하나, 큰 도식이 재생 중이면 격자 카드는 멈춘다, destroy 뒤 프레임·큰 도식 없음", () => withFrames(async (env) => {
  const g = spreads.get(spreadRow());
  showAll(env, g);
  g.cards[0].el.fire("pointerenter");
  g.cards[2].el.fire("focus");
  assert.deepEqual(g.cards.filter((c) => c.active).map((c) => c.kind), [g.cards[2].kind]);
  env.step(2);
  g.openDetail("belt");
  const play = find(g.detail.box, "button").find((b) => b.className === "mf-play");
  play.fire("click");
  g.cards[1].el.fire("pointerenter");
  const t1 = g.cards[1].t;
  env.step(3);
  assert.equal(g.cards[1].t, t1, "큰 도식 재생 중에 격자 카드가 돌았다");
  g.destroy();
  assert.equal(env.pending(), 0, "destroy 뒤 RAF 예약이 남았다");
  assert.equal(g.detail, null);
  assert.equal(env.observers.at(-1).gone, true);
}));
test("펼쳐보기: 큰 도식을 열면 초점이 큰 도식으로, Esc 로 닫히고 초점은 연 카드로 돌아온다", () => withFrames(async (env) => {
  const g = spreads.get(spreadRow());
  showAll(env, g);
  const card = g.cards.find((c) => c.kind === "worm");
  card.el.fire("click");
  assert.equal(document.focused, g.detail.box, "열면 초점이 큰 도식");
  g.node.fire("keydown", { key: "Tab" });
  assert.notEqual(g.detail, null, "Esc 가 아니면 닫히지 않는다");
  g.node.fire("keydown", { key: "Escape" });
  assert.equal(g.detail, null, "Esc 로 닫힘");
  assert.equal(document.focused, card.el, "초점이 연 카드로");
  g.node.fire("keydown", { key: "Escape" }); // 닫혀 있을 때 Esc 는 아무 일도 없다
  // 다른 카드를 눌러 바꾼 뒤에는 새로 연 카드로
  const other = g.cards.find((c) => c.kind === "geneva");
  card.el.fire("click");
  other.el.fire("click");
  g.node.fire("keydown", { key: "Escape" });
  assert.equal(document.focused, other.el);
}));
test("펼쳐보기: 영역 수명주기 drop 이 갤러리를 부수고(관찰자·프레임 놓기) 여러 번 불려도 안전하며, 다시 그리면 앞 것을 먼저 부순다", () => withFrames(async (env) => {
  const row = spreadRow();
  const g = spreads.get(row);
  const io = env.observers.at(-1);
  def.drop(row);
  assert.equal(g.destroyed, true);
  assert.equal(io.gone, true, "IntersectionObserver.disconnect 가 불렸다");
  assert.equal(spreads.has(row), false);
  def.drop(row);
  const row2 = spreadRow();
  const g2 = spreads.get(row2);
  def.draw(row2);
  assert.equal(g2.destroyed, true, "다시 그리면 앞 갤러리를 놓는다");
  assert.notEqual(spreads.get(row2), g2);
}));
test("펼쳐보기: 인쇄는 필터·움직임 없는 정지 13장", () => {
  const box = def.print(document, { id: "m7", spec: { figure: SPREAD } });
  const grid = find(box, "div").find((n) => n.className === "mg-grid");
  assert.equal(grid.children.length, 13);
  assert.equal(find(box, "button").length, 0);
  assert.ok(grid.children.every((c) => c.children[0].innerHTML.length > 3000));
});
// ---- BOOK 팩 설명(R-pad-bookinfo): 지어낸 글만 쓴다(교재 글은 시험에도 싣지 않는다, note-0363).
const notes = (n) => find(n, "span").filter((s) => s.className === "mg-note");
test("BOOK 팩 설명: 자료가 있으면 펼쳐보기·기구 펼쳐 보기·인쇄 카드에 설명·출처, 모르는 기구는 무시, 없으면 그림·이름만", () => {
  const info = { worm: { summary: "웜 설명", source: "가짜책 3장" }, ghost: { summary: "없는 기구", source: "" }, ratchet: { summary: "", source: "출처만" }, toggle: { summary: 5, source: null } };
  try {
    def.setInfo(info);
    const spread = spreadRow();
    const kept = spreads.get(spread).node;
    assert.deepEqual(notes(kept).map(flat), ["출처만", "웜 설명 — 가짜책 3장"]);
    assert.ok(!flat(kept).includes("없는 기구"), "모르는 기구 id 는 카드가 없으니 보이지 않는다");
    const x = setup({ kind: "four_bar" }, fourBar());
    find(x.row.body, "button").find((b) => b.className === "mg-toggle").fire("click");
    assert.deepEqual(notes(x.s.gallery.node).map(flat), ["출처만", "웜 설명 — 가짜책 3장"]);
    assert.deepEqual(notes(def.print(document, { id: "m7", spec: { figure: SPREAD } }, { mechInfo: info })).map(flat), ["출처만", "웜 설명 — 가짜책 3장"], "인쇄 still 은 요약의 mech_info(ctx)로");
    assert.equal(notes(def.print(document, { id: "m7", spec: { figure: SPREAD } })).length, 0, "인쇄 요약에 자료가 없으면 설명 없음");
    def.setInfo(null);
    assert.equal(notes(spreads.get(spreadRow()).node).length, 0, "팩이 없으면(빈 자료) 그림·이름만");
    def.setInfo({ constructor: { summary: "x" } });
    assert.equal(notes(spreads.get(spreadRow()).node).length, 0, "객체 기본 키는 기구 id 로 읽지 않는다");
  } finally { def.setInfo({}); }
});
test("BOOK 팩 설명 늦게 옴·지움: setInfo 가 이미 열린 펼쳐보기·기구 펼쳐 보기 카드 글을 갱신하고(카드·큰 도식 그대로), 전문 title·설명 id 는 카드 단추에 있다", () => {
  const card = (g, k) => g.cards.find((c) => c.kind === k);
  try {
    def.setInfo({});
    const g = spreads.get(spreadRow());
    g.openDetail("worm");
    const x = setup({ kind: "four_bar" }, fourBar());
    find(x.row.body, "button").find((b) => b.className === "mg-toggle").fire("click");
    const opened = x.s.gallery;
    assert.equal(notes(g.node).length + notes(opened.node).length, 0);
    const worm = card(g, "worm").el;
    def.setInfo({ worm: { summary: "시험 설명", source: "가짜책 1장 · 쪽 확인 전" } });
    assert.deepEqual(notes(g.node).map(flat), ["시험 설명 — 가짜책 1장 · 쪽 확인 전"], "늦게 온 설명이 열린 카드에 붙는다");
    assert.deepEqual(notes(opened.node).map(flat), ["시험 설명 — 가짜책 1장 · 쪽 확인 전"]);
    assert.equal(card(g, "worm").el, worm, "카드를 다시 만들지 않는다");
    assert.equal(g.detail?.kind, "worm", "열려 있는 큰 도식이 그대로");
    assert.equal(worm.attrs.title, "시험 설명 — 가짜책 1장 · 쪽 확인 전", "전문 title 은 카드 단추에");
    assert.equal(worm.attrs["aria-describedby"], notes(g.node)[0].id);
    assert.match(worm.attrs["aria-label"], /누르면/, "읽어 주는 이름은 그대로");
    def.setInfo({ worm: { summary: "바뀐 설명", source: "" } });
    assert.deepEqual(notes(g.node).map(flat), ["바뀐 설명"]);
    assert.equal(worm.attrs.title, "바뀐 설명");
    def.setInfo({});
    assert.equal(notes(g.node).length + notes(opened.node).length, 0, "팩을 지우면 옛 설명이 남지 않는다");
    assert.equal(worm.attrs.title, undefined);
    assert.equal(worm.attrs["aria-describedby"], undefined);
    opened.destroy();
    def.setInfo({ worm: { summary: "또", source: "" } }); // 부서진 갤러리는 건드리지 않는다
    assert.deepEqual(notes(g.node).map(flat), ["또"]);
    assert.deepEqual(notes(opened.node).map(flat), []);
  } finally { def.setInfo({}); }
});
test("R0749 설명 숨김: 출처 열·출처 각주·사유 메모는 빠지고 값·단위·경고 메모는 남는다 · 기본은 그대로", () => {
  const sv = require("../web/selectorview.js");
  const warn = "Grashof 판정은 링크 길이의 분류입니다. 입력절의 전 회전을 보장하지 않습니다."; // 선정기 pack-mechanism 의 실제 경고 문장
  const reason = "해석: 링크 길이를 mm 로 읽었다.";
  const r = fourBar({ notes: [warn, reason] });
  const base = flat(resultBox(document, r, "quantitative", "four_bar"));
  try {
    assert.match(base, /\[1\]/);
    assert.match(base, /pp\.191-195/);
    assert.match(base, /해석: 링크 길이를 mm 로 읽었다/);
    sv.setExplain(false);
    const box = resultBox(document, r, "quantitative", "four_bar");
    const off = flat(box);
    assert.doesNotMatch(off, /\[1\]|출처 없음|pp\.191-195|링크 길이를 mm 로 읽었다/);
    assert.equal(find(box, "ol").length, 0, "출처 각주 목록이 없다");
    assert.equal(find(box, "tr").every((tr) => tr.children.length === 3), true, "값 줄은 이름·값·단위 셋");
    assert.match(off, /로커 각도57\.33deg/);
    assert.ok(off.includes(warn), "경고 메모는 남는다");
    assert.equal(flat(resultBox(document, r, "quantitative", "four_bar", false, true)), base, "explain 인수로 덮으면 보임과 같다");
  } finally { sv.setExplain(true); }
  assert.equal(flat(resultBox(document, r, "quantitative", "four_bar")), base);
});
test("R0749 설명 듣개: 영역마다 하나 — 다시 그려도 쌓이지 않고 영역이 떨어지면(drop) 떼어진다", () => {
  const listeners = new Set();
  globalThis.padExplain = { listen: (f) => (listeners.add(f), () => listeners.delete(f)) };
  try {
    const rowsMade = [];
    for (let i = 0; i < 20; i++) {
      const row = { view: { id: "m1", kind: "mechanism", spec: { kind: "four_bar", params: {} } }, body: document.createElement("div") };
      def.draw(row);
      rowsMade.push(row);
    }
    assert.equal(listeners.size, 1, "20번 다시 열어도 듣개는 하나");
    def.drop(rowsMade[0]);
    assert.equal(listeners.size, 1, "이미 대체된 옛 줄을 떨어뜨려도 지금 듣개는 그대로");
    def.drop(rowsMade[19]);
    assert.equal(listeners.size, 0, "지금 줄을 떨어뜨리면 듣개가 떨어진다");
  } finally { delete globalThis.padExplain; }
});
