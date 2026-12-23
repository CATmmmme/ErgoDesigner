// 안 A 배치(사용자 2026-12-21): 모든 팩 도구의 선정기·부품 카드 — 근거를 펼치면 위 한 줄 [도식 | 입력칸 | 결과], 긴 것은 아래 전체 폭, 도식은 접힘·펼침 모두 카드 높이를 따라 커진다.
// 순수 값(적용 카드 종류·도식 높이 상한·접힌 도식 높이)은 board.js 를 vm 에 올려 보고, 배치는 board.css 규칙 글을 본다(실제 화면은 헤드리스 캡처 몫).
// 실행: node --test crates/pad-app/tests/board_layout_a.test.js
"use strict";

const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const WEB = path.join(__dirname, "..", "web");
const JS = fs.readFileSync(path.join(WEB, "board", "board.js"), "utf8");
const CSS = fs.readFileSync(path.join(WEB, "board", "board.css"), "utf8");
const B = (() => { const window = {}; vm.runInNewContext(JS, { window }); return window.padBoard; })();
const L = require(path.join(WEB, "board", "library.js"));
const A = '.bd-card[data-layout="a"]:not(.bd-folded) .sel-wrap:not(.is-card)';
// @container (min-width: N) { … } 블록 안의 글(중괄호 짝을 센다)
const block = (css, head) => {
  const at = css.indexOf(head);
  assert.ok(at >= 0, `${head} 없음`);
  let i = css.indexOf("{", at) + 1;
  const from = i;
  for (let depth = 1; depth; i += 1) depth += css[i] === "{" ? 1 : css[i] === "}" ? -1 : 0;
  return css.slice(from, i - 1);
};

test("test_golden_안 A: 적용은 카드 종류(선정기·부품) — 여러 팩 도구(THK LM·NSK 베어링·IKO LM)의 카드에 같은 배치 표시, 도식 상한은 카드 높이의 45%", () => {
  assert.deepEqual([...B.LAYOUT_A_KINDS], ["selector", "parts"]);
  assert.ok(Object.isFrozen(B.LAYOUT_A_KINDS), "목록은 상수");
  // 지어낸 팩: 선정기 둘·부품(pick) 하나·편람(책 창 도구) 하나 — 라이브러리가 정한 카드 종류로 배치가 붙는다
  const book = { PARTS: [{ id: "hand", title: "편람", tool: "designbook", key: "card" }], entriesOf: () => [{ value: "fit", title: "끼워맞춤" }] };
  const wb = { specOf: (t) => t.wb ?? null, isPick: (s) => s.kind === "pick" };
  const tools = [
    { id: "lmguide", title: "LM 가이드 선정기", maker: "THK", inputs: [] },
    { id: "bearing", title: "베어링", maker: "NSK", inputs: [], wb: { kind: "pick" } },
    { id: "iko_lmguide", title: "IKO LM 가이드 선정기", maker: "IKO", inputs: [] },
    { id: "designbook", title: "설계 편람", inputs: [] },
  ];
  const shown = L.itemsOf(tools, book, wb).map((it) => [it.tool ?? it.kind, it.kind, B.layoutOf(it.kind)]);
  assert.deepEqual(shown, [
    ["designbook", "handbook", ""], ["lmguide", "selector", "a"], ["bearing", "parts", "a"], ["iko_lmguide", "selector", "a"],
    ["calc", "calc", ""], ["table", "table", ""], ["sheet", "sheet", ""], ["memo", "memo", ""],
  ]);
  assert.equal(B.figCap(700), 315);
  assert.equal(B.figCap(1000), 450);
});

test("test_edge_안 A: 종류가 없거나 다른 카드 — 배치 없음(도구 id 로는 정하지 않는다), 도식 상한은 최소 72px", () => {
  for (const none of [null, undefined, "", "SELECTOR", "handbook", "region", "iko_lmguide", "lmguide"]) assert.equal(B.layoutOf(none), "", String(none));
  assert.equal(B.figCap(100), 72);
  assert.equal(B.figCap(160), 72); // 0.45 × 160 = 72
  assert.equal(B.figCap(162), 73);
  // 카드 높이를 키우면 상한도 커진다(고정 px 가 아니다)
  assert.ok(B.figCap(900) > B.figCap(600) && B.figCap(600) > B.figCap(300));
});

