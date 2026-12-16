// 노트 속성(사용자 2026-10-24 "노트 속성도 간편하게 추가할 수 있게") — web/js/props/propyaml.js(YAML 왕복 보존)·proptypes.js(종류 짐작·기록).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const Y = await import(web("props/propyaml.js"));
const T = await import(web("props/proptypes.js"));
const { readFrontmatter } = await import(web("db/frontmatter.js"));
const data = (t) => ({ ...readFrontmatter(t).data });

const RICH = [
  "---",
  "# 맨 위 주석",
  "title: '작은 따옴표'   # 제목 주석",
  "tags:",
  "  - 가",
  "  - \"나 다\"  # 항목 주석",
  "anchor: &a 값",
  "aliases: [하나, 둘]",
  "",
  "multi: |",
  "  여러 줄",
  "  값",
  "done: true",
  "---",
  "본문 # 제목 아님",
  "",
].join("\n");

test("왕복: 값이 같으면 원문 글자 그대로(모르는 형식·주석·빈 줄 포함)", () => {
  for (const [k, v] of [["title", "작은 따옴표"], ["tags", ["가", "나 다"]], ["aliases", ["하나", "둘"]], ["done", true]]) assert.equal(Y.setProp(RICH, k, v), RICH, k);
  assert.equal(Y.setProp("﻿---\r\na: 1\r\n---\r\n글", "a", 1), "﻿---\r\na: 1\r\n---\r\n글");
});

test("바꾼 키 줄만 바뀌고 나머지는 그대로(따옴표 종류·줄 끝 주석 유지)", () => {
  const out = Y.setProp(RICH, "title", "새 제목");
  assert.equal(out, RICH.replace("title: '작은 따옴표'   # 제목 주석", "title: '새 제목' # 제목 주석"));
  const d = data(out);
  assert.equal(d.title, "새 제목");
  assert.deepEqual(d.tags, ["가", "나 다"]);
});

test("블록 목록: 안 바뀐 항목 줄(주석·따옴표) 그대로, 새 항목은 같은 들여쓰기", () => {
  const out = Y.setProp(RICH, "tags", ["가", "나 다", "라"]);
  assert.ok(out.includes("tags:\n  - 가\n  - \"나 다\"  # 항목 주석\n  - 라\nanchor: &a 값"), out);
  const out2 = Y.setProp(RICH, "tags", ["나 다"]);
  assert.ok(out2.includes("tags:\n  - \"나 다\"  # 항목 주석\nanchor"), out2);
  assert.ok(Y.setProp(RICH, "tags", ["나 다", "가"]).includes("tags:\n  - \"나 다\"  # 항목 주석\n  - 가\nanchor"));
  assert.deepEqual(data(out2).tags, ["나 다"]);
});

test("흐름 목록은 흐름 모양 그대로", () => {
  const out = Y.setProp(RICH, "aliases", ["하나", "셋, 넷"]);
  assert.ok(out.includes('aliases: [하나, "셋, 넷"]\n'), out);
  assert.deepEqual(data(out).aliases, ["하나", "셋, 넷"]);
});

test("들여쓰기 없는 목록(Obsidian 모양)도 그 모양으로 · 빈 [] 에 넣으면 블록 목록", () => {
  const t = "---\ntags:\n- 가\n- 나\n---\n";
  assert.equal(Y.setProp(t, "tags", ["가", "나", "다"]), "---\ntags:\n- 가\n- 나\n- 다\n---\n");
  assert.equal(Y.setProp("---\n분류: []\n---\n", "분류", ["일"]), "---\n분류:\n  - 일\n---\n");
  assert.equal(Y.setProp("---\n분류:\n  - 일\n---\n", "분류", []), "---\n분류: []\n---\n");
});

