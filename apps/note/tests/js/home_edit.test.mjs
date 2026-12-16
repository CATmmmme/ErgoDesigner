// 사용자 2026-10-25: 홈을 노트처럼 편집(.odyssey/home.md, 살아 있는 블록 ```home-*) · 홈 카드 위 칸 = 페이지 표지 색(머리말 cover)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const HS = await import(web("pages/homespec.js"));
const { renderMarkdown, WIDGET_FENCES } = await import(web("markdown.js"));
const L = await import(web("blocks/livescan.js"));
const M = await import(web("blocks/model.js"));
const N = await import(web("blocks/notion.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const read = (rel) => readFileSync(new URL("../../" + rel, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const strip = (css) => css.replace(/\/\*[\s\S]*?\*\//g, "");

// ---------- 1) 블록 설정 읽기 ----------
test("홈 블록: 다섯 종류 펜스 이름", () => {
  assert.deepEqual(Object.keys(HS.HOME_LANGS).sort(), ["home-changed", "home-favorites", "home-pages", "home-recent", "home-today"]);
  assert.ok(HS.isHomeLang("home-recent") && !HS.isHomeLang("home-x") && !HS.isHomeLang("toString"));
});
test("홈 블록: 기본값(최근 8 카드·즐겨찾기 12 목록·오늘은 인사)", () => {
  const r = HS.parseHomeSpec("home-recent", "");
  assert.equal(r.kind, "recent"); assert.equal(r.count, 8); assert.equal(r.view, "cards"); assert.equal(r.cols, 0); assert.deepEqual(r.errors, []);
  const f = HS.parseHomeSpec("home-favorites", "");
  assert.equal(f.view, "list"); assert.equal(f.count, 12);
  assert.equal(HS.parseHomeSpec("home-today", "").greet, true);
});
test("홈 블록: 개수·열·폴더·인사·보기(한글 이름도)", () => {
  const r = HS.parseHomeSpec("home-changed", "count: 5\ncols: 3\nview: list");
  assert.equal(r.count, 5); assert.equal(r.cols, 3); assert.equal(r.view, "list");
  const k = HS.parseHomeSpec("home-pages", "폴더: [[일기/2026]]\n개수: 10\n열: 2");
  assert.equal(k.folder, "일기/2026"); assert.equal(k.count, 10); assert.equal(k.cols, 2);
  assert.equal(HS.parseHomeSpec("home-today", "greet: no").greet, false);
  assert.equal(HS.parseHomeSpec("home-today", "인사: 예").greet, true);
});
test("홈 블록: 틀린 값은 기본값으로 두고 알림만(홈이 안 깨짐)", () => {
  const r = HS.parseHomeSpec("home-recent", "count: 999\ncols: 0\nfoo: 1\n아무 글\nfolder: ../밖");
  assert.equal(r.count, 8); assert.equal(r.cols, 0); assert.equal(r.folder, "");
  assert.equal(r.errors.length, 5);
  assert.equal(HS.parseHomeSpec("home-nope", "").kind, null);
});
test("홈 블록: 폴더 값 정리 — .. ·드라이브 거절, 빈 값 = 맨 위", () => {
  assert.equal(HS.cleanFolder("/가/나/"), "가/나");
  assert.equal(HS.cleanFolder(""), "");
  assert.equal(HS.cleanFolder("C:/x"), null);
  assert.equal(HS.cleanFolder("가/../나"), null);
});

// ---------- 2) 블록에 보일 페이지 ----------
const SRC = {
  recent: () => ["a.md", "숨김/b.md", "a.md", "없음.md", ".odyssey/home.md", "c.canvas"],
  favorites: () => ["c.canvas", "숨김/b.md", "d.md"],
  files: () => ["a.md", "숨김/b.md", "c.canvas", "d.md", "그림.png", ".odyssey/home.md", ".odyssey/app.json", ".trash/x.md", "일기/e.md", "일기/f.md", "2026-10-25.md"],
  mtime: (p) => ({ "a.md": 5, "숨김/b.md": 9, "c.canvas": 7, "d.md": 1, "일기/e.md": 8, "일기/f.md": 2, ".odyssey/home.md": 99, ".trash/x.md": 50, "2026-10-25.md": 3 })[p] || 0,
  hasFile: (p) => p !== "없음.md",
  isHidden: (p) => p.startsWith("숨김/"),
  hiddenTop: (p) => /^\.(odyssey|trash)\//.test(p),
  todayPath: () => "2026-10-25.md",
};
test("홈 블록: 최근 본 페이지 — 중복·없는 파일·숨긴 페이지·홈 노트 뺌", () => {
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-recent", ""), SRC), ["a.md", "c.canvas"]);
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-recent", "count: 1"), SRC), ["a.md"]);
});
test("홈 블록: 즐겨찾기 — 숨긴 페이지 뺌", () => {
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-favorites", ""), SRC), ["c.canvas", "d.md"]);
});
test("홈 블록: 최근 바뀐 페이지 — 고친 시각 순, 그림·앱 폴더·휴지통·숨김 뺌", () => {
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-changed", "count: 4"), SRC), ["일기/e.md", "c.canvas", "a.md", "2026-10-25.md"]);
});
test("홈 블록: 페이지 목록(폴더) — 그 폴더 바로 아래만, 이름 순", () => {
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-pages", "folder: 일기"), SRC), ["일기/e.md", "일기/f.md"]);
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-pages", ""), SRC), ["2026-10-25.md", "a.md", "c.canvas", "d.md"]);
});
test("홈 블록: 오늘 노트 — 있으면 그 노트 하나", () => {
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-today", ""), SRC), ["2026-10-25.md"]);
  assert.deepEqual(HS.homeItems(HS.parseHomeSpec("home-today", ""), { ...SRC, todayPath: () => null }), []);
});

// ---------- 3) 기본 홈·/ 메뉴 ----------
test("기본 홈: 지금 홈 모양(오늘 줄·최근 카드·즐겨찾기) 펜스 셋", () => {
  const s = L.scanDoc(HS.DEFAULT_HOME);
  const homes = s.regions.filter((r) => r.type === "home");
  assert.deepEqual(homes.map((r) => r.lang), ["home-today", "home-recent", "home-favorites"]);
  assert.match(HS.DEFAULT_HOME, /## 최근 본 페이지/);
  assert.equal(HS.HOME_PATH, ".odyssey/home.md");
});
test("/ 메뉴: 홈 블록 다섯 — 넣으면 닫힌 펜스 + 커서는 아래 줄", () => {
  assert.equal(HS.HOME_SLASH.length, 5);
  for (const it of HS.HOME_SLASH) {
    const e = M.slashEdit({ text: "/", from: 0 }, "", 0, 1, it);
    const s = L.scanDoc(e.insert);
    assert.equal(s.regions.filter((r) => r.type === "home").length, 1, it.id);
    assert.equal(e.insert.slice(e.cursor), "", it.id + " 커서는 펜스 뒤");
  }
  assert.deepEqual(M.filterSlash("최근", HS.HOME_SLASH).map((x) => x.id), ["home-recent", "home-changed"]);
  assert.deepEqual(M.filterSlash("ㅈㄱㅊㄱ", HS.HOME_SLASH).map((x) => x.id), ["home-favorites"]);
});
test("/ 메뉴: 홈 블록은 모든 노트에서(사용자 10-25 '다른노트에서도') — 보통 노트는 맨 뒤, 홈 노트는 맨 위", async () => {
  const S = await import(web("blocks/slashmenu.js"));
  assert.equal(S.SLASH_ITEMS.length, 32, "기존 블록 32 그대로");
  assert.equal(S.NOTE_SLASH.length, 37);
  assert.equal(new Set(S.NOTE_SLASH.map((x) => x.id)).size, 37, "id 겹침 없음");
  assert.deepEqual(S.NOTE_SLASH.slice(-5).map((x) => x.id), HS.HOME_SLASH.map((x) => x.id));
  assert.deepEqual(S.HOME_NOTE_SLASH.slice(0, 5).map((x) => x.id), HS.HOME_SLASH.map((x) => x.id));
  // 기존 검색 첫 줄은 그대로(화면 시험 '/제목'·'/todo'·'/도식')
  assert.equal(M.filterSlash("제목", S.NOTE_SLASH)[0].ko, "제목 1");
  assert.equal(M.filterSlash("todo", S.NOTE_SLASH)[0].ko, "할 일 목록");
  assert.ok(M.filterSlash("도식", S.NOTE_SLASH).length < 10);
  assert.ok(M.filterSlash("최근", S.NOTE_SLASH).some((x) => x.id === "home-recent"), "보통 노트에서도 '최근' 으로 찾음");
  const src = read("web/js/blocks/slashmenu.js");
  assert.match(src, /opts\.homeBlocks \? HOME_NOTE_SLASH : NOTE_SLASH/);
  assert.match(read("web/js/app.js"), /homeBlocks: true/);
});
test("홈 제목: 꾸민 홈 안 ## 도 보통 노트 제목과 같은 크기(홈 전용 제목 규칙 없음)", () => {
  for (const f of ["pages.css", "app.css", "blocks.css", "deep.css"]) {
    const css = strip(read("web/css/" + f));
    assert.ok(!/\.home-(page|note-view|view|block)[^{}]*\bh[1-6]\b[^{}]*\{/.test(css), f + " 에 홈 전용 h1~h6 규칙");
    assert.ok(!/\.home-(page|note-view|view)[^{}]*cm-lp-h[1-6]/.test(css), f + " 에 홈 전용 편집기 제목 규칙");
  }
  assert.match(HS.DEFAULT_HOME, /^## 최근 본 페이지$/m);
});
test("홈 블록: 끼운 노트·열·읽기 화면 모두 자리를 그린다, 인쇄엔 단추 줄 뺌", () => {
  const app = read("web/js/app.js");
  assert.match(app, /mountWidgets\(body, rr, p\);\n      mountHomeSlots\(body, rr\);/, "끼운 노트");
  assert.match(app, /mountWidgets\(el, rr, fromPath\);\n    mountHomeSlots\(el, rr\);/, "열·끼움 한 줄");
  assert.match(app, /mountWidgets\(pv, r, path\);\n  mountHomeSlots\(pv, r\);/, "읽기 화면·내보내기");
  assert.match(strip(read("web/css/pages.css")), /@media print \{ \.home-block \.home-actions, \.home-block-warn \{ display: none; \} \}/);
});
test("내보내기: 홈 블록은 그 시점 목록을 정적으로(카드·목록은 span, 단추 줄·설정 경고는 뺌), 모양은 토큰만", async () => {
  const { serializeSafe } = await import(web("exportnote.js"));
  const E = await import(web("blocks/exportcss.js"));
  const el = (tag, attrs = {}, ...kids) => ({ nodeType: 1, tagName: tag.toUpperCase(), childNodes: kids.map((k) => (typeof k === "string" ? { nodeType: 3, nodeValue: k } : k)), getAttribute: (n) => (n in attrs ? attrs[n] : null), classList: { contains: (c) => String(attrs.class || "").split(" ").includes(c) } });
  const app = read("web/js/app.js");
  const m = /const bodyHtml = serializeSafe\(pv, \{ imgSrc, skip: \(el\) => (.+?) \}\);/.exec(app);
  assert.ok(m, "app.js 내보내기 skip");
  assert.match(m[1], /home-actions/);
  assert.match(m[1], /home-block-warn/);
  const skip = (n) => n.classList && (n.classList.contains("home-actions") || n.classList.contains("home-block-warn"));
  const tree = el("div", { class: "widget-slot home-block home-block-recent" },
    el("div", { class: "home-actions" }, el("button", { class: "pill" }, "새 페이지")),
    el("div", { class: "home-cards home-cols-2" },
      el("button", { class: "home-card", "data-path": "a.md" }, el("div", { class: "home-card-top cover-color cover-blue" }), el("div", { class: "home-card-body" }, el("div", { class: "home-card-title" }, "가 노트")))),
    el("div", { class: "home-block-warn" }, "설정 확인"));
  const out = serializeSafe(tree, { skip });
  assert.match(out, /<span class="home-card"><div class="home-card-top cover-color cover-blue"><\/div>/);
  assert.match(out, /가 노트/);
  assert.doesNotMatch(out, /새 페이지|설정 확인|data-path|<button/);
  for (const s of [".home-cards{", ".home-cols-2{", ".home-card{", ".cover-blue{--cover-c:var(--cover-blue)}", ".home-card-top.cover-color{", ".home-favs{"]) assert.ok(E.BLOCKS_EXPORT_CSS.includes(s), s);
  assert.doesNotMatch(E.HOME_EXPORT_CSS, /#[0-9a-f]{3,8}\b|\d+px/i);
  for (const v of ["--cover-blue", "--cover-ink", "--fs-xs", "--lh-ui"]) assert.ok(E.BLOCKS_EXPORT_VARS.includes(v), v);
});

// ---------- 4) 편집기·읽기 화면 자리 ----------
test("편집기: home-* 펜스는 위젯 자리(원문은 '원문 고치기'로만), 닫히지 않으면 원문", () => {
  for (const lang of Object.keys(HS.HOME_LANGS)) assert.equal(L.WIDGET_LANGS[lang], "home");
  const s = L.scanDoc("```home-recent\ncount: 3\n```\n");
  assert.deepEqual(s.regions.map((r) => [r.type, r.lang, r.source]), [["home", "home-recent", "count: 3"]]);
  assert.equal(L.scanDoc("```home-recent\ncount: 3\n").regions.length, 0);
  const lp = read("web/js/blocks/livepreview.js");
  assert.match(lp, /case "home": return new HomeWidget\(s\.source, s\.lang\);/);
  assert.match(lp, /editButton\(view, wrap, "홈 블록 원문 고치기", 1\)/);
});
test("읽기 화면: home 자리는 nonce 붙은 자리 + 원문 코드(앱이 붙이기 전)", () => {
  for (const lang of Object.keys(HS.HOME_LANGS)) assert.equal(WIDGET_FENCES[lang], "home");
  const r = renderMarkdown("```home-recent\ncount: 2\n```\n\n```home-favorites\n```\n");
  assert.equal(r.home.length, 2);
  assert.deepEqual(r.home.map((x) => [x.lang, x.source]), [["home-recent", "count: 2"], ["home-favorites", ""]]);
  assert.match(r.html, new RegExp(`data-widget="home" data-slot="${r.nonce}:0"`));
  assert.match(r.html, /<code class="lang-home-recent">/);
});
test("읽기 화면: 열 안 홈 블록도 자리(양옆 배치)", () => {
  const r = renderMarkdown("```columns\n```home-recent\n```\n---col---\n```home-favorites\n```\n```\n");
  // 열 펜스 안에 펜스는 넣을 수 없다(같은 ``` 길이) — 네 개짜리 열로
  const r2 = renderMarkdown("````columns\n```home-recent\n```\n---col---\n```home-favorites\n```\n````\n");
  assert.ok(r.html.length > 0);
  assert.equal(r2.home.length, 2, r2.html.slice(0, 300));
  assert.match(r2.html, /class="columns"/);
});
test("홈 블록 원문 글이 자리 nonce 를 흉내 내도 앱이 붙이지 않음(자리는 그릴 때마다 새 nonce)", () => {
  const a = renderMarkdown("```home-recent\n```\n"), b = renderMarkdown("```home-recent\n```\n");
  assert.notEqual(a.nonce, b.nonce);
  const src = read("web/js/pages/homeblocks.js");
  assert.match(src, /data-slot\^="\$\{result\.nonce\}:"/);
});

// ---------- 5) 홈 노트는 찾기·링크에서 빠짐, 열기만으로 안 만듦 ----------
test("홈 노트: [[home]] 링크·빠른 이동에 안 잡힘", () => {
  const ix = new VaultIndex();
  ix.setFiles([{ path: "a.md", kind: "file" }, { path: ".odyssey/home.md", kind: "file" }, { path: ".odyssey/app.json", kind: "file" }]);
  assert.equal(ix.resolve("home", "a.md"), null);
  assert.equal(ix.suggest("home", 10).length, 0);
  ix.addFile({ path: "home.md", kind: "file", mtime: 1, size: 1 });
  assert.equal(ix.resolve("home", "a.md"), "home.md");
});
test("홈 노트: 홈을 열기만 하면 만들지 않고, '홈 꾸미기'에서만 쓴다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /if \(!\(await homeNoteExists\(\)\)\) \{ S\.homeEdit = false; host\.replaceWith\(renderHome\(/);
  const writes = app.match(/writeText\(HOME_PATH/g) || [];
  assert.equal(writes.length, 1, "홈 노트를 쓰는 곳은 한 곳");
  const at = app.indexOf("writeText(HOME_PATH");
  assert.ok(app.lastIndexOf("async function setHomeEdit", at) > app.lastIndexOf("async function homeNoteView", at), "setHomeEdit 안에서만");
  assert.match(app, /if \(path !== HOME_PATH\) S\.index\.setNote\(path, text\)/);
  assert.match(app, /f\.path !== HOME_PATH &&/);
});
test("홈 노트: 동기화 대상(.odyssey/home.md 는 빼지 않음)", async () => {
  const { syncIgnored } = await import(web("sync.js"));
  assert.equal(syncIgnored(".odyssey/home.md"), false);
  assert.equal(syncIgnored(".odyssey/workspace.json"), true);
});

// ---------- 6) 표지 색 ----------
test("표지 색: 블록 색 9가지 이름 그대로(기본 뺌)", () => {
  assert.deepEqual(HS.COVER_COLORS.map((c) => c.id), N.NC_COLORS.map((c) => c.id).filter((c) => c !== "default"));
  assert.equal(HS.coverColorOf("pink"), "pink");
  assert.equal(HS.coverColorOf(" Blue "), "blue");
  assert.equal(HS.coverColorOf("그림/표지.png"), null);
  assert.equal(HS.coverColorOf("default"), null);
  assert.equal(HS.coverColorOf(undefined), null);
});
function tokens(css, sel) {
  const at = css.indexOf(sel + " {");
  const body = css.slice(at, css.indexOf("\n}", at));
  const out = {};
  for (const m of body.matchAll(/--(cover-[a-z]+):\s*(#[0-9a-f]{6})/gi)) out[m[1]] = m[2];
  return out;
}
const lum = (hex) => { const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)); return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; };
const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
test("표지 색: theme.css 어둡게·인쇄(흰 종이) 각각 9색 + 아이콘 색, 대비 4.5:1 이상", () => {
  const css = strip(read("web/css/theme.css"));
  for (const sel of [":root", ":root[data-print]"]) { // 인쇄·내보내기용 흰 종이 값(앱 화면은 어두운 판만, R0620)
    const t = tokens(css, sel);
    assert.ok(t["cover-ink"], sel + " --cover-ink");
    for (const c of HS.COVER_COLORS) {
      assert.ok(t["cover-" + c.id], `${sel} --cover-${c.id}`);
      const r = ratio(t["cover-" + c.id], t["cover-ink"]);
      assert.ok(r >= 4.5, `${sel} ${c.id} 대비 ${r.toFixed(2)}`);
    }
  }
});
test("표지 색: 카드 위 칸·노트 표지·페이지 카드 칸이 같은 색 이름(판이 불투명이라 표지 색도 그대로)", () => {
  const pages = strip(read("web/css/pages.css"));
  for (const c of HS.COVER_COLORS) assert.match(pages, new RegExp(`\\.cover-${c.id} \\{ --cover-c: var\\(--cover-${c.id}\\); \\}`));
  assert.match(pages, /\.home-card-top\.cover-color, \.nb-pc-top\.cover-color, \.page-cover\.cover-color, \.cover-swatch\.cover-color \{ background: var\(--cover-c\); \}/);
  const deep = strip(read("web/css/deep.css"));
  assert.match(deep, /& \.page-cover\.cover-color \{ background: var\(--cover-c\); \}/);
  // 색은 토큰만(화면 파일에 # 색 값 없음)
  const block = pages.slice(pages.indexOf("꾸미는 홈") > 0 ? pages.indexOf(".home-page {") : 0);
  assert.ok(!/#[0-9a-f]{3,6}\b/i.test(block), "pages.css 홈·표지 줄에 직접 색 값 없음");
});
test("표지 색: 고를 때만 머리말 cover 를 쓴다(우클릭 '표지 색…'·'표지 없애기', 노트 표지도 같은 색)", () => {
  const app = read("web/js/app.js");
  assert.match(app, /async function setCoverColor\(path, color\) \{\n  await setFrontmatterKey\(path, "cover", color \|\| null\);/);
  assert.match(app, /label: "표지 색…"/);
  assert.match(app, /label: "표지 없애기"/);
  assert.match(app, /else if \(cc\) scroll\.append\(colorCoverBlock\(t\.path, cc\)\)/);
  assert.match(read("web/js/blocks/preview3.js"), /top\.classList\.add\("cover-color", "cover-" \+ cc\)/);
});

await run();
