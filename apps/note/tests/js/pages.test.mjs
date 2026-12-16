// 3차 A 시험: 페이지 나무(하위 페이지=폴더)·제목→파일 이름·빵부스러기·페이지 스타일·넓게 보기 옮기기·틀·홈/찾기 도움·pages.css 값.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const core = await import(web("pages/core.js"));
const tpl = await import(web("pages/templates.js"));
const host = await import(web("pages/host.js"));
const { parseFrontmatter } = await import(web("links.js"));

// ---------- 페이지 나무 ----------
test("나무: '가.md' 와 '가/' 는 한 마디로 합쳐 '가' 밑에 하위가 보인다", () => {
  const files = ["가.md", "가/나.md", "가/나/다.md", "가/그림.png", "따로/메모.md", "맨위.md"];
  const tree = core.buildPageTree(files, ["가", "가/나", "따로", "빈 폴더"]);
  const names = tree.map((n) => `${n.kind}:${n.name}`);
  assert.deepEqual(names, ["folder:따로", "folder:빈 폴더", "page:가", "page:맨위"]);
  const ga = tree.find((n) => n.name === "가");
  assert.equal(ga.sub, "가");
  assert.deepEqual(ga.children.map((n) => `${n.kind}:${n.name}`), ["file:그림.png", "page:나"]);
  const na = ga.children[1];
  assert.deepEqual(na.children.map((n) => n.path), ["가/나/다.md"]);
  assert.equal(tree.find((n) => n.name === "맨위").children.length, 0);
});

test("폴더 DB 설정 _db.json 은 나무·찾기에서 숨는다(이름은 묶음 C 와 같다)", async () => {
  const { CONFIG_NAME } = await import(web("db/dbconfig.js"));
  assert.equal(core.DB_CONFIG_NAME, CONFIG_NAME);
  const tree = core.buildPageTree(["일/_db.json", "일/행.md"], ["일"]);
  assert.deepEqual(tree[0].children.map((n) => n.path), ["일/행.md"]);
  const src = { recent: ["일/_db.json", "일/행.md"], suggest: () => [{ path: "일/_db.json", name: "_db" }], search: () => [{ path: "일/_db.json", matches: [] }], fuzzy: () => 0 };
  assert.deepEqual(core.finderItems("", src).map((x) => x.path), ["일/행.md"]);
  assert.ok(!core.finderItems("_db", src).some((x) => x.path === "일/_db.json"));
});

test("나무: 숨김 경로는 빠지고 폴더 정렬 반대도 된다", () => {
  const tree = core.buildPageTree([".trash/x.md", "a/1.md", "b/2.md"], [], { hidden: (p) => p.startsWith(".trash"), folderDesc: true });
  assert.deepEqual(tree.map((n) => n.name), ["b", "a"]);
});

test("하위 폴더·상위 페이지·빵부스러기", () => {
  assert.equal(core.subFolderOf("가/나.md"), "가/나");
  assert.equal(core.subFolderOf("그림.png"), null);
  const has = (p) => ["가.md", "가/나.md"].includes(p);
  assert.equal(core.parentPageOf("가/나.md", has), "가.md");
  assert.equal(core.parentPageOf("맨위.md", has), null);
  assert.deepEqual(core.crumbParts("가/나/다.md", has), [
    { name: "가", folder: "가", page: "가.md" },
    { name: "나", folder: "가/나", page: "가/나.md" },
  ]);
  assert.deepEqual(core.crumbParts("x/y.md", has), [{ name: "x", folder: "x", page: null }]);
});

// ---------- 제목 없음 → 첫 제목이 파일 이름 ----------
test("제목 없음 이름 알아보기·제목→파일 이름", () => {
  assert.ok(core.isUntitledName("제목 없음"));
  assert.ok(core.isUntitledName("제목 없음 3"));
  assert.ok(!core.isUntitledName("제목 없음이 아님"));
  assert.equal(core.titleToFileName("  회의: 10/24 *정리*  "), "회의 10 24 정리");
  assert.equal(core.titleToFileName("..숨김"), "숨김");
  assert.equal(core.titleToFileName("[[#]]"), "");
  assert.equal(core.titleToFileName("가".repeat(200)).length, 120);
});

