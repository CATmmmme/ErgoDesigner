// 딥 테마 하나(R0645, 사용자 2026-11-22 "셋 다 기본 없애줘. 딥만 남기고 배경 번짐도 빼줘 그걸로 최종이야", 기준 orca-ui/docs/loop-theme.md).
// 번짐·테마 고르기 잔재 없음 / 판 불투명 / 떠 있는 창 불투명 / 입체 포인트·큰 아이콘 도형 값 / 인쇄·내보내기 영향 없음.
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { test, run } from "./harness.mjs";

const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");
const strip = (s) => s.replace(/\/\*[\s\S]*?\*\//g, "");
const deep = strip(read("web/css/deep.css"));
const CSS = ["app", "theme", "loop", "deep", "blocks", "db", "pages", "props", "dgedit", "titlebar", "fileview", "recovery"].filter((n) => existsSync(new URL(`../../web/css/${n}.css`, import.meta.url)));

test("잔재 없음: 번짐·테마 고르기·칸 불투명 토큰/속성/층이 CSS·JS·화면 파일 어디에도 없다", () => {
  const files = [...CSS.map((n) => `web/css/${n}.css`), "web/index.html", "web/js/app.js", "web/js/ui/cardbg.js"];
  const bad = /data-skin|data-bg|data-bgkind|\.app-bg|--aur-|--bgimg-panel|--bgimg-fill|--float-bg|--float-blur|--float-min-panel|--float-top|--float-under|--float-img|odyssey\.skin|loadSkin|SKINS|bgmath|paintBlur|paintRing|bg-switch|bg-skin|bg-corner|set-bg-|set-skin/;
  for (const f of files) assert.doesNotMatch(strip(read(f)).replace(/^\s*\/\/.*$/gm, ""), bad, f); // 주석은 이력 설명이라 뺀다
  assert.ok(!/css\/(skin|background)\.css/.test(read("web/index.html")), "옛 스타일 시트 링크 없음");
  assert.match(read("web/index.html"), /css\/loop\.css">\s*\n<link rel="stylesheet" href="css\/deep\.css">/, "deep.css 는 loop.css 다음(값 표가 이긴다)");
});

test("판은 불투명: 판 그라데이션 두 끝 #23262f → #0d0e12 에 알파·color-mix 투명이 없고, 창 바탕 #0c0d11", () => {
  assert.match(deep, /--bg: #0c0d11;/);
  assert.match(deep, /--plate-a: #23262f; --plate-b: #0d0e12;/);
  assert.match(deep, /--plate: linear-gradient\(to bottom right, var\(--plate-a\), var\(--plate-b\)\);/);
  assert.doesNotMatch(deep, /--plate(-a|-b|-bg)?:[^;]*(rgba|transparent|color-mix)/);
  assert.match(deep, /:is\(\.ribbon, \.side, \.right-wrap, \.main\) \{ background: var\(--plate-bg\); \}/);
});

test("떠 있는 창: 불투명 판색 + 테두리 + 그늘, 뒤 흐림·변환 없음(창 목록 전부)", () => {
  const m = deep.match(/:is\(\.dialog, \.menu, \.otoast[^{]*\)\s*\{([^}]*)\}/);
  assert.ok(m, "떠 있는 창 규칙");
  for (const sel of [".dialog", ".menu", ".otoast", ".otoast-panel", ".nb-pop", ".props-suggest", ".graph-panel", ".odb-pop", ".odb-peek.odb-peek-center", ".nb-formatbar", ".cv-toolbar", ".dge", ".editor-wrap .cm-editor .cm-tooltip"]) assert.ok(deep.includes(sel), sel);
  assert.match(m[1], /background: var\(--plate-bg\), var\(--bg\);/);
  assert.match(m[1], /box-shadow: 0 0 0 1px var\(--float-edge\), var\(--float-sh\);/);
  assert.doesNotMatch(deep, /backdrop-filter: *blur|transform: *translate\([^)]*\)[^;]*\/\* *창/);
  assert.match(deep, /--float-edge: rgba\(128, 128, 128, 0\.3\);/);
});

test("입체 포인트: 쓰는 곳(주 단추·칩·스위치·미닫이·탭 밑줄·선택 막대·진행 막대)은 채움, 약한 값 두 끝", () => {
  assert.match(deep, /--acc-hi: #59baff; --acc-lo: #3660eb;/);
  assert.match(deep, /--on-primary: #0d0e12;/);
  for (const s of [".btn.primary", ".chip[aria-pressed=\"true\"]", "input.switch:checked", "input.bg-range", ".tab[aria-selected=\"true\"]::after", ".tree-item.active::before", ".progress > i"]) assert.ok(deep.includes(s), s);
});

test("큰 아이콘 도형: 편집 칸(.main)에만, 한 변 26vw·오른쪽 -4vw·아래 -5vw, 글자 아래(배경 한 겹), 색 59baff·2f86ff·3660eb", () => {
  assert.match(deep, /background-size: 26vw 26vw, auto;\s*background-position: right -4vw bottom -5vw, 0 0;\s*background-repeat: no-repeat;/);
  assert.match(deep, /59baff[\s\S]*2f86ff[\s\S]*3660eb/);
  assert.match(deep, /opacity='\.24'/);
  assert.equal((deep.match(/data:image\/svg\+xml/g) || []).length, 1, "도형은 한 곳");
  // 대표색(R0660): 사용자가 색을 바꾸면 js/ui/appcolor.js 가 --ghost-img 로 덮는다 — 안 바꾸면 위 기본 그림(색 세 곳)이 그대로 쓰인다
  assert.match(deep, /background-image: var\(--ghost-img, url\("data:image\/svg\+xml;utf8,/);
});

test("카드 바탕: --bgimg-card 기본 15%(theme.css), 카드는 --bgimg-raised, 값 표는 화면(screen) 전용·인쇄 흰 종이 값은 그대로", () => {
  assert.match(strip(read("web/css/theme.css")), /--bgimg-card: 15%;/);
  assert.match(deep, /--bgimg-raised: color-mix\(in srgb, var\(--bg-card\) var\(--bgimg-card\), transparent\);/);
  assert.match(deep, /:is\(\.home-card, \.odb-card, \.odb-list-item, \.odb-peek, \.cv-node\) \{ background: var\(--bgimg-raised\); \}/);
  assert.match(strip(read("web/css/theme.css")), /:root\[data-print\] \{/);
});

await run();
