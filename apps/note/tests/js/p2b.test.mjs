// 2차 B 시험: DB 보기 저장 왕복·블록 참조·끼워 보기 새로 고침·템플릿 단추·즐겨찾기 저장 자리·XSS·내보내기.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { dom, byTag, walk } from "./db/dom.mjs";

const { renderMarkdown, WIDGET_FENCES } = await import(web("markdown.js"));
const { createVaultEditor, readFrontmatter } = await import(web("db/frontmatter.js"));
const { extractOdbBlocks, parseDBSpec } = await import(web("db/dbspec.js"));
const { blockText, findBlockLine, ensureBlockId, listBlockIds, blockLink, isBlockId } = await import(web("blockref.js"));
const { parseButtonSpec, fillTemplate, buttonNoteName } = await import(web("notebutton.js"));
const fav = await import(web("favorites.js"));
const { syncIgnored } = await import(web("sync.js"));
const { serializeSafe, exportDocument, exportFileName } = await import(web("exportnote.js"));
const mount = await import(web("db/mount.js"));

// ---------- DB 보기: 머리말 저장 왕복 ----------
function memVault(files) {
  const writes = [];
  return { files, writes, read: async (p) => { if (!(p in files)) throw new Error("없음 " + p); return files[p]; }, write: async (p, t) => { writes.push(p); files[p] = t; } };
}

test("머리말 저장 왕복: 칸 하나만 바뀌고 본문·다른 키·순서는 그대로", async () => {
  const text = "---\ntitle: 회의\nstatus: 할 일\ntags: [a, b]\n---\n본문 첫 줄\n\n```odb\nsource: ''\nview: table\n```\n";
  const v = memVault({ "일/회의.md": text });
  const saved = [];
  const edit = createVaultEditor(v, { onSaved: (p, t) => saved.push([p, t]) });
  const next = await edit("일/회의.md", "status", "끝", "할 일");
  assert.equal(next, "---\ntitle: 회의\nstatus: \"끝\"\ntags: [a, b]\n---\n본문 첫 줄\n\n```odb\nsource: ''\nview: table\n```\n");
  assert.equal(readFrontmatter(next).data.status, "끝");
  assert.deepEqual(readFrontmatter(next).data.tags, ["a", "b"]);
  assert.deepEqual(v.writes, ["일/회의.md"]);
  assert.equal(saved.length, 1);
  // 새 키는 맨 끝에, 다시 읽으면 같은 값
  const n2 = await edit("일/회의.md", "due", "2026-10-30");
  assert.equal(readFrontmatter(n2).data.due, "2026-10-30");
  assert.ok(n2.endsWith("본문 첫 줄\n\n```odb\nsource: ''\nview: table\n```\n"));
});

test("머리말 저장: 그 사이 다른 곳에서 바뀌었으면 덮어쓰지 않는다", async () => {
  const v = memVault({ "a.md": "---\nstatus: 둘\n---\n" });
  const edit = createVaultEditor(v);
  await assert.rejects(edit("a.md", "status", "셋", "하나"), /다른 편집/);
  assert.equal(v.files["a.md"], "---\nstatus: 둘\n---\n");
});

test("머리말 저장: 볼트 밖 경로·md 아닌 파일은 거절", async () => {
  const edit = createVaultEditor(memVault({}));
  for (const p of ["../x.md", "/x.md", "C:/x.md", "a.canvas"]) await assert.rejects(edit(p, "k", "v"), /Markdown 경로/);
});

test("새 베이스 뼈대: odb 펜스 하나 · 표 보기 · 지금 폴더 · @name 열", () => {
  const t = mount.baseSkeleton("프로젝트/2026");
  const blocks = extractOdbBlocks(t);
  assert.equal(blocks.length, 1);
  const spec = parseDBSpec(blocks[0].yaml ?? blocks[0]);
  assert.equal(spec.view, "table");
  assert.equal(spec.source.folder, "프로젝트/2026");
  assert.deepEqual(spec.columns, ["@name"]);
  const q = parseDBSpec(extractOdbBlocks(mount.baseSkeleton("it's"))[0].yaml ?? extractOdbBlocks(mount.baseSkeleton("it's"))[0]);
  assert.equal(q.source.folder, "it's");
  assert.equal(parseDBSpec(extractOdbBlocks(mount.baseSkeleton(""))[0].yaml ?? extractOdbBlocks(mount.baseSkeleton(""))[0]).source.folder, "");
});

