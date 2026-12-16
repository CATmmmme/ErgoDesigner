// 카드 바탕(R0645, 사용자 2026-11-22 "딥만 남기고 배경 번짐도 빼줘 그걸로 최종이야") — 설정 '모양' 에 남은 한 줄 js/ui/cardbg.js.
// 저장값 읽기·범위 자르기, 설정 묶음(미닫이·숫자 칸·저장·취소·기본값), 옛 키 odyssey.bg·odyssey.skin 을 읽지도 지우지도 않는지.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} };
globalThis.window ??= { addEventListener() {} };
const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");
const KEY = "odyssey.card", PROP = "--bgimg-card";
let seq = 0;

// 저장값을 넣고 cardbg.js 를 새로 평가한다(가짜 DOM). 돌려줌: { m, props, store, nodes, reads, restore }
async function boot(stored, { blocked = false, def = "15%" } = {}) {
  const nodes = [], props = new Map(), reads = [];
  globalThis.h = (tag, a = {}, ...kids) => { const e = { tag, ...a, children: kids.flat(), events: {}, style: { setProperty() {} }, addEventListener(k, f) { this.events[k] = f; } }; nodes.push(e); return e; };
  const saved = { document: globalThis.document, localStorage: globalThis.localStorage, gcs: globalThis.getComputedStyle };
  const root = { style: { setProperty: (k, v) => props.set(k, v), removeProperty: (k) => props.delete(k), getPropertyValue: (k) => props.get(k) || "" } };
  globalThis.document = { addEventListener() {}, documentElement: root };
  globalThis.getComputedStyle = () => ({ getPropertyValue: () => def });
  const store = new Map(Object.entries(stored ?? {}));
  globalThis.localStorage = {
    getItem: (k) => { reads.push(k); if (blocked) throw Error("저장 차단"); return store.get(k) ?? null; },
    setItem: (k, v) => { if (blocked) throw Error("저장 차단"); store.set(k, v); },
    removeItem: (k) => { store.delete(k); },
  };
  const restore = () => Object.assign(globalThis, { document: saved.document, localStorage: saved.localStorage, getComputedStyle: saved.gcs });
  try {
    const code = read("web/js/ui/cardbg.js").replace(/^import \{ h \} .*;\r?\n/m, "const h=globalThis.h;\n") + `\n// 평가 ${++seq}`;
    return { m: await import("data:text/javascript," + encodeURIComponent(code)), props, store, nodes, reads, restore };
  } catch (e) { restore(); throw e; }
}
async function withBoot(stored, fn, opt) { const b = await boot(stored, opt); try { await fn(b); } finally { b.restore(); } }
const cls = (e) => String(e.class || "");
const node = (b, c) => b.nodes.filter((e) => cls(e).split(" ").includes(c)).at(-1);

test("기본(저장값 없음): 덧씌운 값 없음 — CSS 기본 15% 가 그대로", () => withBoot({}, (b) => {
  assert.equal(b.props.size, 0);
  assert.equal(b.m.loadCard(), null);
}));

test("저장값 0~60 한 숫자: 읽어 덧씌우고, 범위 밖은 끝 값·소수는 반올림·숫자가 아니면 버림", async () => {
  await withBoot({ [KEY]: "42" }, (b) => { assert.equal(b.props.get(PROP), "42%"); });
  await withBoot({ [KEY]: "999" }, (b) => assert.equal(b.m.loadCard(), 60));
  await withBoot({ [KEY]: "-5" }, (b) => assert.equal(b.m.loadCard(), 0));
  await withBoot({ [KEY]: "20.6" }, (b) => assert.equal(b.m.loadCard(), 21));
  await withBoot({ [KEY]: "abc" }, (b) => { assert.equal(b.m.loadCard(), null); assert.equal(b.props.size, 0); });
  await withBoot({ [KEY]: "" }, (b) => assert.equal(b.m.loadCard(), null));
});