test("test_regression_안 A: 근거 접힘 + 도식 옆 입력(760px 배치) — 남는 높이(room)가 긴 입력칸에 깎여도 도식은 상한(카드 높이 × 0.45)까지", () => {
  // 실제 앱에서 본 꼴(지어낸 수): 카드 850×700, 도식 상자 폭 약 540px, 오른쪽에 입력칸 18줄 — 옛 계산은 room 이 약 125px 라 도식이 작았다
  const max = B.figCap(700);
  const fig = { left: 10, right: 550, top: 40, bottom: 60, height: 20 }, form = { left: 566, right: 840, top: 40, bottom: 640, height: 600 };
  assert.equal(B.besideOf(fig, form), true);
  for (const keepFig of [true, false]) for (const room of [-200, 0, 71, 125, 314, 900]) assert.equal(B.foldFigH(room, max, keepFig, true), 315, `room ${room}`);
  assert.equal(B.foldFigH(125, max, true, false), 125, "같은 room 이라도 쌓인 배치면 room 에 맞춘다(비교)");
  // fitFold: 입력칸이 옆인지 재고, 옆이면 넘침(extra)으로 다시 줄이지 않는다. 상한은 --fig-cap(선정기·부품), 없으면 150px
  const fit = JS.slice(JS.indexOf("function fitFold"), JS.indexOf("function fitSoon"));
  const has = (text, msg) => assert.ok(fit.includes(text), msg || text);
  has('const max = parseFloat(card.style.getPropertyValue("--fig-cap")) || FIG_MAX;');
  has('const beside = besideOf(host.getBoundingClientRect(), host.closest(".sel-main")?.querySelector(".sel-form")?.getBoundingClientRect());');
  assert.ok(fit.indexOf("const beside") < fit.indexOf('card.classList.add("bd-fig-mini", "bd-fig-probe")'), "도식을 표식으로 줄이기 전(제 크기)에 잰다");
  has("set(foldFigH(room, max, keepFig, beside));");
  has("if (!beside && room >= FIG_MIN) {");
  has("if (extra > 1) set(foldFigH(room - extra, max, keepFig, false));");
  has("const keepFig = LAYOUT_A_KINDS.includes(card.dataset.kind);", "접힌 선정기·부품 카드는 도식을 표식으로 줄이지 않는다(12-18·12-20)");
  assert.equal(fit.split("FIG_MAX").length - 1, 1, "fitFold 안에서 고정 상한은 안 A 가 아닐 때의 기본값으로만");
});

test("test_edge_안 A: 쌓인 좁은 배치·도식 없는 카드·편람 카드는 그대로 — room 에 맞춤, 선정기·부품은 표식 대신 스크롤, 그 밖은 표식", () => {
  const max = B.figCap(700);
  // 좁아서 입력칸이 도식 아래(같은 왼쪽 끝) · 입력칸이 숨음(상자 0) · 입력칸 없음(편람) → 옆이 아니다
  const fig = { left: 10, right: 400, top: 40, bottom: 200, height: 160 };
  assert.equal(B.besideOf(fig, { left: 10, right: 400, top: 210, bottom: 600, height: 390 }), false);
  assert.equal(B.besideOf(fig, { left: 0, right: 0, top: 0, bottom: 0, height: 0 }), false);
  assert.equal(B.besideOf(fig, undefined), false);
  assert.equal(B.foldFigH(200, max, true, false), 200, "남는 높이에 맞춘다");
  assert.equal(B.foldFigH(500, max, true, false), 315, "상한을 넘지 않는다");
  assert.equal(B.foldFigH(72, max, true, false), 72);
  assert.equal(B.foldFigH(71, max, true, false), 315, "선정기·부품: 모자라면 표식으로 줄이지 않고 상한 그대로(본문 스크롤) [사용자 2026-12-18·12-20]");
  assert.equal(B.foldFigH(71, 150, false, false), null, "편람 등: 모자라면 표식");
  assert.equal(B.foldFigH(120, 150, false, false), 120, "편람 등: 고정 상한 150px 안에서 room 에 맞춤");
  // 도식 없는 카드는 재기 전에 돌아간다 · 편람 카드는 배치 표시가 없다(--fig-cap 없음 → 150px)
  const fit = JS.slice(JS.indexOf("function fitFold"), JS.indexOf("function fitSoon"));
  const stop = fit.indexOf("if (!host) return;");
  assert.ok(stop >= 0 && stop < fit.indexOf("const beside"), "도식 없는 카드는 손대지 않는다");
  assert.equal(B.layoutOf("handbook"), "");
  assert.ok(JS.includes("const FIG_MAX = 150;"));
});

test("test_regression_안 A: render 가 카드 종류로 배치를 달고(도구 id 표시는 없다), place 가 --fig-cap 을 둔다", () => {
  const has = (src, text, msg) => assert.ok(src.includes(text), msg || text);
  const render = JS.slice(JS.indexOf("function render()"), JS.indexOf("// ---- 2단계"));
  has(render, 'const layout = card.id === LOOSE ? "" : layoutOf(card.kind);');
  has(render, "if (layout) cEl.dataset.layout = layout; else delete cEl.dataset.layout;");
  assert.ok(render.indexOf("layoutOf(card.kind)") < render.indexOf("place(cEl, geom(card), folded)"), "place 전에 배치 표시");
  assert.ok(!JS.includes("dataset.tool") && !JS.includes('["tool", tool]'), "쓰는 곳 없는 data-tool 은 달지 않는다");
  const place = JS.slice(JS.indexOf("function place("), JS.indexOf("const FIG_HOST"));
  has(place, 'if (card.dataset.layout === "a") s.setProperty("--fig-cap", `${figCap(g.height)}px`);');
  has(place, 'else s.removeProperty("--fig-cap");');
});