test("펜스 이름은 odb (SPEC 5절) — odyssey-db 는 보통 코드 블록", () => {
  assert.equal(WIDGET_FENCES.odb, "odb");
  const r = renderMarkdown("```odyssey-db\nview: table\n```\n");
  assert.equal(r.odb.length, 0);
  assert.doesNotMatch(r.html, /widget-slot/);
});

test("읽기 화면: odb 자리에 nonce, 원문은 코드로 남는다(앱이 없어도 읽힘)", () => {
  const r = renderMarkdown("앞\n\n```odb\nsource: 일\nview: board\ngroup: status\n```\n");
  assert.equal(r.odb.length, 1);
  assert.equal(r.odb[0].source, "source: 일\nview: board\ngroup: status");
  assert.match(r.html, new RegExp(`class="widget-slot odb-slot" data-widget="odb" data-slot="${r.nonce}:0"`));
  assert.match(r.html, /<code class="lang-odb">/);
  const r2 = renderMarkdown("x");
  assert.notEqual(r.nonce, r2.nonce, "렌더마다 다른 nonce");
});

test("DB 보기 붙이기: 앱 고리로 표를 그리고 칸 고치기가 onEdit 로 간다", async () => {
  const { document, host } = dom();
  const notes = new Map([["일/a.md", { text: "---\nstatus: 할 일\n---\n" }], ["일/b.md", { text: "---\nstatus: 끝\n---\n" }], ["딴/c.md", { text: "" }]]);
  const edits = [];
  mount.setDbHost({ getNotes: () => notes, onEdit: async (p, k, n, prev) => { edits.push([p, k, n, prev]); notes.set(p, { text: `---\n${k}: ${n}\n---\n` }); return notes.get(p).text; }, onOpen: () => {}, resolveCover: () => null, runButton: async () => {} });
  const box = document.createElement("div"); host.append(box);
  const h = mount.mountOdbBox(box, "source: 일\nview: table\ncolumns: ['@name', status]");
  const rows = byTag(box, "tr");
  assert.equal(rows.length, 3, "머리 줄 + 노트 2");
  assert.match(box.textContent, /a/);
  assert.doesNotMatch(box.textContent, /\bc\b/);
  const cell = walk(box).find((n) => n.dataset.path === "일/a.md" && n.dataset.prop === "status");
  assert.ok(cell, "고칠 수 있는 칸");
  assert.equal(mount.liveDbViews() >= 1, true);
  box.isConnected = true;
  mount.refreshDbViews();
  h.destroy();
});

test("DB 보기 설정 오류는 한국어 알림(글은 textContent)", () => {
  const { document, host } = dom();
  mount.setDbHost({ getNotes: () => new Map(), onEdit: async () => {}, onOpen: () => {}, resolveCover: () => null });
  const box = document.createElement("div"); host.append(box);
  mount.mountOdbBox(box, "view: <img src=x onerror=alert(1)>");
  assert.match(box.textContent, /보기 설정을 확인해 주세요/);
  assert.ok(!byTag(box, "img").length);
});

// ---------- 블록 참조 ----------
const NOTE = [
  "---", "tags: [x]", "---",
  "# 제목",
  "",
  "첫 문단 첫 줄", "둘째 줄 ^para1",
  "",
  "- 항목 하나 ^li1", "  - 하위", "- 항목 둘",
  "",
  "```js", "const a = '^nope';", "```",
  "",
  "^code1",
  "",
  "> 인용", "> 둘",
].join("\n");