test("새 키: 닫는 줄 앞에, 머리말이 없으면 새로(CRLF·BOM 따름)", () => {
  assert.equal(Y.setProp("본문", "상태", "진행"), "---\n상태: 진행\n---\n본문");
  assert.equal(Y.setProp("﻿글\r\n둘", "n", 3), "﻿---\r\nn: 3\r\n---\r\n글\r\n둘");
  assert.equal(Y.setProp("---\na: 1\n---\n", "목록", ["x", "y"]), "---\na: 1\n목록:\n  - x\n  - y\n---\n");
  assert.equal(Y.setProp("---\na: 1\n---\n", "빈", null), "---\na: 1\n빈:\n---\n");
  assert.equal(Y.setProp("---\na: 1\n---\n", "링크", "[[노트]]"), "---\na: 1\n링크: \"[[노트]]\"\n---\n");
  assert.equal(Y.setProp("---\n---\n글", "a", "b"), "---\na: b\n---\n글");
});

test("따옴표가 꼭 필요한 글만 따옴표(true·숫자·# · : 앞 대시)", () => {
  for (const s of ["true", "12", "null", "a #b", "a: b", "- x", "[x]", " 앞칸", "#태그", "'q"]) {
    const out = Y.setProp("", "k", s);
    assert.equal(data(out).k, s, `${s} → ${out}`);
    assert.ok(/k: ["']/.test(out), out);
  }
  assert.equal(Y.setProp("", "k", "2026-10-24"), "---\nk: 2026-10-24\n---\n");
  assert.equal(Y.setProp("", "k", "보통 글"), "---\nk: 보통 글\n---\n");
});

test("모르는 형식 키(앵커·여러 줄)는 다른 키를 고쳐도 그대로, 그 키를 고치면 그 줄만 바뀜", () => {
  const out = Y.setProp(RICH, "done", false);
  assert.ok(out.includes("anchor: &a 값\n") && out.includes("multi: |\n  여러 줄\n  값\n") && out.includes("done: false\n---"));
  const out2 = Y.setProp(RICH, "multi", "한 줄");
  assert.ok(out2.includes("\nmulti: 한 줄\ndone: true"), out2);
  assert.ok(out2.includes("anchor: &a 값\n"));
});

test("지우기: 그 키 줄만, 마지막 키면 머리말째", () => {
  const out = Y.removeProp(RICH, "tags");
  assert.equal(out, RICH.replace('tags:\n  - 가\n  - "나 다"  # 항목 주석\n', ""));
  assert.equal(Y.removeProp("---\na: 1\n---\n본문", "a"), "본문");
  assert.equal(Y.removeProp("---\n# 주석\na: 1\n---\n본문", "a"), "---\n# 주석\n---\n본문");
  assert.equal(Y.removeProp(RICH, "없음"), RICH);
});

test("순서 바꾸기: 줄 덩어리 그대로 옮김", () => {
  const t = "---\na: 1\nb:\n  - x\nc: 3 # 씨\n---\n";
  assert.equal(Y.moveProp(t, "c", "a"), "---\nc: 3 # 씨\na: 1\nb:\n  - x\n---\n");
  assert.equal(Y.moveProp(t, "a", "c", true), "---\nb:\n  - x\nc: 3 # 씨\na: 1\n---\n");
  assert.equal(Y.moveProp(t, "b", "b"), t);
});

test("이름 바꾸기·목록 읽기", () => {
  assert.equal(Y.renameProp("---\na: 1 # 주\nb: 2\n---\n", "a", "새 이름"), "---\n새 이름: 1 # 주\nb: 2\n---\n");
  const l = Y.listProps(RICH);
  assert.deepEqual(l.items.map((i) => i.key), ["title", "tags", "anchor", "aliases", "multi", "done"]);
  assert.ok(l.items.find((i) => i.key === "anchor").unsupported);
  assert.ok(Y.listProps("---\na: 1\na: 2\n---\n").error);
  assert.equal(Y.listProps("글").present, false);
});

test("종류 짐작", () => {
  assert.equal(T.inferType("tags", null), "tags");
  assert.equal(T.inferType("aliases", "x"), "multitext");
  assert.equal(T.inferType("x", true), "checkbox");
  assert.equal(T.inferType("x", 3.5), "number");
  assert.equal(T.inferType("x", ["a"]), "multitext");
  assert.equal(T.inferType("x", "2026-10-24"), "date");
  assert.equal(T.inferType("x", "2026-10-24T09:30"), "datetime");
  assert.equal(T.inferType("x", "[[노트]]"), "link");
  assert.equal(T.inferType("x", "글"), "text");
  assert.equal(T.typeOf("x", "글", { x: "date" }), "date");
  assert.equal(T.typeOf("x", "글", { x: "엉뚱" }), "text");
  const names = T.vaultPropNames([{ 상태: "a", 마감: "2026-01-01", icon: "x" }, { 마감: "2026-02-02", 점수: 3 }], { 기록만: "number" });
  assert.deepEqual(names.map((n) => [n.name, n.type]), [["마감", "date"], ["상태", "text"], ["점수", "number"], ["기록만", "number"]]);
});

test("종류 바꾸기 값 옮기기", () => {
  assert.deepEqual(T.coerce("가, 나", "multitext"), ["가", "나"]);
  assert.equal(T.coerce(["가", "나"], "text"), "가, 나");
  assert.deepEqual(T.coerce(["#a b", "c"], "tags"), ["a-b", "c"]);
  assert.equal(T.coerce("12", "number"), 12);
  assert.equal(T.coerce("x", "number"), null);
  assert.equal(T.coerce("yes", "checkbox"), true);
  assert.equal(T.coerce("2026-10-24T10:00", "date"), "2026-10-24");
  assert.equal(T.coerce("2026-10-24", "datetime"), "2026-10-24T00:00");
  assert.equal(T.coerce("노트", "link"), "[[노트]]");
  assert.equal(T.coerce("[[노트]]", "link"), "[[노트]]");
  assert.deepEqual(T.emptyValue("tags"), []);
  assert.equal(T.emptyValue("checkbox"), false);
  assert.equal(T.parseNumber(" 1,200 "), 1200);
  assert.throws(() => T.parseNumber("12abc"));
});

test("종류 바꾸기는 값을 안 바꾸고 맞지 않으면 경고만(mismatch)", async () => {
  // 맞음
  for (const [t, v] of [["text", "가"], ["number", 3], ["checkbox", false], ["date", "2026-10-24"], ["datetime", "2026-10-24T10:00"], ["datetime", "2026-10-24"],
    ["link", "[[노트]]"], ["link", "https://example.com"], ["multitext", ["가"]], ["tags", []], ["number", null], ["date", ""], ["text", undefined]]) assert.equal(T.mismatch(t, v), false, `${t} ${JSON.stringify(v)}`);
  // 다름
  for (const [t, v] of [["text", 3], ["text", true], ["text", ["가"]], ["number", "3"], ["checkbox", "yes"], ["date", "내일"], ["datetime", "10시"],
    ["link", "노트"], ["multitext", "가"], ["tags", "가"], ["number", [1]]]) assert.equal(T.mismatch(t, v), true, `${t} ${JSON.stringify(v)}`);
  // 종류를 바꾸는 코드(노트 칸 setType·표 열 머리 메뉴)는 종류 기록만 쓰고 노트 머리말은 건드리지 않는다
  const rec = T.typesText(T.parseTypes('{"types": {"점수": "number"}}'), "점수", "text");
  assert.equal(JSON.parse(rec).types["점수"], "text");
  const { readFileSync } = await import("node:fs");
  const panel = readFileSync(new URL("../../web/js/props/panel.js", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const setType = panel.slice(panel.indexOf("async function setType("), panel.indexOf("\n  }\n", panel.indexOf("async function setType(")));
  assert.ok(setType.includes("saveType(") && !/setProp|change\(|coerce/u.test(setType), setType);
  const cols = readFileSync(new URL("../../web/js/props/odbcols.js", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const hm = cols.indexOf("function headMenu("); const typeItem = cols.slice(cols.indexOf("for (const [t, label] of PROP_TYPES)", hm), cols.indexOf("sub.append(b)", hm));
  assert.ok(typeItem.includes("saveType(") && !/writeNote|setProp|coerce/u.test(typeItem), typeItem);
});

test("종류 기록(.odyssey/types.json): 모르는 칸 보존·이름 옮기기·잘못된 글 무시", () => {
  const p = T.parseTypes('{"types":{"a":"date","b":"엉뚱","__proto__":"text"},"other":1}');
  assert.deepEqual({ ...p.types }, { a: "date" });
  const t = T.typesText(p, "c", "tags");
  assert.deepEqual(JSON.parse(t), { types: { a: "date", b: "엉뚱", c: "tags" }, other: 1 });
  assert.deepEqual(JSON.parse(T.renameTypeText(T.parseTypes(t), "a", "새")).types, { b: "엉뚱", c: "tags", 새: "date" });
  assert.deepEqual({ ...T.parseTypes("{깨짐").types }, {});
  assert.deepEqual(JSON.parse(T.typesText(T.parseTypes(""), "x", "number")), { types: { x: "number" } });
});

test("날짜 칸 값", () => {
  assert.equal(T.toInputValue("date", "2026-10-24T10:00"), "2026-10-24");
  assert.equal(T.toInputValue("datetime", "2026-10-24 10:00:00"), "2026-10-24T10:00");
  assert.equal(T.toInputValue("date", null), "");
});

test("props.css: hex·px 없음, 쓰는 변수는 theme.css 에 있다, index.html 이 읽는다 · 속성 코드는 innerHTML·밖 주소 없음", async () => {
  const { readFileSync, readdirSync } = await import("node:fs");
  const css = readFileSync(new URL("../../web/css/props.css", import.meta.url), "utf8").replace(/\r\n/g, "\n").replace(/\/\*[\s\S]*?\*\//g, "");
  assert.deepEqual(css.split("\n").filter((l) => /#[0-9a-fA-F]{3,8}\b/.test(l) || /\d+px\b/.test(l)), []);
  const theme = readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8").replace(/\r\n/g, "\n") + readFileSync(new URL("../../web/css/tokens.css", import.meta.url), "utf8"); // 공용 토큰 이름은 tokens.css
  for (const v of new Set(css.match(/--[a-z0-9-]+(?=[,)])/g) || [])) assert.ok(theme.includes(v + ":"), v);
  assert.ok(readFileSync(new URL("../../web/index.html", import.meta.url), "utf8").replace(/\r\n/g, "\n").includes('href="css/props.css"'));
  const dir = new URL("../../web/js/props/", import.meta.url);
  for (const f of readdirSync(dir)) {
    const js = readFileSync(new URL(f, dir), "utf8").replace(/\r\n/g, "\n");
    assert.ok(!/innerHTML|insertAdjacentHTML|setAttribute\("style"|https?:\/\//.test(js), f);
  }
});

test("종류 기록 캐시: forgetTypes 뒤 새 types.json 을 읽고, 앱이 볼트 열기·파일 새로 읽기에서 부른다(R0446)", async () => {
  const H = await import(web("props/host.js"));
  const files = { [T.TYPES_PATH]: JSON.stringify({ types: { a: "text" } }) };
  H.setPropsHost({ readFile: async (p) => files[p] ?? null, writeFile: async (p, t) => { files[p] = t; } });
  await H.loadTypes();
  files[T.TYPES_PATH] = JSON.stringify({ types: { a: "text", b: "number" } }); // 다른 기기에서 동기화로 바뀜
  H.forgetTypes();
  await H.saveType("c", "date");
  const saved = JSON.parse(files[T.TYPES_PATH]).types;
  assert.equal(saved.b, "number", "동기화로 받은 b 가 남아야 한다");
  assert.equal(saved.c, "date");
  const { readFileSync } = await import("node:fs");
  const app = readFileSync(new URL("../../web/js/app.js", import.meta.url), "utf8");
  assert.match(app, /S\.index = new VaultIndex\(\); forgetTypes\(\);/);
  assert.match(app, /if \(typesMtime !== S\.typesMtime\) \{ S\.typesMtime = typesMtime; forgetTypes\(\); \}/);
});

await run();
