import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const L = await import(web("links.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const { renderMarkdown } = await import(web("markdown.js"));

test("위키 링크 세 모양", () => {
  const ls = L.extractLinks("가 [[노트]] 나 [[노트|별칭]] 다 [[노트#제목]] 라 [[폴더/노트#제목|별]] ![[그림.png]]");
  assert.equal(ls.length, 5);
  assert.deepEqual(ls.map((l) => [l.target, l.subpath, l.alias, l.embed]), [
    ["노트", null, null, false], ["노트", null, "별칭", false], ["노트", "제목", null, false], ["폴더/노트", "제목", "별", false], ["그림.png", null, null, true]]);
});

test("코드 안 링크·태그는 세지 않는다", () => {
  const t = "앞 [[a]] `[[b]]` #진짜\n```\n[[c]] #가짜\n```\n%% [[d]] %%\n<!-- [[e]] -->";
  assert.deepEqual(L.extractLinks(t).map((l) => l.target), ["a"]);
  assert.deepEqual(L.extractTags(t).map((x) => x.tag), ["진짜"]);
});

test("마크다운 링크(내부만)", () => {
  const ls = L.extractLinks("[가](폴더/노트%20하나.md) [밖](https://ex.com) [상대](../b.md#제목) [꺾쇠](<a b.md>)");
  assert.deepEqual(ls.map((l) => [l.kind, l.target, l.subpath]), [["md", "폴더/노트 하나.md", null], ["md", "../b.md", "제목"], ["md", "a b.md", null]]);
});

test("태그: 본문·머리말·중첩, 숫자만은 아님", () => {
  const t = "---\ntags: [일, \"#둘\"]\ntag: 셋\n---\n#넷/다섯 #123 a#아님 (#여섯) # 제목아님";
  const tags = L.extractTags(t).map((x) => x.tag);
  assert.deepEqual(tags.sort(), ["넷/다섯", "여섯", "둘", "일"].sort());
});

test("머리말 읽기: 목록 두 모양·따옴표·숫자·불", () => {
  const fm = L.parseFrontmatter("---\ntitle: \"제목: 둘\"\naliases:\n  - 하나\n  - 둘\nn: 3\nok: true\nempty:\n---\n본문");
  assert.equal(fm.present, true);
  assert.deepEqual(fm.data, { title: "제목: 둘", aliases: ["하나", "둘"], n: 3, ok: true, empty: null });
  assert.equal("---\ntitle: \"제목: 둘\"\naliases:\n  - 하나\n  - 둘\nn: 3\nok: true\nempty:\n---\n본문".slice(fm.end), "본문");
  assert.equal(L.parseFrontmatter("본문만").present, false);
});

test("머리말 파서 한 판(R0451): 관대 읽기는 옛 결과 그대로, 엄격 쓰기는 거부", async () => {
  const { readFrontmatter } = await import(web("db/frontmatter.js"));
  // [입력, 옛 links 파서 data, 본문 시작 end, 엄격 판의 거부 방식]
  const table = [
    ["---\ntitle: 회의: 정리\nk: v\n---\n본문", { title: "회의: 정리", k: "v" }, 27, "unsupported"],
    ["---\na: 1\na: 2\n---\n본문", { a: 2 }, 18, "throw"],
    ["---\na: \"unterminated\n---\n본문", { a: "\"unterminated" }, 25, "unsupported"],
  ];
  for (const [text, data, end, strict] of table) {
    const fm = L.parseFrontmatter(text);
    assert.deepEqual(fm, { data, raw: text.slice(4, end - 5), end, error: null, present: true }, text);
    assert.equal(text.slice(fm.end), "본문");
    if (strict === "throw") assert.throws(() => readFrontmatter(text), /중복/);
    else assert.ok(Object.keys(readFrontmatter(text).unsupported).length === 1, text);
  }
  // 옛 판과 같게: BOM 앞 머리말은 본문, `tags: #a` 는 글 "#a", 틀린 줄은 data {} + error
  assert.equal(L.parseFrontmatter("﻿---\na: 1\n---\n").present, false);
  assert.deepEqual(L.parseFrontmatter("---\ntags: #a\n---\n").data, { tags: "#a" });
  const bad = L.parseFrontmatter("---\nbad\n---\n본문");
  assert.deepEqual([bad.present, bad.data, bad.end], [true, {}, 12]); assert.ok(bad.error);
});

test("제목 목록·글자 수", () => {
  const t = "---\na: 1\n---\n# 하나\n본문 낱말 셋\n## 둘 ##\n```\n# 코드\n```";
  assert.deepEqual(L.extractHeadings(t).map((h) => [h.level, h.text, h.line]), [[1, "하나", 3], [2, "둘", 5]]);
  const wc = L.wordCount("---\na: 1\n---\n한 줄 셋\nword two");
  assert.deepEqual(wc, { words: 5, chars: 13 });
});

test("링크 해석: 이름·경로·대소문자·같은 폴더 우선", () => {
  const r = L.makeResolver(["a/노트.md", "b/노트.md", "c/Unique.md", "img/그림.png", "a/sub/x.md"]);
  assert.equal(r.resolve("unique", "z.md"), "c/Unique.md");
  assert.equal(r.resolve("노트", "b/y.md"), "b/노트.md");
  assert.equal(r.resolve("a/노트", "b/y.md"), "a/노트.md");
  assert.equal(r.resolve("sub/x", "q.md"), "a/sub/x.md");
  assert.equal(r.resolve("그림.png", "q.md"), "img/그림.png");
  assert.equal(r.resolve("없음", "q.md"), null);
  assert.equal(r.resolve("../노트", "a/sub/x.md"), "a/노트.md");
  assert.equal(r.linkText("c/Unique.md"), "Unique");
  assert.equal(r.linkText("a/노트.md"), "a/노트");
});

test("이름 바꾸기 → 링크 자동 고침(별칭·제목·심기 유지, 코드 안은 그대로)", () => {
  const oldP = ["옛.md", "다른.md", "폴더/깊은.md"];
  const newP = ["새 이름.md", "다른.md", "폴더/깊은.md"];
  const ren = new Map([["옛.md", "새 이름.md"]]);
  const t = "[[옛]] [[옛|별]] [[옛#제목|별]] ![[옛]] [[다른]] `[[옛]]` [md](옛.md) [md2](옛.md#제목)";
  const r = L.rewriteLinks(t, "다른.md", oldP, ren, newP);
  assert.equal(r.text, "[[새 이름]] [[새 이름|별]] [[새 이름#제목|별]] ![[새 이름]] [[다른]] `[[옛]]` [md](%EC%83%88%20%EC%9D%B4%EB%A6%84.md) [md2](%EC%83%88%20%EC%9D%B4%EB%A6%84.md#%EC%A0%9C%EB%AA%A9)");
  assert.equal(r.count, 6);
});

test("폴더로 옮기기 → 경로로 쓴 링크는 경로로", () => {
  const r = L.rewriteLinks("[[폴더/깊은]] [[깊은]]", "x.md", ["x.md", "폴더/깊은.md"], new Map([["폴더/깊은.md", "새폴더/깊은.md"]]), ["x.md", "새폴더/깊은.md"]);
  assert.equal(r.text, "[[새폴더/깊은]] [[깊은]]");
});

test("언급 찾기: 링크·주소 안은 빼고", () => {
  const hits = L.findMentions("회의록 보기. [[회의록]] 그리고 회의록은 https://x/회의록", ["회의록"]);
  assert.equal(hits.length, 2);
});

test("색인: 백링크·나가는 링크·없는 링크·태그 수·검색", () => {
  const ix = new VaultIndex();
  ix.setFiles([{ path: "a.md", kind: "file" }, { path: "b.md", kind: "file" }, { path: "f/c.md", kind: "file" }, { path: "회의.md", kind: "file" }]);
  ix.setNote("회의.md", "회의 노트");
  ix.setNote("a.md", "# A\n[[b]] [[없는것]] #일/둘\n두 번 [[b|비]]");
  ix.setNote("b.md", "b 본문 a 언급 없음 #일");
  ix.setNote("f/c.md", "[[a]] 회의 내용 b");
  assert.deepEqual(ix.backlinks("b.md").map((x) => [x.source, x.count]), [["a.md", 2]]);
  assert.deepEqual(ix.outgoing("a.md").map((o) => [o.target, o.resolved, o.count]), [["b", "b.md", 2], ["없는것", null, 1]]);
  assert.deepEqual(ix.tagCounts().map((t) => [t.tag, t.count]), [["일", 2], ["일/둘", 1]]);
  assert.deepEqual(ix.search("내용").map((r) => r.path), ["f/c.md"]);
  assert.deepEqual(ix.search("tag:#일/둘").map((r) => r.path), ["a.md"]);
  assert.deepEqual(ix.search("#일 -언급").map((r) => r.path), ["a.md"]);
  assert.deepEqual(ix.search("path:f/ b").map((r) => r.path), ["f/c.md"]);
  assert.deepEqual(ix.unlinkedMentions("회의.md").map((x) => x.source), ["f/c.md"]);
  assert.equal(ix.suggest("b")[0].path, "b.md");
});

test("색인: 경로 그대로면 해석기 그대로, 감시 경로 계획(폴더 끼면 전체)", () => {
  const ix = new VaultIndex();
  const f = (path, mtime = 1) => ({ path, kind: "file", mtime, size: 1 });
  ix.setFiles([{ path: "d", kind: "folder", mtime: 0, size: 0 }, f("a.md"), f("d/b.md")]);
  const r = ix.resolver;
  ix.setFiles([{ path: "d", kind: "folder", mtime: 0, size: 0 }, f("a.md", 2), f("d/b.md")]);
  assert.equal(ix.resolver, r);
  assert.equal(ix.files.get("a.md").mtime, 2);
  ix.setFiles([{ path: "d", kind: "folder", mtime: 0, size: 0 }, f("a.md"), f("d/c.md")]);
  assert.notEqual(ix.resolver, r);
  const st = { kind: "file", mtime: 5, size: 3 };
  assert.deepEqual(ix.planWatch(["a.md", "d/c.md", "x.md", "d/new.md"], [st, null, null, st]),
    { up: [{ path: "a.md", ...st }, { path: "d/new.md", ...st }], gone: ["d/c.md"] });
  assert.equal(ix.planWatch(["d"], [null]), null); // 폴더 지움
  assert.equal(ix.planWatch(["e"], [{ kind: "folder", mtime: 0, size: 0 }]), null); // 폴더 생김
  assert.equal(ix.planWatch(["e/a.md"], [st]), null); // 모르는 폴더 안
});

test("줄 안 코드: 같은 길이 백틱끼리 짝, 닫히지 않은 긴 백틱도 곧 끝난다", () => {
  assert.equal(L.maskCode("a ``b` c `d` e"), "a ``b     d` e");
  assert.deepEqual(L.extractLinks("`[[x]]` ``[[y]]`` ```[[z]]`").map((l) => l.target), ["z"]);
  const s = "a " + "`".repeat(200000) + "x";
  const t = performance.now();
  L.maskCode(s);
  renderMarkdown(s);
  // 되짚기 정규식은 이 길이에서 수십 초, 한 번 훑기는 수 ms — 넉넉한 상한
  assert.ok(performance.now() - t < 2000, `${(performance.now() - t).toFixed(0)}ms`);
});

test("이름 바꾸기: 마크다운 링크 제목은 남고, \\[ 로 막은 글은 링크가 아니다", () => {
  const re = (s) => L.rewriteLinks(s, "n.md", ["a.md"], new Map([["a.md", "b.md"]]), ["b.md"]).text;
  assert.equal(re('[x](a.md "tip")'), '[x](b.md "tip")');
  assert.equal(re('[x](a.md#h "t")'), '[x](b.md#h "t")');
  assert.equal(L.extractLinks("\\[x](a.md)").length, 0);
  assert.equal(re("\\[x](a.md)"), "\\[x](a.md)");
  assert.equal(re("\\\\[x](a.md)"), "\\\\[x](b.md)"); // 백슬래시 둘은 서로 막고 링크는 산다
});

test("마크다운 링크 이름표의 이스케이프한 괄호(\\[ \\])는 괄호로 세지 않는다", () => {
  const src = "가 [v \\= \\[1.0, 2.0, …](ergo://pad/a.odpad#r1) 나 [\\[0, 1)](x.md) 다 [a \\] b](y.md) 라 [짝 [맞음] 괄호](z.md)";
  const got = L.scanMdLinks(src).map((l) => [l.label, l.href]);
  assert.deepEqual(got, [["v \\= \\[1.0, 2.0, …", "ergo://pad/a.odpad#r1"], ["\\[0, 1)", "x.md"], ["a \\] b", "y.md"], ["짝 [맞음] 괄호", "z.md"]]);
});

test("ergo://note/ 링크도 백링크로 센다(R0746 가8) — 링크·나가는 링크·이름 바꾸기 고쳐쓰기에는 안 들어간다", () => {
  const ix = new VaultIndex();
  ix.setFiles([{ path: "설계/축.md", kind: "file" }, { path: "a.md", kind: "file" }, { path: "x/a.md", kind: "file" }, { path: "b.md", kind: "file" }]);
  ix.setNote("설계/축.md", "축 본문");
  ix.setNote("a.md", "[축](ergo://note/%EC%84%A4%EA%B3%84/%EC%B6%95.md#%ED%95%98%EC%A4%91) 와 [또](ergo://note/%EC%84%A4%EA%B3%84/%EC%B6%95.md?vault=%EB%8B%A4%EB%A5%B8)");
  ix.setNote("b.md", "[이름만 같은](ergo://note/a.md) `[코드](ergo://note/설계/축.md)` ![그림꼴](ergo://note/설계/축.md) [패드](ergo://pad/a.odpad)");
  ix.setNote("x/a.md", "[없는](ergo://note/없는.md)");
  assert.deepEqual(ix.backlinks("설계/축.md").map((x) => [x.source, x.count]), [["a.md", 2]]);
  assert.deepEqual(ix.backlinks("a.md").map((x) => x.source), ["b.md"], "경로가 정확히 맞는 것만(x/a.md 로 넘어가지 않는다)");
  assert.deepEqual(ix.backlinks("x/a.md"), []);
  assert.deepEqual(ix.outgoing("a.md"), [], "나가는 링크 목록은 그대로");
  assert.equal(ix.backlinks("설계/축.md")[0].lines[0].text.startsWith("[축]"), true);
  // 파일이 들고 나면 다시 센다
  ix.setFiles([{ path: "a.md", kind: "file" }, { path: "b.md", kind: "file" }]);
  assert.deepEqual(ix.backlinks("설계/축.md"), []);
  // NFD 파일 이름도 맞는다
  const nfd = "설계/축.md".normalize("NFD");
  ix.setFiles([{ path: nfd, kind: "file" }, { path: "a.md", kind: "file" }]);
  assert.deepEqual(ix.backlinks(nfd).map((x) => x.source), ["a.md"]);
});

test("extractErgoNoteLinks: 코드·그림 꼴·이스케이프·패드 링크는 건너뛴다", () => {
  const got = L.extractErgoNoteLinks("\\[no](ergo://note/a.md) [ok](<ergo://note/b%20c.md#h>) [pad](ergo://pad/a.odpad)");
  assert.deepEqual(got.map((l) => [l.target, l.subpath]), [["b c.md", "h"]]);
});

await run();