test("블록 id 목록·찾기: 펜스 안 ^ 는 id 가 아니다", () => {
  assert.deepEqual(listBlockIds(NOTE).map((b) => b.id), ["para1", "li1", "code1"]);
  assert.equal(findBlockLine(NOTE, "para1"), 6);
  assert.equal(findBlockLine(NOTE, "li1"), 8);
  assert.equal(findBlockLine(NOTE, "nope"), -1);
  assert.ok(isBlockId("abc-1") && !isBlockId("a b") && !isBlockId("<x>"));
});

test("블록 원문: 문단·목록 항목(하위 포함)·따로 선 ^id 는 앞 블록", () => {
  assert.equal(blockText(NOTE, "para1"), "첫 문단 첫 줄\n둘째 줄");
  assert.equal(blockText(NOTE, "li1"), "- 항목 하나\n  - 하위");
  assert.equal(blockText(NOTE, "code1"), "```js\nconst a = '^nope';\n```");
  assert.equal(blockText(NOTE, "없음"), null);
});

test("블록 id 달기: 문단 끝·인용 뒤 줄, 이미 있으면 그대로, 제목은 제목 링크", () => {
  const seq = (() => { let i = 0; return () => [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7][i++ % 7]; })();
  const a = ensureBlockId(NOTE, 5);
  assert.equal(a.id, "para1");
  assert.equal(a.text, NOTE);
  const q = ensureBlockId(NOTE, 19, seq);
  assert.ok(isBlockId(q.id));
  assert.ok(q.text.endsWith("> 인용\n> 둘\n\n^" + q.id));
  assert.equal(blockText(q.text, q.id), "> 인용\n> 둘");
  const hd = ensureBlockId(NOTE, 3);
  assert.equal(hd.heading, "제목");
  assert.throws(() => ensureBlockId(NOTE, 4), /빈 줄/);
  const li = ensureBlockId(NOTE, 10, seq);
  assert.ok(li.text.split("\n")[10].startsWith("- 항목 둘 ^"));
  assert.equal(blockLink("노트", "abc"), "[[노트#^abc]]");
});

test("읽기 화면: ^id 는 글에서 빠지고 data-block-id 로 붙는다", () => {
  const r = renderMarkdown(NOTE);
  assert.match(r.html, /<p data-line="5" data-block-id="para1">첫 문단 첫 줄\n?<br>?\s*둘째 줄<\/p>|data-block-id="para1"/);
  assert.doesNotMatch(r.html.replace(/<code[\s\S]*?<\/code>/g, ""), /\^para1|\^li1|\^code1/);
  assert.match(r.html, /<li data-line="8" data-block-id="li1">/);
  assert.match(r.html, /data-block-id="code1"/);
});

test("끼워 보기 새로 고침: 원본 블록을 한 번 고치면 끼운 곳(여러 곳) 모두 새 글", () => {
  let source = "앞\n\n회의는 금요일 ^meet\n\n뒤";
  const embeds = ["A.md", "B.md"].map(() => () => blockText(source, "meet"));
  assert.deepEqual(embeds.map((f) => f()), ["회의는 금요일", "회의는 금요일"]);
  source = source.replace("금요일", "월요일");
  assert.deepEqual(embeds.map((f) => f()), ["회의는 월요일", "회의는 월요일"]);
  const html = renderMarkdown(blockText(source, "meet")).html;
  assert.match(html, /회의는 월요일/);
});

test("블록 링크·끼워 보기 문법이 렌더된다", () => {
  const r = renderMarkdown("[[노트#^abc]] ![[노트#^abc]]", { resolve: () => "노트.md" });
  assert.match(r.html, /class="internal-link" data-href="노트#\^abc"/);
  assert.match(r.html, /class="embed-note" data-embed="노트#\^abc"/);
});