test("test_regression_안 A: 펼친 카드 — 결과 칸·결과를 풀어 후보 표(.bd-parts)·후보 그래프·자세히는 전체 폭, 900px 이상에서 결과만 셋째 칸", () => {
  const mid = block(CSS, "@container (min-width: 560px) {\n  .bd-card[data-layout=\"a\"]");
  assert.ok(mid.includes(`${A} :is(.sel-main > .sel-side, .sel-main > .sel-out, .sel-out > .sel-res) { display: contents; }`));
  assert.ok(mid.includes(`${A} :is(.sel-side > .sel-fig, .sel-main > .sel-calc, .sel-out > *, .sel-res > *) { grid-column: 1 / -1; min-width: 0; }`), "결과 칸 자식(후보 표 패널·sel-tail 포함)은 전체 폭");
  assert.ok(mid.includes("minmax(max(min(18em, 100%), calc(50% - 6px)), 1fr)"), "입력칸은 2열까지");
  const wide = block(CSS, "@container (min-width: 900px) {\n  .bd-card[data-layout=\"a\"]");
  assert.ok(wide.includes(`${A} :is(.sel-out > .sel-ev, .sel-res > :not(.sel-more)) { grid-column: 3; }`), "결과 요약만 셋째 칸, 자세히는 전체 폭");
  assert.ok(wide.includes(`${A} :is(.sel-main > .sel-3d, .sel-side > .sel-form) { grid-row: 1 / -1; }`));
  assert.ok(!/\.bd-parts|\.sel-tail/.test(wide), "넓어도 후보 표·후보 그래프는 셋째 칸으로 가지 않는다");
  // 넓은 후보 표가 결과 칸(min-content)을 늘리지 않게 — 헤드리스 흉내에서 열 8개를 더 붙인 표가 결과 칸을 1178px 로 늘려 도식·입력칸이 0px 이 됐던 것
  assert.ok(wide.includes("minmax(min-content, 1fr)"), "판정 요약 표가 잘리지 않는 결과 칸");
  assert.ok(wide.includes(`${A} :is(.sel-side > .sel-fig, .sel-main > .sel-calc, .sel-out > :not(.sel-ev, .sel-res), .sel-res > .sel-more) { contain: inline-size; }`), "전체 폭 줄은 결과 칸 폭에 끼지 않는다");
  assert.ok(CSS.includes('.bd-card[data-layout="a"]:not(.bd-folded) .sel3d-panel :is(svg, img):not(.si-print) { max-height: var(--fig-cap); }'), "펼친 도식 높이 상한도 카드 높이 비례(인쇄용 그림은 제외)");
  assert.ok(CSS.includes('.bd-card[data-layout="a"]:not(.bd-folded) .sel3d-panel { max-width: none; }'), "펼친 도식은 40em 에 묶이지 않고 칸 폭을 따른다");
});

test("test_edge_안 A: 새 규칙은 모두 펼친 안 A 카드에만 — 다른 종류·접힌 카드 규칙은 그대로, 도구별 CSS 는 없다", () => {
  const lines = CSS.split("\n").filter((l) => l.includes('data-layout="a"') && l.includes("{"));
  assert.ok(lines.length >= 10);
  const topLevel = (sel) => { const out = [""]; let d = 0; for (const c of sel) { d += c === "(" ? 1 : c === ")" ? -1 : 0; if (c === "," && !d) out.push(""); else out[out.length - 1] += c; } return out; }; // 괄호 밖 쉼표로만 나눈다
  for (const l of lines) for (const sel of topLevel(l.slice(0, l.indexOf("{")))) assert.ok(sel.trim().startsWith('.bd-card[data-layout="a"]:not(.bd-folded) '), sel);
  assert.ok(!/data-tool/.test(CSS) && !/iko_lmguide/.test(CSS), "적용 도구 목록은 board.js 하나");
  assert.match(CSS, /max-height: var\(--fold-fig-h, 150px\)/, "접힌 도식 규칙 그대로");
  let depth = 0;
  for (const c of CSS) { depth += c === "{" ? 1 : c === "}" ? -1 : 0; assert.ok(depth >= 0); }
  assert.equal(depth, 0, "중괄호 짝");
});
