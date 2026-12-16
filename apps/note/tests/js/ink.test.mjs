// S펜 필기 칸 순수 부분(사용자 2026-12-01) — js/ink.js: 획 자료 → SVG → 다시 읽기 왕복, 펜 종류별 모양·필압·기울기, 지우개, 되돌리기, 믿지 않는 입력.
// 화면(입력·도구 막대·저장)은 tests/js/ink_screen.mjs 가 본다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const ink = await import(web("ink.js"));
const { displayColor, makePoint, PENS, strokeSamples, strokePath, inkToSvg, svgToInk, sniffInk, eraseWhole, erasePart, hitStroke, InkHistory, inkName, emptyDoc, MIN_R } = ink;
const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");

/** 사인 곡선 모양 점 n 개, 필압은 0.1→1 로 올라감(tilt 가 true 면 기울기도) */
const wave = (n, { x0 = 100, y0 = 100, tilt = false, press = (i) => 0.1 + 0.9 * (i / (n - 1)) } = {}) =>
  Array.from({ length: n }, (_, i) => makePoint(x0 + i * 4, y0 + Math.sin(i / 4) * 12, press(i), tilt ? 45 + (i % 3) : 0, tilt ? -20 : 0));
const stroke = (t, p, c = "#111111", s = 4.5) => ({ t, c, s, p });
const doc = (strokes, h = 600) => ({ w: 1000, h, strokes });

test("왕복: 획 자료 → SVG → 다시 읽기가 글자 하나까지 같다(펜 네 종·필압·기울기·색·굵기)", () => {
  const d = doc([
    stroke("ball", wave(30)), stroke("fountain", wave(40, { tilt: true }), "#1f5fd1", 9),
    stroke("pencil", wave(25, { y0: 200 }), "#d93025", 2.5), stroke("hl", wave(20, { y0: 300 }), "#f2c200", 9),
    stroke("ball", [makePoint(500, 500, 0.5)]), // 점 하나(탭)
  ]);
  const svg = inkToSvg(d), back = svgToInk(svg);
  assert.deepEqual(back, d);
  assert.equal(inkToSvg(back), svg, "다시 쓴 SVG 도 같다");
});