// ---------- 템플릿 단추 ----------
test("단추 설정: label·template·target, 기본 이름, 경로 검사", () => {
  const s = parseButtonSpec("label: 회의록 만들기\ntemplate: '[[틀/회의]]'\ntarget: 회의");
  assert.deepEqual(s, { label: "회의록 만들기", template: "틀/회의", target: "회의", name: null });
  assert.equal(parseButtonSpec("template: 틀/x").label, "새 노트 만들기");
  assert.throws(() => parseButtonSpec("template: ../밖"), /상대 폴더/);
  assert.throws(() => parseButtonSpec("template: x\ntarget: /절대"), /상대 폴더/);
  assert.throws(() => parseButtonSpec("label: x"), /template/);
  assert.throws(() => parseButtonSpec("template: x\nrun: rm"), /알 수 없는 설정/);
});

test("템플릿 채우기·새 노트 이름", () => {
  const now = new Date(2026, 9, 24, 9, 5);
  assert.equal(fillTemplate("# {{title}}\n{{date}} {{ time }} {{other}}", { title: "회의 2026-10-24", now }), "# 회의 2026-10-24\n2026-10-24 09:05 {{other}}");
  assert.equal(buttonNoteName({ template: "틀/회의.md", name: null }, now), "회의 2026-10-24");
  assert.equal(buttonNoteName({ template: "틀/회의", name: "주간" }, now), "주간 2026-10-24");
  assert.equal(parseButtonSpec("template: x\nname: 'a/b:c'").name, "a b c");
});

test("단추 붙이기: 이름은 글로만(XSS), 누르면 runButton", async () => {
  const { document, host } = dom();
  const calls = [];
  mount.setDbHost({ getNotes: () => new Map(), runButton: async (spec, from) => { calls.push([spec.template, from]); } });
  const box = document.createElement("div"); host.append(box);
  const spec = mount.mountButtonBox(box, "label: <img src=x onerror=alert(1)>\ntemplate: 틀/회의", "일/여기.md");
  const [b] = byTag(box, "button");
  assert.equal(b.textContent, "<img src=x onerror=alert(1)>");
  assert.equal(byTag(box, "img").length, 0);
  assert.equal(spec.template, "틀/회의");
  await b.fire("click");
  assert.deepEqual(calls, [["틀/회의", "일/여기.md"]]);
  const bad = document.createElement("div"); host.append(bad);
  assert.equal(mount.mountButtonBox(bad, "template: ../x", "a.md"), null);
  assert.match(bad.textContent, /단추 설정을 확인해 주세요/);
});

// ---------- 즐겨찾기·최근 ----------
test("즐겨찾기는 app.json(동기화), 최근은 workspace.json(이 기기만)", () => {
  assert.equal(fav.FAVORITES_FILE, ".odyssey/app.json");
  assert.equal(fav.FAVORITES_KEY, "bookmarks");
  assert.equal(fav.RECENT_FILE, ".odyssey/workspace.json");
  assert.equal(fav.RECENT_KEY, "recent");
  assert.equal(syncIgnored(fav.FAVORITES_FILE), false, "즐겨찾기는 기기끼리 같이");
  assert.equal(syncIgnored(fav.RECENT_FILE), true, "최근은 이 기기만");
});

