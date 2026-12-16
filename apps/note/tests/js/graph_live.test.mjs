// 그래프 늘 출렁임(R0682, 사용자 2026-11-24 "노트의 그래프가 마우스로 노드 하나를 끌고 있어야만 출렁거려. 항상 라이브로 움직이게 해줘").
// 창 없이 실제 GraphView(생성자 포함)·ForceSim 을 돌린다. 시계·프레임·보임·'움직임 줄이기'는 시험 대역이 쥔다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const G = await import(web("graphlayout.js"));

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.dataset = {}; this.listeners = {}; this.style = {}; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  append(...kids) { this.children.push(...kids); }
  replaceChildren(...kids) { this.children = kids.filter(Boolean); }
  addEventListener(k, fn) { (this.listeners[k] ||= []).push(fn); }
  fire(k, data = {}) { const e = { target: this, type: k, pointerId: 1, button: 0, clientX: 0, clientY: 0, preventDefault() {}, stopPropagation() {}, ...data }; for (const fn of this.listeners[k] || []) fn(e); }
  all() { return [this, ...this.children.flatMap((c) => c instanceof El ? c.all() : [])]; }
  querySelector(selector) { return this.all().find((c) => c.tag === selector) || null; }
  querySelectorAll(selector) { return this.all().filter((c) => c.tag === "button"); }
  focus() {}
  getBoundingClientRect() { return { left: 0, top: 0, width: this.box.w, height: this.box.h }; }
  getContext() { return new Proxy({}, { get: () => () => {} }); }
  setPointerCapture() { this.captured = true; }
  hasPointerCapture() { return this.captured; }
  releasePointerCapture() { this.captured = false; }
}
El.prototype.box = { w: 800, h: 600 };

// 시험 대역: 문서·창·관찰자·프레임 대기열
const docListeners = new Map();
const doc = {
  hidden: false, documentElement: {},
  addEventListener(k, fn) { (docListeners.get(k) || docListeners.set(k, new Set()).get(k)).add(fn); },
  removeEventListener(k, fn) { docListeners.get(k)?.delete(fn); },
  createElement: (t) => new El(t), createElementNS: (_, t) => new El(t), createTextNode: (s) => String(s),
};
const mql = { matches: false, ls: new Set(), addEventListener(_, f) { this.ls.add(f); }, removeEventListener(_, f) { this.ls.delete(f); } };
globalThis.Node = El;
globalThis.document = doc;
globalThis.window = { addEventListener() {}, matchMedia: () => mql, devicePixelRatio: 1 };
globalThis.getComputedStyle = () => ({ getPropertyValue: (v) => v === "--fs-small" ? "15px" : v === "--font" ? "sans-serif" : "gray" });
globalThis.Path2D = class { moveTo() {} lineTo() {} closePath() {} arc() {} };
const observers = [];
globalThis.ResizeObserver = class { constructor(cb) { this.cb = cb; this.live = true; observers.push(this); } observe() {} disconnect() { this.live = false; } };
globalThis.IntersectionObserver = class { constructor(cb) { this.cb = cb; this.live = true; this.io = true; observers.push(this); } observe() {} disconnect() { this.live = false; } };
const queue = new Map();
let seq = 0, clock = 1000;
globalThis.requestAnimationFrame = (fn) => { queue.set(++seq, fn); return seq; };
globalThis.cancelAnimationFrame = (id) => { queue.delete(id); };
/** 프레임 n 번(간격 dt ms). 대기열에 있던 콜백만 한 번씩 부른다. */
function frames(n, dt = 1000 / 60) {
  for (let i = 0; i < n; i++) { clock += dt; const cbs = [...queue.values()]; queue.clear(); for (const fn of cbs) fn(clock); }
}
const { GraphView } = await import(web("graphview.js"));