// ---------- 페이지 스타일 ----------
test("페이지 스타일: 머리말 font·small·full → class, 기본값은 키 빼기", () => {
  assert.deepEqual(core.pageStyle({}), { font: "default", small: false, full: false });
  assert.deepEqual(core.pageStyle({ font: "serif", small: true, full: "true" }), { font: "serif", small: true, full: true });
  assert.equal(core.pageStyle({ font: "comic" }).font, "default");
  assert.equal(core.pageClassName({}), "page");
  assert.equal(core.pageClassName({ font: "mono", small: true, full: true }), "page font-mono small wide");
  assert.equal(core.pageClassName({ font: "geist" }), "page font-geist");
  assert.equal(core.styleValue("font", "geist"), "geist");
  assert.equal(core.styleValue("font", "default"), null);
  assert.equal(core.styleValue("font", "serif"), "serif");
  assert.equal(core.styleValue("small", true), "true");
  assert.equal(core.styleValue("full", false), null);
  assert.deepEqual(core.PAGE_FONTS.map(([k]) => k), ["default", "serif", "mono", "geist"]);
});

test("옛 넓게 보기: 머리말 full 이 없을 때만 대신 쓰고, 머리말이 있으면 머리말이 이긴다(파일 이관 없음)", () => {
  assert.equal(core.migrateWideToFull, undefined); // 볼트를 열기만 해서 노트를 고치는 이관은 없다
  assert.equal(core.pageStyle({}, true).full, true);
  assert.equal(core.pageStyle({}, false).full, false);
  assert.equal(core.pageStyle({ full: false }, true).full, false);
  assert.equal(core.pageStyle({ full: "true" }, false).full, true);
  assert.equal(core.pageClassName({}, true), "page wide");
  assert.equal(core.pageClassName(parseFrontmatter("---\nfull: false\n---\n").data, true), "page");
});

// ---------- 홈·찾기 도움 ----------
test("본문 첫 줄 요약·오늘 이름", () => {
  assert.equal(core.snippetOf("---\nicon: x\n---\n# 제목\n\n- [ ] [[할 일|일]] **굵게**"), "제목");
  assert.equal(core.snippetOf("\n\n- [x] [[노트|별명]] 와 [링크](http://a) `코드`"), "별명 와 링크 코드");
  assert.equal(core.snippetOf("가".repeat(100), 10), "가".repeat(9) + "…");
  assert.equal(core.snippetOf("---\na: 1\n---\n"), "");
  assert.equal(core.todayName(new Date(2026, 0, 5)), "2026-01-05");
});

test("찾기 항목: 빈 칸=최근, 제목·본문 묶음, 새 페이지, '>' 명령", () => {
  const src = {
    recent: ["가.md", "지운.md", "폴더/나.md"],
    exists: (p) => p !== "지운.md",
    suggest: (q) => (q === "회의" ? [{ path: "회의.md", name: "회의" }] : []),
    search: (q) => (q === "회의" ? [{ path: "회의.md", matches: [] }, { path: "일/메모.md", matches: [{ line: 3, text: "  어제 회의 정리  " }] }] : []),
    commands: () => [{ label: "홈", key: "", run() {} }, { label: "찾기", key: "Ctrl+P", run() {} }],
    fuzzy: (q, s) => (s.includes(q) ? 1 : -1),
  };
  const recent = core.finderItems("", src);
  assert.deepEqual(recent.map((x) => x.path), ["가.md", "폴더/나.md"]);
  assert.equal(recent[0].group, "최근");
  const found = core.finderItems("회의", src);
  assert.deepEqual(found.map((x) => x.kind), ["page", "page"]);
  assert.equal(found[0].group, "제목");
  assert.equal(found[1].group, "본문");
  assert.equal(found[1].sub, "어제 회의 정리");
  assert.equal(found[1].line, 3);
  const created = core.finderItems("새 글", src);
  assert.equal(created.at(-1).kind, "create");
  assert.equal(created.at(-1).create, "새 글");
  const cmds = core.finderItems(">찾", src);
  assert.deepEqual(cmds.map((c) => c.label), ["찾기"]);
});