test("옛 키 odyssey.bg·odyssey.skin 은 읽지도 지우지도 않는다(R0645)", () => withBoot({ "odyssey.bg": JSON.stringify({ v: 3, s1: 50, card: 33 }), "odyssey.skin": "base" }, (b) => {
  const s = b.m.cardSettings();
  s.save(); s.revert();
  assert.ok(!b.reads.includes("odyssey.bg") && !b.reads.includes("odyssey.skin"), `읽은 키: ${b.reads}`);
  assert.equal(b.store.get("odyssey.bg"), JSON.stringify({ v: 3, s1: 50, card: 33 }));
  assert.equal(b.store.get("odyssey.skin"), "base");
  assert.equal(b.props.size, 0, "옛 card 33 은 쓰지 않는다");
}));

test("설정: 한 줄 '카드 바탕' — 미닫이 0~60 1 단위·숫자 칸·단위·기본값 단추, 번짐·테마·스위치·색 입력 없음", () => withBoot({}, (b) => {
  const s = b.m.cardSettings();
  const range = node(b, "set-card"), field = node(b, "set-card-n");
  assert.equal(range.type, "range"); assert.equal(range.min, 0); assert.equal(range.max, 60); assert.equal(range.step, 1);
  assert.equal(field.type, "number"); assert.equal(range.value, "15"); assert.equal(field.value, "15");
  assert.equal(b.nodes.filter((e) => e.type === "range").length, 1);
  assert.equal(b.nodes.filter((e) => e.type === "color" || e.type === "checkbox" || e.tag === "select").length, 0);
  assert.ok(b.nodes.some((e) => cls(e).includes("set-card-reset")));
  const text = b.nodes.map((e) => String(e.text || "") + String(e["aria-label"] || "")).join(" ");
  assert.doesNotMatch(text, /번짐|테마|칸 불투명|세기|퍼짐|왼쪽 위|오른쪽 아래|스위치/);
  assert.ok(s.el);
}));

test("설정: 미닫이를 끌면 숫자 칸·화면 값이 따라오고, 저장은 이 한 숫자만, 취소는 저장값으로, 기본값은 비운다", () => withBoot({ [KEY]: "30" }, (b) => {
  const s = b.m.cardSettings();
  const range = node(b, "set-card"), field = node(b, "set-card-n");
  assert.equal(range.value, "30");
  range.value = "45"; range.events.input();
  assert.equal(field.value, "45"); assert.equal(b.props.get(PROP), "45%"); assert.equal(b.store.get(KEY), "30", "저장 전에는 안 쓴다");
  s.revert();
  assert.equal(b.props.get(PROP), "30%", "취소 = 저장값");
  range.value = "45"; range.events.input(); s.save();
  assert.equal(b.store.get(KEY), "45");
  node(b, "set-card-reset").events.click();
  assert.equal(range.value, "15"); assert.equal(b.props.has(PROP), false, "기본값 = 덧씌운 값 없음");
  s.save();
  assert.equal(b.store.has(KEY), false, "기본값으로 저장하면 키가 비어 있다");
}));

test("설정 숫자 칸: 직접 입력은 바로 따라가고(범위 안), 범위 밖은 칸을 떠날 때 잘라 맞추며, 비우면 되돌린다", () => withBoot({}, (b) => {
  b.m.cardSettings();
  const range = node(b, "set-card"), field = node(b, "set-card-n");
  field.value = "22"; field.events.input();
  assert.equal(range.value, "22"); assert.equal(b.props.get(PROP), "22%");
  field.value = "999"; field.events.input(); field.events.change();
  assert.equal(field.value, "60"); assert.equal(range.value, "60");
  field.value = "-3"; field.events.change();
  assert.equal(field.value, "0");
  field.value = ""; field.events.change();
  assert.equal(field.value, "0", "비우면 직전 값");
}));

test("저장 접근이 막혀도 열리고 설정은 화면에 반영", () => withBoot({}, (b) => {
  assert.equal(b.m.loadCard(), null);
  const s = b.m.cardSettings();
  const range = node(b, "set-card");
  range.value = "10"; range.events.input();
  assert.doesNotThrow(() => s.save());
  assert.equal(b.props.get(PROP), "10%");
}, { blocked: true }));

run();