function ring(n) {
  const notes = new Map(), files = [];
  for (let i = 0; i < n; i++) {
    const p = `n${i}.md`; files.push(p);
    notes.set(p, { links: [{ resolved: `n${(i + 1) % n}.md`, target: "" }, ...(i % 5 === 0 ? [{ resolved: `n${(i + 7) % n}.md`, target: "" }] : [])], tags: [] });
  }
  return { notes, files };
}
function make(n, settings = {}) {
  doc.hidden = false; mql.matches = false; queue.clear();
  const input = ring(n);
  const v = new GraphView(new El("div"), { input: () => input, center: () => null, onOpen: () => {}, settings: { motion: true, ...settings } });
  v.resize(); // 크기 알림은 시험이 직접 부른다(800x600)
  return v;
}
const pos = (v) => v.sim.nodes.map((p) => [p.x, p.y]);
/** 첫 배치가 식어 쉬는 구간(alpha <= rest)에 닿을 때까지 */
function settle(v, cap = 2000) { for (let i = 0; i < cap && !(v.warm <= 0 && v.sim.alpha <= G.LIVE.rest); i++) frames(1); assert.ok(v.sim.alpha <= G.LIVE.rest, "식지 않음"); }
const moved = (a, b) => a.filter((p, i) => p[0] !== b[i][0] || p[1] !== b[i][1]).length;

test("① 움직임 켬: 자리 잡은 뒤에도 걸음마다 노드 자리가 바뀐다(2D·층 보기), 쉬는 구간엔 힘 계산 없음", () => {
  for (const layers3d of [false, true]) {
    const v = make(30, { layers3d });
    settle(v);
    const steps = v.sim.steps; let spied = 0; const drift = v.sim.drift.bind(v.sim); v.sim.drift = (...a) => { spied++; return drift(...a); };
    let prev = pos(v), changed = 0;
    for (let i = 0; i < 120; i++) { frames(1); const now = pos(v); if (moved(prev, now) >= 20) changed++; prev = now; }
    assert.equal(spied, 120, "프레임마다 한 걸음");
    assert.equal(changed, 120, "매 프레임 노드 대부분이 움직임");
    assert.equal(v.sim.steps, steps, "힘 계산(step)은 안 돈다");
    assert.ok(queue.size === 1, "다음 프레임이 걸려 있다");
    v.destroy();
  }
});

test("② 오래 돌려도 기준 자리·범위·중심이 한도 안(10분어치 36000 걸음, 확대가 바뀌어도), 고정 노드는 그대로", () => {
  const nodes = Array.from({ length: 80 }, (_, i) => ({ id: "n" + i, kind: "note", label: "n" + i, degree: 1 }));
  const links = nodes.slice(1).map((n, i) => ({ source: n.id, target: nodes[(i * 7) % (i + 1)].id }));
  const sim = new G.ForceSim({ nodes, links });
  sim.run(300);
  sim.nodes[3].fx = sim.nodes[3].x; sim.nodes[3].fy = sim.nodes[3].y;
  const base = sim.nodes.map((p) => [p.x, p.y]);
  const box = (f) => { let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity, cx = 0, cy = 0; for (const p of sim.nodes) { const [x, y] = f(p); x0 = Math.min(x0, x); x1 = Math.max(x1, x); y0 = Math.min(y0, y); y1 = Math.max(y1, y); cx += x; cy += y; } return { w: x1 - x0, h: y1 - y0, cx: cx / sim.nodes.length, cy: cy / sim.nodes.length }; };
  const b0 = box((p) => [p.x, p.y]);
  let worst = 0, worstBase = 0, wMax = 0, hMax = 0, cMax = 0, amps = [3, 3, 30, 0.5, 6, 3];
  const t0 = 5000;
  for (let k = 0; k < 36000; k++) {
    const amp = amps[Math.floor(k / 6000)];
    sim.drift(t0 + k * (1000 / 60), amp);
    for (let i = 0; i < sim.nodes.length; i++) {
      const p = sim.nodes[i];
      worst = Math.max(worst, Math.abs(p.ox), Math.abs(p.oy));
      worstBase = Math.max(worstBase, Math.abs(p.x - p.ox - base[i][0]), Math.abs(p.y - p.oy - base[i][1]));
    }
    if (k % 600 === 0) { const b = box((p) => [p.x, p.y]); wMax = Math.max(wMax, Math.abs(b.w - b0.w)); hMax = Math.max(hMax, Math.abs(b.h - b0.h)); cMax = Math.max(cMax, Math.hypot(b.cx - b0.cx, b.cy - b0.cy)); }
  }
  assert.ok(worst <= 30 + 1e-9, "오프셋은 쓴 진폭 중 가장 큰 값 이하: " + worst);
  assert.ok(worstBase < 1e-6, "기준 자리(x - 오프셋)는 36000 걸음 뒤에도 그대로: " + worstBase);
  assert.ok(wMax <= 2 * 30 && hMax <= 2 * 30, `범위 변화 ${wMax.toFixed(1)}×${hMax.toFixed(1)}`);
  assert.ok(cMax <= 30, "중심 이동 " + cMax.toFixed(2));
  assert.equal(sim.nodes[3].x, sim.nodes[3].fx); assert.equal(sim.nodes[3].y, sim.nodes[3].fy);
  assert.equal(sim.nodes[3].ox, 0);
});