// ---------- 틀 ----------
test("틀 합치기: 빈 페이지면 채운 틀 그대로, 있던 머리말 키는 지킨다", () => {
  const now = new Date(2026, 9, 24, 9, 5);
  const blank = tpl.mergeTemplate("", "---\nicon: 🗓️\n---\n일시: {{date}} {{time}}\n# {{title}}\n", { title: "주간", now });
  assert.equal(blank, "---\nicon: 🗓️\n---\n일시: 2026-10-24 09:05\n# 주간\n");
  const kept = tpl.mergeTemplate("---\nicon: 📌\ntags:\n  - a\n---\n", "---\nicon: 🗓️\nstatus: 할 일\n---\n본문\n", { now });
  const fm = parseFrontmatter(kept).data;
  assert.equal(fm.icon, "📌");
  assert.equal(fm.status, "할 일");
  assert.deepEqual(fm.tags, ["a"]);
  assert.ok(kept.endsWith("---\n본문\n"));
  const appended = tpl.mergeTemplate("이미 쓴 글", "더하는 글\n", { now });
  assert.equal(appended, "이미 쓴 글\n\n더하는 글\n");
});

test("틀 폴더 설정·빈 페이지 알아보기", () => {
  assert.equal(tpl.templateFolder({}), "틀");
  assert.equal(tpl.templateFolder({ templateFolder: "/내 틀/" }), "내 틀");
  assert.equal(tpl.templateFolder({ templateFolder: "  " }), "틀");
  assert.ok(tpl.isBlankPage(""));
  assert.ok(tpl.isBlankPage("---\nicon: x\n---\n\n  \n"));
  assert.ok(!tpl.isBlankPage("글"));
});

test("listTemplates·applyTemplate: 기본 셋 + 틀 폴더 md, 입히면 저장", async () => {
  const files = { "틀/주간 보고.md": "---\nicon: 📊\n---\n## 이번 주\n", "틀/그림.png": "", "다른/x.md": "", "새 페이지.md": "" };
  host.setPagesHost({
    settings: () => ({ templateFolder: "틀" }),
    files: () => Object.keys(files),
    readNote: async (p) => (p in files ? files[p] : null),
    writeNote: async (p, t) => { files[p] = t; },
  });
  const list = await tpl.listTemplates();
  assert.deepEqual(list.map((t) => t.name), ["회의록", "할 일", "일기", "주간 보고"]);
  assert.equal(list[3].icon, "📊");
  assert.equal(list[3].builtin, false);
  const out = await tpl.applyTemplate("새 페이지.md", list[3]);
  assert.equal(files["새 페이지.md"], out);
  assert.equal(out, "---\nicon: 📊\n---\n## 이번 주\n");
  const meeting = await tpl.applyTemplate("새 페이지.md", list[0]);
  assert.equal(parseFrontmatter(meeting).data.icon, "📊"); // 있던 아이콘은 지킨다
  assert.ok(meeting.includes("## 참석"));
  await assert.rejects(() => tpl.applyTemplate("새 페이지.md", { path: "틀/없음.md", name: "없음" }));
});

test("폴더 DB 고리: openFolderDb 가 있을 때만 등록", () => {
  host.registerFolderDb({ isFolderDb: () => true });
  assert.equal(host.folderDbApi(), null);
  const api = { isFolderDb: (p) => p === "db", openFolderDb() {} };
  host.registerFolderDb(api);
  assert.equal(host.folderDbApi(), api);
  host.registerFolderDb(null);
  assert.equal(host.folderDbApi(), null);
});

