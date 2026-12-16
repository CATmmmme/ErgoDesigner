// web/regions/mechanism_book.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_mechanism_book_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/mechanism_book.js");
const test = require("node:test"), assert = require("node:assert/strict");
const MFt = require("../web/regions/mechanism_figure.js");
const kinds = mod.BOOK_KINDS();
test("메커니즘북 기구마다 도식이 그려지고 입력 각을 바꾸면 자세가 바뀐다", () => {
  for (const k of kinds) {
    const m = MFt.model(k, "qualitative", null);
    assert.ok(m, k);
    const a = MFt.svgOf(m, 0), b = MFt.svgOf(m, 100);
    assert.ok(a.length > 3000, `${k} 도식이 너무 짧다`);
    assert.notEqual(a, b, `${k} 각이 바뀌어도 그림이 같다`);
    if (!MFt.FIGURES[k].unbounded) assert.equal(a, MFt.svgOf(m, 360), `${k} 한 바퀴 뒤 같은 그림이어야 한다`);
    assert.ok(MFt.FIGURES[k].motion.length === 2 && MFt.FIGURES[k].name);
  }
});
test("기구 열세 개 모두 그림 경계가 카드(viewBox) 안에 든다 — 한 바퀴 어느 각에서도", () => {
  const all = Object.keys(MFt.FIGURES);
  assert.equal(all.length, 13);
  for (const k of all) {
    const m = MFt.model(k, "qualitative", null), P = MFt.projection(m);
    for (let t = 0; t < 360; t += 30) {
      if (!MFt.FIGURES[k].free && !MFt.poseAt(m, t)) continue;
      const b = MFt.boundsOf(MFt.markup(m, P, t));
      assert.ok(b.x0 >= 0 && b.y0 >= 0 && b.x1 <= MFt.W && b.y1 <= P.H, `${k} t=${t} 경계 ${JSON.stringify(b)} 가 0..${MFt.W}×0..${P.H} 밖`);
    }
  }
});
// 표시값 부호와 그림 회전 방향 대조(R4): 기어 맞물림은 반대(mechanism.js 기어열 시험), 벨트는 같은 방향, 웜은 나사 흐름과 웜휠 맞물림 쪽이 같은 방향.
test("벨트: 종동 풀리는 표시값(+종동 각)과 같은 방향으로 돈다", () => {
  const { beltPhase, BELT_TEETH } = mod;
  const status = MFt.FIGURES.belt.status;
  for (const t of [22, 90, 200]) {
    assert.ok(beltPhase(0, t) > 0 && beltPhase(1, t) > 0, `t=${t}: 열린 벨트인데 두 풀리가 반대로 돈다`);
    assert.ok(Math.abs(beltPhase(1, t) / beltPhase(0, t) - BELT_TEETH[0] / BELT_TEETH[1]) < 1e-12);
  }
  assert.match(status({}, 22), /구동 22° · 종동 14°/);
  assert.ok(Math.abs(beltPhase(1, 22) * 180 / Math.PI - 14) < 0.1);
});
test("웜: 나사 무늬가 흐르는 쪽과 웜휠 맞물림 쪽이 같은 방향이고 속도도 같다", () => {
  const { wormPhase, wheelPhase, WORM_TEETH } = mod;
  const pitchR = (WORM_TEETH * MFt.kit.MOD) / 2;
  const dt = 1e-3;
  for (const t of [0, 100, 500]) {
    const dWorm = wormPhase(t + dt) - wormPhase(t), dWheel = wheelPhase(t + dt) - wheelPhase(t);
    const flankVx = -dWorm / dt; // 오른나사 무늬 x = c − 위상 (리드 2π mm/회전 = 1 mm/rad)
    const rimVx = -pitchR * dWheel / dt; // 웜휠 윗면(웜 아래쪽과 맞닿는 곳)은 + 회전에서 −x 로 간다
    assert.ok(Math.abs(flankVx - rimVx) < 1e-6, `t=${t}: 웜 나사 흐름 ${flankVx} 와 웜휠 맞물림 쪽 ${rimVx} 가 어긋난다`);
  }
  assert.match(MFt.FIGURES.worm.status({}, 360), /웜 1\.00 회전 · 웜휠 15\.0°/);
});
test("정성 도식 카드가 뜬다", () => {
  for (const k of kinds) {
    const m = MFt.model(k, "qualitative", null);
    const doc = { createElement: (t) => ({ tag: t, className: "", children: [], append(...c) { this.children.push(...c); }, setAttribute() {}, addEventListener() {}, set textContent(v) { this.text = v; } }), createElementNS: () => ({ setAttribute() {}, set innerHTML(v) { this.html = v; } }) };
    const card = MFt.mount(doc, m, { still: true });
    assert.equal(card.state.t, 0);
  }
});