test("② 진폭 상한: 같은 걸음에서 확대가 바뀌어도 한 걸음 이동은 목표를 따라가는 비율만큼(튀지 않음)", () => {
  const sim = new G.ForceSim({ nodes: [{ id: "a", kind: "note", label: "a", degree: 0 }], links: [] });
  sim.drift(1234, 10); const o = sim.nodes[0].ox;
  sim.drift(1234, 100); // 진폭 10 배, 같은 시각 — 오프셋은 ease 비율만 움직인다
  assert.ok(Math.abs(sim.nodes[0].ox - o) <= 90 * G.LIVE.ease + 1e-9);
});

test("③ 움직임 끔·'움직임 줄이기'는 식은 뒤 다음 프레임을 걸지 않고, 다시 켜면 이어 돈다", () => {
  const off = make(30, { motion: false });
  frames(5); assert.equal(queue.size, 0, "움직임 끔: 첫 배치 뒤 프레임 없음");
  const at = pos(off); frames(20); assert.deepEqual(pos(off), at); off.destroy();

  const rm = make(30); mql.matches = true; // 운영체제 설정이 켜진 채 시작·진행
  for (let i = 0; i < 1500 && queue.size; i++) frames(1);
  assert.equal(queue.size, 0, "움직임 줄이기: 식으면 멈춤(옛 동작)");
  assert.ok(rm.sim.alpha < 0.02 || rm.sim.steps >= rm.limit);
  const frozen = pos(rm); frames(30); assert.deepEqual(pos(rm), frozen);
  mql.matches = false; for (const f of mql.ls) f(); // 설정을 풀면 이어서
  assert.equal(queue.size, 1); frames(30); assert.ok(moved(frozen, pos(rm)) > 0, "다시 출렁임");
  rm.destroy();

  const toggled = make(30); settle(toggled);
  toggled.s.motion = false; toggled.changed("motion"); frames(3); assert.equal(queue.size, 0, "끄면 멈춘다");
  toggled.s.motion = true; toggled.changed("motion"); assert.ok(toggled.sim.alpha >= 0.1, "다시 켜면 reheat 0.1 (옛 흐름)"); assert.equal(queue.size, 1);
  toggled.destroy();
});

test("④ 화면이 숨겨지면 프레임을 걸지 않고, 다시 보이면 이어서 돈다(창 숨김·칸 가림·크기 0)", () => {
  const fire = (k) => { for (const fn of docListeners.get(k) || []) fn(); };
  const v = make(30); settle(v); frames(3);
  assert.equal(queue.size, 1);
  doc.hidden = true; frames(1); // 걸려 있던 프레임이 돌며 숨김을 알고 멈춘다
  assert.equal(queue.size, 0, "창이 숨겨지면 다음 프레임 없음");
  const still = pos(v); frames(30); assert.deepEqual(pos(v), still);
  doc.hidden = false; fire("visibilitychange"); assert.equal(queue.size, 1, "다시 보이면 이어서"); frames(10); assert.ok(moved(still, pos(v)) > 0);
  // 이 칸이 가려짐(다른 판·접힘): 교차 관찰자
  const io = observers.findLast((o) => o.io && o.live);
  io.cb([{ isIntersecting: false }]); frames(2); assert.equal(queue.size, 0, "가려지면 멈춤");
  v.animate(); assert.equal(queue.size, 0, "가려진 채 animate 를 불러도 안 건다(refresh 등)");
  io.cb([{ isIntersecting: true }]); assert.equal(queue.size, 1);
  // 크기 0(display:none)
  El.prototype.box = { w: 0, h: 0 }; v.resize(); frames(2); assert.equal(queue.size, 0, "크기 0 이면 멈춤");
  El.prototype.box = { w: 800, h: 600 }; v.resize(); assert.equal(queue.size, 1, "크기가 돌아오면 이어서");
  v.destroy();
});