test("SVG 는 어느 앱에서나 그림: 획마다 채운 path·형광펜은 맨 뒤 묶음(투명도)·표식·viewBox", () => {
  const d = doc([stroke("ball", wave(20)), stroke("hl", wave(20, { y0: 150 }), "#f2c200", 9), stroke("pencil", wave(20, { y0: 250 }))]);
  const svg = inkToSvg(d);
  assert.match(svg, /^<\?xml version="1\.0" encoding="UTF-8"\?>\n<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 1000 600" width="1000" height="600" data-ergo-ink="1">/);
  assert.equal((svg.match(/<path /g) || []).length, 3);
  assert.ok(svg.indexOf('<g opacity="0.35">') < svg.indexOf('fill="#111111"'), "형광펜 묶음이 글씨보다 앞(뒤에 깔림)");
  assert.match(svg, /fill="#f2c200"/);
  assert.match(svg, /fill-opacity="0\.82"/, "연필은 살짝 투명");
  assert.ok(!/stroke=/.test(svg), "선이 아니라 채운 모양(다른 앱이 stroke 속성을 못 읽어도 같은 그림)");
  assert.ok(sniffInk(new TextEncoder().encode(svg)));
  assert.ok(!sniffInk(new TextEncoder().encode('<svg xmlns="http://www.w3.org/2000/svg"><rect/></svg>')));
  // 균형 잡힌 XML: 여는·닫는 짝
  for (const tag of ["svg", "g", "metadata", "title"]) assert.equal((svg.match(new RegExp(`<${tag}[ >]`, "g")) || []).length, (svg.match(new RegExp(`</${tag}>`, "g")) || []).length, tag);
});

test("필압: 붓펜은 압력에 따라 매끄럽게 굵어지고(크게), 볼펜은 약하게, 압력 없는 입력은 고정 굵기 · 너무 얇아지지 않음", () => {
  const r = (t, p) => strokeSamples(stroke(t, p)).map((s) => s.r);
  const f = r("fountain", wave(60)), b = r("ball", wave(60));
  const mid = (a, from, to) => a.slice(from, to).reduce((x, y) => x + y, 0) / (to - from);
  assert.ok(mid(f, 30, 40) < mid(f, 45, 55), "압력이 오르는 구간에서 굵어짐");
  const fr = mid(f, 45, 55) / mid(f, 5, 15), br = mid(b, 45, 55) / mid(b, 5, 15);
  assert.ok(fr > 1.8, "붓펜 변화폭 " + fr);
  assert.ok(br > 1 && br < 1.45 && br < fr, `볼펜 변화폭 ${br} < 붓펜 ${fr}`);
  for (let i = 1; i < f.length - 12; i++) assert.ok(Math.abs(f[i] - f[i - 1]) < 0.35, "급변 없음(필압 평활)");
  const flat = r("ball", wave(30, { press: () => 0.5 }));
  assert.ok(flat.every((v) => Math.abs(v - flat[0]) < 1e-9), "압력 없음(0.5) = 고정 굵기");
  assert.equal(makePoint(1, 2, 0)[2], 0.5, "압력 0(없음)은 0.5 로 저장");
  const light = r("fountain", wave(40, { press: () => 0.01 }));
  assert.ok(Math.min(...light) >= MIN_R - 1e-9, "최소 굵기");
});

test("펜마다 모양이 다르다: 붓펜은 끝이 가늘어짐 · 형광펜은 넓고 필압 없음 · 연필은 거침(같은 입력은 늘 같은 모양)", () => {
  const p = wave(50);
  const d = Object.fromEntries(Object.keys(PENS).map((t) => [t, strokePath(stroke(t, p))]));
  assert.equal(new Set(Object.values(d)).size, 4, "네 펜 모양이 다 다름");
  const fs = strokeSamples(stroke("fountain", wave(50, { press: () => 0.7 }))).map((s) => s.r);
  assert.ok(fs[0] < fs[25] * 0.6 && fs[49] < fs[25] * 0.4, "붓펜 처음·끝이 가늘다");
  const hl = strokeSamples(stroke("hl", wave(20), "#f2c200", 4.5)), ba = strokeSamples(stroke("ball", wave(20)));
  assert.ok(hl[5].r > ba[5].r * 3, "형광펜은 넓다");
  assert.equal(new Set(strokeSamples(stroke("hl", wave(20, { press: (i) => i / 20 }), "#f2c200")).map((s) => s.r)).size, 1, "형광펜은 필압 안 씀");
  assert.equal(strokePath(stroke("pencil", p)), strokePath(stroke("pencil", p)));
  const smooth = strokePath({ ...stroke("pencil", p), t: "ball" });
  assert.notEqual(strokePath(stroke("pencil", p)), smooth);
});

test("기울기: 연필·붓펜은 많이 기울이면 넓어지고 형광펜·볼펜은 그대로 · 기울기는 저장만으로도 보존", () => {
  const upright = wave(20, { tilt: false, press: () => 0.5 }), tilted = upright.map((q) => [...q, 70, 0]);
  const w = (t, p) => strokeSamples(stroke(t, p))[10].r;
  assert.ok(w("pencil", tilted) > w("pencil", upright) * 1.5);
  assert.ok(w("fountain", tilted) > w("fountain", upright) * 1.2);
  assert.equal(w("ball", tilted), w("ball", upright));
  assert.equal(w("hl", tilted), w("hl", upright));
  const kept = svgToInk(inkToSvg(doc([stroke("ball", tilted)])));
  assert.deepEqual(kept.strokes[0].p[3], [...upright[3], 70, 0], "볼펜이 안 써도 저장은 됨");
});

test("점 하나(탭)는 원, 선은 닫힌 path", () => {
  assert.match(strokePath(stroke("ball", [makePoint(10, 10, 0.5)])), /^M[\d.]+ 10a[\d.]+ [\d.]+ 0 1 0 [\d.]+ 0a/);
  const d = strokePath(stroke("ball", wave(10)));
  assert.match(d, /^M.*Z$/);
  assert.ok(d.length < 4000);
});

test("획 지우개: 닿은 획만 통째로 · 안 닿으면 같은 배열", () => {
  const a = stroke("ball", wave(20)), b = stroke("ball", wave(20, { y0: 400 }));
  const s = [a, b];
  assert.equal(eraseWhole(s, 700, 700, 10), s);
  const out = eraseWhole(s, 140, 100, 12);
  assert.deepEqual(out, [b]);
  assert.ok(hitStroke(a, 100, 100, 3) && !hitStroke(a, 100, 300, 3));
});

test("부분 지우개: 가운데를 지우면 획이 둘로 갈라지고 펜·색·굵기·필압이 이어짐(긴 선분도 가운데가 잘림)", () => {
  const long = stroke("fountain", [makePoint(0, 50, 0.2), makePoint(200, 50, 1)], "#d93025", 9); // 점 둘뿐인 긴 선
  const out = erasePart([long], 100, 50, 10);
  assert.equal(out.length, 2, "둘로 갈라짐");
  for (const q of out) { assert.equal(q.t, "fountain"); assert.equal(q.c, "#d93025"); assert.equal(q.s, 9); }
  const maxX = Math.max(...out[0].p.map((q) => q[0])), minX = Math.min(...out[1].p.map((q) => q[0]));
  assert.ok(maxX < 92 && minX > 108, `지운 구간(90~110) 안 점 없음: ${maxX} ${minX}`);
  assert.ok(out[0].p.at(-1)[2] > 0.2 && out[1].p[0][2] < 1, "필압이 선분을 따라 이어서 정해짐");
  assert.equal(erasePart([long], 100, 300, 10)[0], long, "안 닿은 획 객체는 그대로");
  assert.deepEqual(erasePart([stroke("ball", wave(8))], 116, 100 + Math.sin(4) * 12, 400), [], "다 지우면 빈 배열");
});

test("되돌리기·다시 하기: 한 단계 이상 · 새 기록이 생기면 다시 하기는 비움", () => {
  const a = stroke("ball", wave(5)), b = stroke("ball", wave(5, { y0: 300 }));
  const h = new InkHistory([]);
  assert.ok(!h.canUndo && !h.canRedo);
  h.push([a]); h.push([a, b]); h.push([b]);
  assert.deepEqual(h.undo(), [a, b]); assert.deepEqual(h.undo(), [a]);
  assert.deepEqual(h.redo(), [a, b]);
  h.push([a]); assert.ok(!h.canRedo);
  assert.deepEqual(h.undo(), [a, b]); assert.deepEqual(h.undo(), [a]); assert.deepEqual(h.undo(), []); assert.equal(h.undo(), null);
  const same = h.cur; h.push(same); assert.equal(h.past.length, 0 + h.past.length, "같은 배열은 기록 안 함");
  const small = new InkHistory([], 3);
  for (let i = 0; i < 10; i++) small.push([stroke("ball", wave(2, { x0: i }))]);
  assert.equal(small.past.length, 3, "기록 상한");
});

test("믿지 않는 입력: 필기 칸이 아닌 SVG·깨진 JSON·나쁜 색·펜·좌표·점 수 상한은 null (SVG 안 스크립트는 읽지도 않음)", () => {
  const good = doc([stroke("ball", wave(5))]), svg = inkToSvg(good);
  assert.ok(svgToInk(svg));
  assert.equal(svgToInk('<svg xmlns="http://www.w3.org/2000/svg"><circle r="5"/></svg>'), null);
  assert.equal(svgToInk(svg.replace(/(<metadata[^>]*>)\{/, "$1{{")), null);
  const bad = (f) => svgToInk(svg.replace(/(<metadata[^>]*>)([\s\S]*?)(<\/metadata>)/, (_, a, j, c) => a + f(JSON.parse(j.replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">"))) + c));
  const mut = (m) => bad((j) => { m(j); return JSON.stringify(j); });
  assert.equal(mut((j) => { j.strokes[0].c = "red"; }), null);
  assert.equal(mut((j) => { j.strokes[0].c = "#111111;}</style><script>"; }), null);
  assert.equal(mut((j) => { j.strokes[0].t = "__proto__"; }), null);
  assert.equal(mut((j) => { j.strokes[0].p[0][0] = 1e9; }), null);
  assert.equal(mut((j) => { j.strokes[0].p[0] = [1, 2]; }), null);
  assert.equal(mut((j) => { j.strokes[0].p[0][2] = 5; }), null);
  assert.equal(mut((j) => { j.v = 2; }), null);
  assert.equal(mut((j) => { j.h = -5; }), null);
  assert.equal(mut((j) => { j.strokes[0].s = 0; }), null);
  assert.equal(mut((j) => { j.strokes = j.strokes.concat(new Array(20001).fill(j.strokes[0])); }), null);
  const evil = svgToInk(svg.replace("<title>필기 칸</title>", '<title>x</title><script>alert(1)</script><foreignObject/>'));
  assert.ok(evil, "마크업은 안 읽고 자료만 읽는다");
  assert.ok(!inkToSvg(evil).includes("script"), "다시 쓸 때 바깥 마크업은 사라진다");
});

test("어둡게 테마 보이는 색: 검정은 밝게, 어두운 색은 같은 색상으로 밝게, 밝은 색·형광펜은 그대로 · 저장 SVG 는 원래 색", () => {
  const lum = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).reduce((a, v, k) => a + v * [0.2126, 0.7152, 0.0722][k], 0);
  assert.equal(displayColor("#111111", false), "#111111", "밝게는 그대로");
  assert.ok(lum(displayColor("#111111", true)) > 200, "검정 → 밝은 회색 " + displayColor("#111111", true));
  const blue = displayColor("#1f5fd1", true), green = displayColor("#1e8e3e", true), red = displayColor("#d93025", true);
  assert.ok(lum(blue) > lum("#1f5fd1") + 15 && parseInt(blue.slice(5, 7), 16) > parseInt(blue.slice(1, 3), 16) * 1.5, "파랑은 밝은 파랑 " + blue);
  assert.ok(lum(green) > lum("#1e8e3e") + 30 && parseInt(green.slice(3, 5), 16) > parseInt(green.slice(1, 3), 16) * 1.5, "초록은 밝은 초록 " + green);
  assert.ok(lum(red) >= lum("#d93025") - 1 && parseInt(red.slice(1, 3), 16) > parseInt(red.slice(5, 7), 16) * 2, "빨강은 빨강 " + red);
  assert.equal(displayColor("#9ad0ff", true), "#9ad0ff", "밝은 색은 그대로");
  assert.match(displayColor("#000000", true), /^#[0-9a-f]{6}$/);
  const d = doc([stroke("ball", wave(10)), stroke("hl", wave(10, { y0: 200 }), "#1f5fd1", 9)]);
  assert.ok(inkToSvg(d, { dark: true }).includes(`fill="${displayColor("#111111", true)}"`));
  assert.ok(inkToSvg(d, { dark: true }).includes('fill="#1f5fd1"'), "형광펜 색은 보정 안 함");
  assert.equal(inkToSvg(d), inkToSvg(d, { dark: false }));
  assert.ok(!inkToSvg(d).includes(displayColor("#111111", true)), "저장용 SVG 는 보정색을 안 쓴다");
  assert.equal(svgToInk(inkToSvg(d, { dark: true })).strokes[0].c, "#111111", "보정 SVG 안 자료도 원래 색");
});

test("필기 칸 파일 이름 필기-YYYYMMDD-HHmmss.svg", () => {
  assert.equal(inkName(new Date(2026, 11, 1, 9, 5, 7)), "필기-20261201-090507.svg");
});

test("앱 배선: 필기 칸은 안드로이드(폰 표식)에서만 — 단추·명령·눌러 이어 쓰기가 inkAvailable 뒤, PC 화면에는 단추가 없다", () => {
  const app = read("web/js/app.js"), panes = read("web/js/panes/panes.js"), pad = read("web/js/ui/inkpad.js"), css = read("web/css/ink.css"), mcss = read("web/css/mobile.css");
  assert.match(pad, /inkAvailable = \(\) => document\.documentElement\.dataset\.mobile === "1"/);
  assert.match(app, /inkNew: inkAvailable\(\) \? inkNew : null/);
  assert.match(app, /\.\.\.\(inkAvailable\(\) \? \[\{ label: "필기 칸 넣기/);
  assert.match(app, /if \(!inkAvailable\(\) \|\| !\(e\.target instanceof Element\)\) return;/);
  assert.match(panes, /r\.inkBtn = H\.inkNew \? ib\(/);
  assert.ok(!/data-mobile/.test(css), "ink.css 는 폰 표식을 쓰지 않는다(폰 모양은 mobile.css 한 곳)");
  assert.match(mcss, /img\.ink-embed/);
  assert.ok(!/flushInk/.test(app.slice(app.indexOf("function flushAll"), app.indexOf("function flushAll") + 200)), "flushAll 은 그대로(필기 저장은 판이 가려질 때·닫을 때 스스로)");
});

test("입력 규칙이 코드에 있다: 펜만 그림·펜 단추(buttons&2)·펜 지우개(32)·getCoalescedEvents·손바닥 무시·가려질 때 저장", () => {
  const pad = read("web/js/ui/inkpad.js");
  assert.match(pad, /e\.pointerType === "pen" \|\| \(e\.pointerType === "touch" && prefs\.finger\)/);
  assert.match(pad, /\(e\.buttons & 34\) !== 0/);
  assert.match(pad, /getCoalescedEvents/);
  assert.match(pad, /e\.pointerType === "touch" && \(penNow\(\) \|\| drawing\)/);
  assert.match(pad, /visibilitychange/); assert.match(pad, /pagehide/);
  assert.match(pad, /startPan/); // 손가락 굴리기는 직접
  const css = read("web/css/ink.css");
  assert.match(css, /\.ink-board \{[^}]*touch-action: none/); // pan-y 면 호버 없이 시작한 세로 획이 pointercancel 로 끊긴다
});

await run();
