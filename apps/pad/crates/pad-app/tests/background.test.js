// 설정 '배경 설정' = 카드 바탕 한 줄(R0645, 사용자 2026-11-22 "셋 다 기본 없애줘. 딥만 남기고 배경 번짐도 빼줘 그걸로 최종이야").
// 번짐·칸 불투명·테마 고르기 시험은 걷고, 아래는 ① 잔재 없음 ② 판 불투명(CSS 계약) ③ 카드 바탕 조절(저장·미리 보기·취소). 화면 합성은 browser_smoke 22·D1.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
const web = path.join(__dirname, "../web");
const read = (f) => fs.readFileSync(path.join(web, f), "utf8");
const source = read("background.js");
const KEY = "odyssey.pad.card", OLD_KEY = "odyssey.pad.bg";
function boot(storage = new Map(), blocked = false) {
  class El {
    constructor(tag) { this.tag = tag; this.children = []; this.events = {}; this.styles = new Map(); }
    setAttribute(k, v) { this[k] = String(v); }
    append(...els) { this.children.push(...els); }
    addEventListener(k, fn) { this.events[k] = fn; }
    fire(k) { this.events[k](); }
    find(cls) { return this.className?.split(" ").includes(cls) ? this : this.children.map((e) => e?.find?.(cls)).find(Boolean); }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const root = new El("html");
  root.style = { setProperty: (k, v) => root.styles.set(k, v), removeProperty: (k) => root.styles.delete(k), getPropertyValue: (k) => root.styles.get(k) || "" };
  const window = {};
  vm.runInNewContext(source, {
    window,
    document: { documentElement: root, createElement: (tag) => { const el = new El(tag); el.style = { setProperty: (k, v) => el.styles.set(k, v) }; return el; } },
    localStorage: {
      getItem(k) { if (blocked) throw Error("저장 차단"); return storage.get(k) ?? null; },
      setItem(k, v) { if (blocked) throw Error("저장 차단"); storage.set(k, v); },
    },
  });
  return { root, api: window.padBackground, window };
}
const stored = (raw) => boot(new Map([[KEY, raw]]));
const prop = (app) => app.root.styles.get("--card-op") ?? null;

test("잔재 없음: 번짐 캔버스·고리·띠·디더링·테마 고르기·첫 실행 테마 훅·칸 불투명·떠 있는 창 덮개가 코드·CSS 어디에도 없다", () => {
  const gone = /bleed|paintBleed|paintFloats|ditherNoise|canvas|data-skin|dataset\.skin|SKINS|padDefaultSkin|SMOKE_SKIN|bgimg|--aur|float-tint|float-img|--float-op|app-bg|data-bg|dataset\.bg\b/;
  for (const f of ["background.js", "background.css", "deep.css", "loop.css", "index.html"]) {
    const text = read(f).replace(/\/\*[\s\S]*?\*\//g, "").split("\n").filter((l) => !/^\s*\/\//.test(l)).join("\n");
    assert.doesNotMatch(text, gone, f + " 에 번짐·테마 잔재");
  }
  assert.ok(!fs.existsSync(path.join(web, "skin.css")), "skin.css 는 deep.css 로 옮겨 이름도 없다");
  const html = read("index.html");
  assert.match(html, /href="deep\.css"/); assert.doesNotMatch(html, /skin\.css/);
  assert.ok(html.indexOf('href="loop.css"') < html.indexOf('href="deep.css"'), "deep.css 는 loop.css 뒤");
  assert.deepEqual(Object.keys(boot().api).sort(), ["CARD", "applyCard", "bgSettings", "cardNow", "loadCard", "setCard"], "공개 함수는 카드 바탕 것뿐(cardNow·setCard 는 껍데기 설정 탭 줄용, R0746 나2)");
  assert.equal(boot().root.dataset, undefined, "html 에 data-* 를 걸지 않는다");
});
test("판 불투명(deep.css 계약): 창 바탕 #0c0d11, 판 #23262f → #0d0e12 알파 없음, 뒤 흐림 없음, 칸 불투명 없음, 떠 있는 창은 불투명 판 + 테두리·그늘, primary 주황", () => {
  const deep = read("deep.css"), loop = read("loop.css");
  const tokens = /:root \{([^}]*)\}/.exec(deep)[1];
  assert.match(tokens, /--bg: #0c0d11/); assert.match(tokens, /--plate-a: #23262f; --plate-b: #0d0e12/);
  assert.match(deep, /--plate-fill: linear-gradient\(to bottom right, var\(--plate-a\), var\(--plate-b\)\)/, "판은 두 색 그라데이션 하나, color-mix 알파 없음");
  assert.ok(!/backdrop-filter/.test((deep + loop).replace(/\/\*[\s\S]*?\*\//g, "")) && !/color-mix\([^)]*--plate-(a|b)\b/.test(deep), "뒤 흐림·판 비침 없음");
  assert.match(tokens, /--acc-hi: #ffba52; --acc-mid: #ff8f2e; --acc-lo: #ef602d/); assert.match(tokens, /--primary: var\(--acc-mid\)/);
  assert.match(tokens, /opacity='\.24'/, "도형 불투명 .24");
  assert.match(deep, /background-size: calc\(var\(--plate-w\) \* \.26\) calc\(var\(--plate-w\) \* \.26\)/, "한 변 = 판 너비의 0.26");
  const list = (css) => /:is\((\.menu, #ask \.box[^)]*)\)|^(\.menu, #ask \.box[^{]*)\{/m.exec(css);
  const a = list(loop), b = list(deep);
  assert.equal((a[1] ?? a[2]).trim(), (b[1] ?? b[2]).trim(), "떠 있는 창 목록이 loop.css 와 deep.css 에서 같다");
  assert.match(loop, /\.menu, #ask \.box[^{]*\{\s*background: linear-gradient\(to bottom right, var\(--plate-a\), var\(--plate-b\)\);/, "떠 있는 창 바탕은 불투명 판");
  assert.match(deep, /border-color: var\(--float-edge\) !important/); assert.match(deep, /box-shadow: var\(--float-sh\)/);
  assert.match(tokens, /--card-op: 15%/);
});
test("카드 바탕 저장: 저장값이 없으면 기본(CSS 15%), 정수 글자 하나만 읽고 0~60 으로 자르고, 저장 접근이 막혀도 뜬다", () => {
  assert.equal(boot().api.CARD.def, 15);
  assert.equal(prop(boot()), null, "저장값 없음 → 덧씌우지 않고 CSS 기본");
  assert.equal(prop(stored("30")), "30%");
  assert.equal(prop(stored("0")), "0%");
  assert.equal(prop(stored("999")), "60%", "범위 밖은 자름");
  for (const raw of ["", "abc", "-5", "12.5", "1e2", '{"v":3}', "null"]) assert.equal(prop(stored(raw)), null, JSON.stringify(raw));
  assert.equal(boot(new Map(), true).api.loadCard(), null, "저장 접근 차단");
  const blocked = boot(new Map(), true), s = blocked.api.bgSettings();
  s.el.find("set-bg-card").value = "22"; s.el.find("set-bg-card").fire("input"); s.save();
  assert.equal(prop(blocked), "22%", "저장이 막혀도 이번 화면에는 반영");
});
test("옛 번짐 저장값(odyssey.pad.bg)은 읽지도 지우지도 않는다", () => {
  const raw = JSON.stringify({ v: 3, skin: "base", s1: 45, c1: "#ff0000", panel: 40, card: 33 }), storage = new Map([[OLD_KEY, raw]]);
  const app = boot(storage);
  assert.equal(prop(app), null, "옛 card 값 33 을 안 읽는다");
  const s = app.api.bgSettings(); s.el.find("set-bg-card").value = "10"; s.el.find("set-bg-card").fire("input"); s.save();
  assert.equal(storage.get(OLD_KEY), raw); assert.equal(storage.get(KEY), "10");
  assert.equal(app.root.styles.size, 1, "html 에 덧씌우는 변수는 --card-op 하나");
});
test("설정: 카드 바탕 한 줄(미닫이+숫자 칸)·이름·범위, 미리 보기·저장·취소 원복, 숫자 칸 자르기, 채움 끝 --pf", () => {
  const storage = new Map([[KEY, "40"]]), app = boot(storage), s = app.api.bgSettings(), el = s.el;
  const r = el.find("set-bg-card"), n = el.find("set-bg-num-card");
  assert.equal(el.find("bg-knob").children.length, 4, "이름·미닫이·숫자 칸·단위 한 줄");
  assert.equal(el.children.filter((c) => c.className === "bg-knob").length, 1, "줄은 하나");
  for (const k of ["set-bg-on", "set-skin", "set-bg-c1", "set-bg-s1", "set-bg-panel", "set-bg-reset"]) assert.equal(el.find(k), undefined, k);
  assert.equal(r["aria-label"], "카드 바탕"); assert.equal(n["aria-label"], "카드 바탕 숫자");
  assert.deepEqual([r.min, r.max, r.step, n.min, n.max, n.step, n.type], ["0", "60", "1", "0", "60", "1", "number"]);
  assert.deepEqual([r.value, n.value], ["40", "40"], "저장값에서 시작");
  assert.equal(r.styles.get("--pf"), String(40 / 60));
  r.value = "55"; r.fire("input");
  assert.equal(n.value, "55"); assert.equal(prop(app), "55%", "미리 보기"); assert.equal(storage.get(KEY), "40", "저장 전에는 저장소 그대로");
  n.value = "99"; n.valueAsNumber = 99; n.fire("input");
  assert.equal(r.value, "60", "범위 밖은 잘라 맞춤(미닫이)"); assert.equal(n.value, "99", "치는 동안 칸 글은 그대로");
  n.fire("change"); assert.equal(n.value, "60", "칸을 떠나면 잘라 맞춘 글");
  n.value = "20.6"; n.valueAsNumber = 20.6; n.fire("input"); assert.equal(r.value, "21", "1 단위");
  n.value = ""; n.valueAsNumber = NaN; n.fire("change"); assert.equal(n.value, "21", "비면 지금 값으로 되돌림");
  s.revert();
  assert.equal(prop(app), "40%", "취소는 열기 전 값"); assert.equal(storage.get(KEY), "40");
  const t = app.api.bgSettings(); t.el.find("set-bg-card").value = "12"; t.el.find("set-bg-card").fire("input"); t.save();
  assert.equal(storage.get(KEY), "12"); assert.equal(prop(app), "12%"); assert.equal(prop(boot(storage)), "12%", "다시 열어도 같음");
  const u = app.api.bgSettings(); assert.equal(u.el.find("set-bg-card").value, "12");
});
test("설정: 저장값이 없으면 기본 15 로 뜨고, 건드리지 않고 저장하면 아무것도 적지 않는다(기본 그대로)", () => {
  const storage = new Map(), app = boot(storage), s = app.api.bgSettings();
  assert.equal(s.el.find("set-bg-card").value, "15"); assert.equal(s.el.find("set-bg-num-card").value, "15");
  s.save();
  assert.equal(storage.has(KEY), false); assert.equal(prop(app), null);
});