test("⑤ 끄는 동안·놓은 뒤: 이웃이 따라오고(힘 계산), 놓으면 식은 뒤 다시 잔잔한 출렁임", () => {
  const v = make(30); settle(v); v.view = { x: 0, y: 0, k: 1 };
  const n = v.sim.nodes[0], before = pos(v), steps = v.sim.steps;
  v.canvas.fire("pointerdown", { clientX: n.x, clientY: n.y });
  assert.equal(v.drag.node, n); assert.equal(n.fx, n.x); assert.ok(v.sim.alpha >= 0.3, "reheat 0.3");
  frames(20); assert.ok(v.sim.steps > steps, "끄는 동안 힘 계산");
  v.canvas.fire("pointermove", { clientX: n.x + 60, clientY: n.y + 40 }); frames(30);
  assert.equal(n.x, n.fx); assert.ok(moved(before, pos(v)) >= 25, "이웃이 따라온다");
  v.canvas.fire("pointerup"); assert.equal(n.fx, null);
  for (let i = 0; i < 1500 && v.sim.alpha > G.LIVE.rest; i++) frames(1);
  assert.ok(v.sim.alpha <= G.LIVE.rest); const st = v.sim.steps, p0 = pos(v);
  frames(30); assert.equal(v.sim.steps, st, "식은 뒤 힘 계산 없음"); assert.ok(moved(p0, pos(v)) >= 25, "출렁임으로 돌아옴");
  v.destroy();
});

test("⑥ 큰 그래프 한도: 걸음 간격·꺼짐, 간격은 시각 기준(주사율과 무관)", () => {
  assert.deepEqual([50, 500, 2000, 2001, 3000, 3001, 5000, 5001, 20000].map(G.liveStride), [1, 1, 1, 2, 2, 4, 4, 0, 0]);
  const v = make(2500); // 간격 2
  settle(v, 4000); let calls = 0; const d = v.sim.drift.bind(v.sim); v.sim.drift = (...a) => { calls++; return d(...a); };
  frames(60); assert.ok(calls >= 28 && calls <= 32, "60Hz 60프레임 → 약 30 걸음, 실제 " + calls);
  calls = 0; frames(144, 1000 / 144); assert.ok(calls >= 26 && calls <= 36, "144Hz 144프레임(1초) → 초당 30 걸음 안팎(프레임 단위로 잘려 약 29), 실제 " + calls);
  v.destroy();
  const big = make(6000);
  assert.equal(big.liveOn(), false, "한도를 넘으면 늘 출렁임 끔");
  for (let i = 0; i < 2000 && queue.size; i++) frames(1);
  assert.equal(queue.size, 0, "한도를 넘은 그래프는 식으면 멈춤");
  big.destroy();
});

test("⑦ 닫으면 고리가 끊긴다: 남는 프레임·관찰자·문서 듣기 없음, 뒤늦은 호출도 못 잇는다", () => {
  const before = (docListeners.get("visibilitychange") || new Set()).size;
  const v = make(30); settle(v);
  assert.equal((docListeners.get("visibilitychange") || new Set()).size, before + 1);
  assert.equal(queue.size, 1);
  v.destroy();
  assert.equal(queue.size, 0, "남는 requestAnimationFrame 없음");
  assert.equal((docListeners.get("visibilitychange") || new Set()).size, before);
  assert.ok(!v.ro.live && !v.io.live, "크기·교차 관찰자 끊김");
  assert.equal(mql.ls.size, 0);
  v.animate(); v.requestDraw(); v.onEnv(); assert.equal(queue.size, 0);
  v.refresh(); assert.equal(queue.size, 0, "닫은 뒤 refresh 도 프레임을 안 건다");
});

test("refresh 때 출렁임 오프셋은 기준 자리에 안 들어간다(다시 그려도 한 방향으로 밀리지 않음)", () => {
  const v = make(30); settle(v); frames(100);
  const base = v.sim.nodes.map((p) => [p.x - p.ox, p.y - p.oy]);
  v.refresh();
  v.sim.nodes.forEach((p, i) => { assert.equal(p.x, base[i][0]); assert.equal(p.y, base[i][1]); });
  v.destroy();
});

run();