test("즐겨찾기·최근 목록 다루기", () => {
  assert.deepEqual(fav.toggleFavorite(["a"], "b"), ["a", "b"]);
  assert.deepEqual(fav.toggleFavorite(["a", "b"], "a"), ["b"]);
  assert.deepEqual(fav.toggleFavorite(undefined, "a"), ["a"]);
  let r = [];
  for (const p of ["a", "b", "c", "a"]) r = fav.pushRecent(r, p);
  assert.deepEqual(r, ["a", "c", "b"]);
  for (let i = 0; i < 30; i++) r = fav.pushRecent(r, "n" + i);
  assert.equal(r.length, fav.RECENT_MAX);
  assert.deepEqual(fav.remapPaths(["x/a.md", "y.md", "x/b.md"], (p) => (p === "y.md" ? null : p.replace(/^x\//, "z/"))), ["z/a.md", "z/b.md"]);
});

// ---------- XSS ----------
test("XSS: odb·단추 펜스 안 HTML 은 escape, 가짜 자리(class·data-*)는 정화기가 벗긴다", () => {
  const evil = "```odb\nsource: '<img src=x onerror=alert(1)>'\nview: table\n```\n\n```odyssey-button\nlabel: </code><script>alert(1)</script>\ntemplate: x\n```\n\n<div class=\"widget-slot\" data-slot=\"r999:0\" data-widget=\"odb\" onclick=\"alert(1)\">가짜</div>";
  const r = renderMarkdown(evil);
  const tags = r.html.match(/<[a-z][^<>]*>/gi) || []; // 실제 태그만(escape 된 글은 글일 뿐)
  for (const t of tags) assert.doesNotMatch(t, /^<(script|img)|\son[a-z]+=/i, t);
  assert.equal((r.html.match(/class="widget-slot/g) || []).length, 2, "진짜 자리 둘만");
  assert.doesNotMatch(r.html, /data-slot="r999:0"/);
});

function el(tag, attrs = {}, ...kids) {
  return { nodeType: 1, tagName: tag.toUpperCase(), childNodes: kids.map((k) => (typeof k === "string" ? { nodeType: 3, nodeValue: k } : k)), getAttribute: (n) => (n in attrs ? attrs[n] : null), classList: { contains: (c) => String(attrs.class || "").split(" ").includes(c) }, ...attrs.props };
}

test("XSS: 내보내기 직렬화는 허용 태그·속성만, 글은 escape", () => {
  const tree = el("div", { class: "preview" },
    el("p", { onclick: "alert(1)", style: "x" }, "<b>글</b>"),
    el("script", {}, "alert(1)"),
    el("a", { href: "javascript:alert(1)" }, "링크"),
    el("a", { href: "https://ex.com/?a=1&b=2" }, "바깥"),
    el("img", { src: "https://track.example/x.png", alt: "\"><script>" }),
    el("svg", {}, el("script", {}, "x")),
    el("button", { class: "copy-code" }, "복사"),
    el("input", { props: { type: "checkbox", checked: true } }),
    el("td", { align: "center\" onmouseover=\"x" }, "칸"),
    el("p", { class: "a\" onmouseover=\"x" }, "속성 탈출"));
  const out = serializeSafe(tree, { imgSrc: (n) => n.getAttribute("src"), skip: (n) => n.classList.contains("copy-code") });
  assert.doesNotMatch(out, /<script|onclick|onmouseover|javascript:|style=|<svg|track\.example|<img/i);
  assert.match(out, /&lt;b&gt;글&lt;\/b&gt;/);
  assert.match(out, /href="https:\/\/ex.com\/\?a=1&amp;b=2" rel="noopener noreferrer"/);
  assert.match(out, /\[그림: &quot;&gt;&lt;script&gt;\]/);
  assert.match(out, /☑/);
  assert.doesNotMatch(out, /복사/);
  const okImg = serializeSafe(el("img", { alt: "a" }), { imgSrc: () => "data:image/png;base64,iVBORw0KGgo=" });
  assert.match(okImg, /^<img src="data:image\/png;base64,iVBORw0KGgo=" alt="a">$/);
});

test("내보낸 문서: 스크립트 없는 CSP·제목 escape·테마 변수만", () => {
  const html = exportDocument({ title: "</title><script>alert(1)</script>", bodyHtml: "<p>본문</p>", vars: { "--bg": "#fff", "--x": "red;} body{display:none", "bad key": "1" }, css: "p{} </style><script>" });
  assert.match(html, /Content-Security-Policy" content="default-src 'none'; img-src data:;/);
  assert.doesNotMatch(html, /<script/i);
  assert.match(html, /:root \{ --bg: #fff; \}/);
  assert.doesNotMatch(html, /display:none|bad key/);
  assert.equal(exportFileName('a/b:c*"?'), "a b c.html");
  assert.equal(exportFileName("  "), "노트.html");
});

run();
