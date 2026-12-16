// 영역 바탕 `#regions`(deep.css 의 네모 판 채움)의 아래 두 귀가 바깥 선 `.app::before` 와 같은 R 로 둥근지(CSS 계약) — 사용자 2026-12-05 '에르고패드 내부 모서리 보임':
// 둥글지 않으면 판 채움의 네모 귀가 둥근 선 밖으로 튀어나온다. 화면 합성은 ErgoDesigner `--bench` 의 `pad_screen.corners`.
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const css = fs.readFileSync(path.join(__dirname, "../web/loop.css"), "utf8");

test("#regions 아래 두 귀는 칸 R 로 둥글다(넓은 폭), 좁은 폭에서는 왼쪽 아래만 띠에 맡긴다", () => {
  assert.match(css, /#regions, #mysel-view\s*\{\s*border-radius:\s*0 0 var\(--loop-r\) var\(--loop-r\);/);
  assert.match(css, /max-width:\s*479px\)[^]*?#regions, #mysel-view\s*\{\s*border-radius:\s*0 0 var\(--loop-r\) 0;/);
});
test("바깥 선 .app::before 의 귀 R 도 같은 변수 — 둘이 어긋나면 또 튀어나온다", () => {
  assert.match(css, /\.app::before\s*\{[^}]*border-radius:\s*var\(--loop-r\)/);
});