test("pages.css: 색 hex·px 직접 값 없음(theme.css 변수만, @media 줄 빼고)", () => {
  const css = readFileSync(new URL("../../web/css/pages.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const bad = css.split("\n").filter((l) => !l.includes("@media") && (/#[0-9a-fA-F]{3,8}\b/.test(l) || /\d+px\b/.test(l)));
  assert.deepEqual(bad, []);
  const fonts = css.split("\n").filter((l) => /font-family:/.test(l) && !/font-family:\s*(var\(--[\w-]+\)|inherit)\s*;/.test(l));
  assert.deepEqual(fonts, [], "글꼴 이름은 theme.css 변수로만");
  const theme = readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8") + readFileSync(new URL("../../web/css/tokens.css", import.meta.url), "utf8"); // --font·--font-mono 는 생성 토큰
  for (const v of ["--font-serif", "--font-mono", "--font-emoji", "--font-geist"]) assert.ok(theme.includes(v + ":"), v);
  // 동봉 글꼴(fonts.css)은 로컬 파일만 — 밖 주소 없음, 가리킨 파일이 있다
  const fontCss = readFileSync(new URL("../../web/css/fonts.css", import.meta.url), "utf8");
  const urls = [...fontCss.matchAll(/url\("([^"]+)"\)/g)].map((m) => m[1]);
  assert.ok(urls.length >= 3);
  for (const u of urls) {
    assert.ok(!/^[a-z]+:|^\/\//i.test(u), u);
    assert.ok(readFileSync(new URL("../../web/css/" + u, import.meta.url)).length > 1000, u);
  }
  assert.ok(readFileSync(new URL("../../web/vendor/fonts/geist/OFL.txt", import.meta.url), "utf8").includes("SIL Open Font License"));
});

// ---------- 공용 도우미(R0446 사본 합치기) ----------
test("날짜 글 한 곳(datefmt): 각 자리 모양이 옛 손 조립과 같다", async () => {
  const D = await import(web("datefmt.js"));
  const d = new Date(2026, 0, 5, 7, 3, 9);
  assert.equal(D.ymd(d), "2026-01-05"); assert.equal(D.ymd(d, ""), "20260105");
  assert.equal(D.hm(d), "07:03"); assert.equal(D.hm(d, "-"), "07-03");
  const { localStamp } = await import(web("db/props.js"));
  assert.equal(localStamp(d.getTime()), "2026-01-05 07:03"); assert.equal(localStamp(NaN), null);
  const { compileFormula, evaluateFormula } = await import(web("db/formula.js"));
  assert.equal(evaluateFormula(compileFormula("today()").ast, { now: () => d }), "2026-01-05");
  // 앞으로 날짜를 손으로 조립하는 사본이 다시 생기지 않게: getFullYear() 로 글을 만드는 곳은 datefmt.js 뿐
  const { readdirSync } = await import("node:fs");
  const root = new URL("../../web/js/", import.meta.url);
  const hits = readdirSync(root, { recursive: true }).filter((f) => /\.js$/.test(f) && !/vendor/.test(f))
    .filter((f) => /`\$\{(?:String\()?\w+\.getFullYear\(\)/.test(readFileSync(new URL(f.replace(/\\/g, "/"), root), "utf8")));
  assert.deepEqual(hits.map((f) => f.replace(/\\/g, "/")), ["datefmt.js"]);
});

test("DOM 도우미 한 곳(dom.js·db/dom.js): 태그·class·글·단추", async () => {
  const fake = { createElement: (tag) => ({ tag, attrs: {}, on: {}, setAttribute(k, v) { this.attrs[k] = v; }, addEventListener(k, f) { this.on[k] = f; } }) };
  const { mk } = await import(web("dom.js"));
  const a = mk(fake, "span", "c", "글");
  assert.deepEqual([a.tag, a.className, a.textContent], ["span", "c", "글"]);
  const b = mk(fake, "i", "", null);
  assert.ok(!("className" in b) && !("textContent" in b));
  const db = await import(web("db/dom.js"));
  const n = db.el(fake, "td", 3, "odb-cell");
  assert.deepEqual([n.textContent, n.className], ["3", "odb-cell"]);
  const fn = () => {};
  const bt = db.btn(fake, "추가", fn, "행 추가");
  assert.deepEqual([bt.type, bt.className, bt.attrs["aria-label"], bt.on.click === fn], ["button", "odb-button", "행 추가", true]);
});

test("singleFlight: 도는 중 여러 번 불러도 겹치지 않고 끝난 뒤 한 번만 더 돈다(감시 이벤트 몰림)", async () => {
  const { singleFlight } = await import(web("singleflight.js"));
  let runs = 0, live = 0, maxLive = 0;
  const f = singleFlight(async () => { runs++; live++; maxLive = Math.max(maxLive, live); await new Promise((r) => setTimeout(r, 20)); live--; });
  const a = f(), b = f(), c = f();
  await Promise.all([a, b, c]);
  assert.deepEqual([runs, maxLive], [2, 1]);
  await f();
  assert.equal(runs, 3);
  // 오류는 부른 쪽으로 가고, 다음 호출은 다시 돈다
  const g = singleFlight(async () => { throw new Error("x"); });
  await assert.rejects(g(), /x/); await assert.rejects(g(), /x/);
  // 콜백이 동기로 던져도 다음 호출은 다시 돈다(거절된 running 이 남지 않게)
  let n = 0;
  const h = singleFlight(() => { if (++n === 1) throw new Error("once"); return Promise.resolve(); });
  await assert.rejects(h(), /once/); await h();
  assert.equal(n, 2);
});

run();
