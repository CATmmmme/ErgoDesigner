// Rust 핵심(core/src/blocks.rs, WASM) ↔ 웹에 남은 JS 판(blocks/model.js 의 parseBlocksJs, 옛 보관본과 같다고 이 시험이 확인했던 것) 차이 시험 — R0625 3단계 다섯째 묶음(블록 나무 parseBlocks).
// 비교는 줄 배열 전부 + 블록 나무 전부(블록마다 키 순서·값·부모 객체 연결·자식 배열)다.
// 입력은 고정 씨앗 난수: 줄마다 토큰 판(목록 표지·인용·알림·펜스·제목·구분선·setext·수식·표·머리말·빈칸 글자·줄끝 글자·짝 없는 서로게이트…)에서 뽑아 이어 붙인 노트(1~40 줄, CRLF·끝 빈칸 섞음)
// + 이 저장소의 모든 .md 글 + 손으로 고른 경계. PARITY_X=12 처럼 곱수를 주면 난수 사례를 늘린다(씨앗도 바뀐다).
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync, mkdtempSync, mkdirSync, copyFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { test, run, web } from "./harness.mjs";

const X = Math.max(1, Number(process.env.PARITY_X) || 1);
const NEW = await import(web("blocks/model.js"));

function rng(seed) {
  let a = (seed + (X - 1) * 7919) >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p };
}

/** 나무를 글로: 블록 순서대로 키 순서·값, 부모는 번호, 부모·자식 연결이 서로 맞는지까지 */
function desc(tree) {
  const ids = new Map();
  const rows = [];
  const walk = (list, parent) => {
    for (const b of list) {
      ids.set(b, rows.length);
      if (b.parent !== parent) return "부모 객체가 다름";
      const row = [];
      for (const k of Object.keys(b)) row.push(k + "=" + (k === "parent" ? (b.parent ? ids.get(b.parent) : "null") : k === "children" ? "[" + b.children.length + "]" : JSON.stringify(b[k])));
      rows.push(row.join(";"));
      const e = walk(b.children, b);
      if (e) return e;
    }
    return null;
  };
  const err = walk(tree.blocks, null);
  return JSON.stringify({ lines: tree.lines, err, rows });
}
const outcome = (fn) => { try { return "ok:" + desc(fn()); } catch (e) { return "err:" + (e instanceof Error ? e.constructor.name : "?"); } };

const stats = new Map();
const kindCount = new Map(); // JS 판이 만든 블록 종류별 수(시험 입력이 모든 종류·접기·종류 이름을 건드리는지 보려고)
const mismatches = [];
let reported = 0;
function compare(cat, text) {
  stats.set(cat, (stats.get(cat) ?? 0) + 1);
  const a = outcome(() => NEW.parseBlocksJs(text));
  if (a.startsWith("ok:")) { const w = (l) => { for (const b of l) { const k = b.kind + (b.kind === "callout" ? ":" + b.fold : b.kind === "list" ? ":" + b.sub : b.kind === "code" ? ":" + (b.closed ? "닫힘" : "열림") : ""); kindCount.set(k, (kindCount.get(k) ?? 0) + 1); w(b.children); } }; w(NEW.parseBlocksJs(text).blocks); }
  const b = outcome(() => NEW.parseBlocks(text));
  if (a !== b) mismatches.push({ cat, input: text, old: a.slice(0, 500), neu: b.slice(0, 500) });
}
function finish() {
  const fresh = mismatches.slice(reported);
  reported = mismatches.length;
  if (!fresh.length) return;
  const show = fresh.slice(0, 5).map((m) => `[${m.cat}] 입력 ${JSON.stringify(m.input).slice(0, 500)}\n  JS ${m.old}\n  Rust ${m.neu}`).join("\n");
  assert.fail(`JS 판과 다른 결과 ${fresh.length}건:\n${show}`);
}

// ---------- 줄 토큰 판 ----------
const SP = ["", "", "", " ", "  ", "   ", "    ", "     ", "\t", " \t", " ", "　"];
const MARK = ["- ", "* ", "+ ", "-", "1. ", "2) ", "10. ", "123456789. ", "1234567890. ", "1.", "-\t", "-  ", "-    x", "- [ ] ", "- [x] ", "- [X] ", "- [ ]", "- [y] ", "-[ ] ", "1. [ ] ", "+  ", "*  [x]"];
const QUOTE = ["> ", ">", "  >", "    >", ">> ", "> - ", "> > ", "> 1. ", "> ```", ">```js", "> # ", "> ---"];
const CALL = ["> [!note]", "> [!NOTE]+ t", "> [!x|ic]- t", "> [!card-page] [[a]]", "> [!toggle-h2]", "> [!]", "> [! a]", ">[!tip]", ">  [!tip]", "> [!a_b-C|]+", "> [!a|b", "> [!a]+-", "> [!카드]", "> [!note] x", "> [!note]\rx", "   > [!todo]- 할", "> [!a|b\tc]+ ok"];
const FENCE = ["```", "```js", "```JS", "~~~", "~~~~ py", "``` a`b", "```` x", "`` x", "   ```", "    ```", "```columns", "```columns w=30,70", "```Columns", "```COLUMNS", "```odb", "```ODB", "```odyssey-db", "```Odyssey-DB", "```ｃolumns", "```columnſ", "```Kolumns", "```İ", "~~~ a`b", "~~~ x", "```js ", "```\r", "``` \t js x", "``` js", "```　js", "~~~~~", "```` ", "```\u0001"];
const HEAD = ["#", "# a", "## a", "###### a", "####### a", "#a", "  ## b", "#\tx", "    # x", "## b ##", "# ", "# a", "# a b"];
const HR = ["---", "***", "___", "- - -", "* * *", "_ _ _", " ***", "  ---", "    ---", "--", "-- -", "---\t", "-*-", "- -", "***x", "_____", "- - - -"];
const SET = ["===", "---", "=", "  ===", " --- ", "=\t", "=-", "- ="];
const MATH = ["$$", "$$x$$", "$$ x", "x $$", "$$$$", "  $$", "$$\t", "$$ x $$", "$$$", "   $$a", "    $$a", " $$"];
const TAB = ["| a | b |", "|---|---|", "--|--", ":-:|:-", "|:--|", "| - |", "a|b", "|", "-", "|-", "| --- | ---: |", "|--||--|", " :--: | --: ", "-:-", "| |", "a | b", "x|y z", "|:-|-:|"];
const FM = ["---", "...", "a: 1", "title: x"];
const WEIRD = ["", " ", "\t", " ", "　", "﻿", " ", " ", "\r", "a\rb", "a b", "a b", "\ud83d", "\ude00", "😀", "a\ud83dx", "한글", "문단 텍스트", "text", "text ^id", "\u0000", "\u000b", "\u000c", " ", " ", " ", " "];
const TAILS = ["", "", "", "", " ", "\t", " x", " [[a]]", " **b**", " #t", " ^id", "\r", " ", " ", "  "];

function line(r) {
  const k = r.int(100);
  let base;
  if (k < 14) base = r.pick(SP) + r.pick(MARK) + r.pick(["a", "b c", "", "x", "[ ] t", "[x] d", "항목"]);
  else if (k < 24) base = r.pick(SP) + r.pick(QUOTE) + r.pick(["a", "", "b c", "[!note] t"]);
  else if (k < 31) base = r.pick(CALL);
  else if (k < 44) base = r.pick(SP) + r.pick(FENCE);
  else if (k < 51) base = r.pick(SP) + r.pick(HEAD);
  else if (k < 56) base = r.pick(HR);
  else if (k < 60) base = r.pick(SET);
  else if (k < 65) base = r.pick(MATH);
  else if (k < 72) base = r.pick(TAB);
  else if (k < 74) base = r.pick(FM);
  else if (k < 80) base = r.pick(WEIRD);
  else base = r.pick(SP) + r.pick(["plain", "text a b", "한글 문장", "x", "a|b", "- a", "1. b", "", "", ""]);
  return base + (r.chance(0.2) ? r.pick(TAILS) : "");
}

// 짝이 맞은 덩어리(여는·닫는 펜스, 표, 알림+본문, 수식 쌍, setext) — 무작위 줄만으로는 드물어서 따로 만든다
function chunk(r) {
  const ch = r.pick(["`", "~"]), run = ch.repeat(3 + r.int(3)), ind = r.pick(["", "", "", " ", "  ", "   ", "    "]);
  const body = () => Array.from({ length: r.int(4) }, () => r.pick(["x", "- a", "# h", "", "  ", run, ch.repeat(2), "> q", "| a |", "$$", "    " + run, "a`b"]));
  switch (r.int(7)) {
    case 0: return [ind + run + r.pick(["", "js", " c", "columns", "ODB", "odyssey-db", " a b"]), ...body(), ind + r.pick([run, run + ch, ch.repeat(3), run + " ", run + "\t", " " + run, "    " + run, run + " x"])];
    case 1: return [r.pick(TAB.slice(0, 1).concat(["a|b", "| a | b |", "x | y"])), r.pick(["|---|---|", "--|--", ":-:|:-", "|:-|-:|", "| - |", "-|-"]), ...Array.from({ length: r.int(4) }, () => r.pick(["| 1 | 2 |", "1|2", "x", "", "# h", "- a", "> q"]))];
    case 2: return [r.pick(["> [!note]", "> [!tip]- t", "> [!card-page] [[a]]", ">[!x|i]+"]), ...Array.from({ length: r.int(4) }, () => r.pick(["> a", ">", "> - b", "lazy", "", "> ```", "> x", "> ```"]))];
    case 3: return [r.pick(["$$", "$$ x", "$$x$$", " $$"]), ...Array.from({ length: r.int(3) }, () => r.pick(["x", "a $$", "$$", "", "y"]))];
    case 4: return [r.pick(["Title", "a b", "- item", "> q"]), r.pick(["===", "---", " ---", "=", "- - -"]), r.pick(["", "after"])];
    case 5: return Array.from({ length: 2 + r.int(5) }, (_, d) => " ".repeat(Math.min(8, d * r.int(3))) + r.pick(MARK) + r.pick(["a", "b", "[ ] c", ""])).concat(r.chance(0.5) ? [r.pick(["", "  lazy", "lazy", "   cont", "     deep"])] : []);
    default: return [r.pick(["- a", "1. a", "* a"]), ...Array.from({ length: 1 + r.int(4) }, () => r.pick(["  " + run, "  x", "  " + run + "js", "   " + run, "", "  - b", "lazy", ">"]))];
  }
}

function note(r) {
  const n = 1 + r.int(r.chance(0.1) ? 40 : 14);
  const lines = [];
  if (r.chance(0.06)) lines.push("---", "a: 1", r.chance(0.8) ? "---" : "...");
  for (let i = 0; i < n; i++) {
    if (r.chance(0.3)) lines.push(...chunk(r));
    else lines.push(line(r));
  }
  const eol = r.chance(0.15) ? "\r\n" : "\n";
  return lines.join(eol) + (r.chance(0.1) ? eol : "");
}

test("무작위 노트: 줄 토큰 판(1~40 줄, CRLF 섞음)", () => {
  const r = rng(2026112202);
  for (let i = 0; i < 20000 * X; i++) compare("무작위 노트", note(r));
  finish();
});

test("무작위 중첩 목록·인용·알림·펜스 안 목록(들여쓰기 깊이를 바꿔 가며)", () => {
  const r = rng(2026112203);
  for (let i = 0; i < 6000 * X; i++) {
    const rows = [];
    const n = 3 + r.int(24);
    for (let k = 0; k < n; k++) {
      const ind = " ".repeat(r.int(9));
      const q = r.chance(0.25) ? r.pick(["> ", "> > ", ">"]) : "";
      const body = r.chance(0.12) ? r.pick(FENCE) : r.chance(0.1) ? "" : r.pick(MARK) + r.pick(["a", "b", "[ ] c"]);
      rows.push(q + ind + body);
    }
    compare("중첩", rows.join(r.chance(0.1) ? "\r\n" : "\n"));
  }
  finish();
});

test("이 저장소의 모든 .md 글(실제 글)과 그 앞부분·줄 일부", () => {
  const root = fileURLToPath(new URL("../../../../", import.meta.url));
  const files = [];
  const walk = (d, depth) => {
    for (const name of readdirSync(d)) {
      if (name === "node_modules" || name === ".git" || name === "target" || name === "web" || name === "vendor") continue;
      const p = join(d, name);
      const s = statSync(p);
      if (s.isDirectory()) { if (depth < 5) walk(p, depth + 1); } else if (name.endsWith(".md") && s.size < 400000) files.push(p);
    }
  };
  walk(root, 0);
  assert.ok(files.length > 3, "md 글이 너무 적어요: " + files.length);
  const r = rng(77);
  for (const f of files) {
    const t = readFileSync(f, "utf8");
    compare("저장소 md", t);
    const ls = t.split("\n");
    for (let k = 0; k < 6; k++) compare("저장소 md 일부", ls.slice(r.int(ls.length), r.int(ls.length) + 1 + r.int(60)).join("\n"));
    compare("저장소 md CRLF", t.replace(/\n/g, "\r\n"));
  }
  finish();
});

test("손으로 고른 경계", () => {
  const big = Array.from({ length: 5000 }, (_, i) => (i % 7 === 0 ? `## 제목 ${i}` : i % 11 === 0 ? "- [ ] 할 일 " + i : i % 13 === 0 ? "> [!note] n" + i : "문단 " + i)).join("\n");
  const deep = Array.from({ length: 800 }, (_, d) => " ".repeat(d) + "- x").join("\n");
  const fences = ["```", "```\n```", "```js\nx", "~~~\nx\n~~~~", "```\nx\n``` y", "````\n```\n````", "```\n    ```\n```", "- a\n  ```\n  x\n  ```\n- b", "> ```\n> x\n> ```\n> y", "- a\n   ```\n  x\n```\nb"];
  const cases = ["", "\n", "\r\n", "\r", "   ", "a", "---", "---\n---", "---\n...", "---\na\n", "- ", "-", "1.", "> ", ">", "# ", "#", "$$", "$$\n", "$$\n$$", "$$x$$", "$$x\n$$", "$$$$$$", "|a|\n|-|", "|a|\n|-|\n|b|", "a|b\n-|-\nc|d", big, deep,
    "- a\n\n  b\n\n- c", "- a\n\nb", "- a\nb\n- c", "1. a\n   - b\n2. c", "> a\nb\n\nc", "> - a\nb", "- a\n  > q\nlazy", "text\n---\nmore", "text\n===\n", "- a\n---\n", "* * *\n- a", "﻿# a", "# a \n", "```js \nx\n```", "- a b\n- c", "\ud83d\n```\ud83d\n\ude00```",
    ...fences];
  for (const t of cases) { compare("손 고른", t); compare("손 고른 CRLF", t.replace(/\n/g, "\r\n")); }
  finish();
});

test("전수: 구조 글자로 만든 모든 짧은 글(22 글자 알파벳 길이 4 이하 + 12 글자 알파벳 길이 5 이하, PARITY_X>1 이면 5 이하·6 이하)", () => {
  const WIDE = [" ", "\t", "#", "-", "*", "+", ">", "`", "~", "$", "|", ":", "=", "[", "]", "!", "1", ".", "a", "\n", "\r", "\u2028"];
  const NARROW = [" ", "#", "-", ">", "`", "$", "|", ":", "[", "1", "\n", "\r"];
  let count = 0;
  const batch = [];
  const flush = () => { for (const t of batch) compare("전수 짧은 글", t); batch.length = 0; finish(); };
  const run1 = (A, maxLen) => {
    const go = (cur, len) => {
      batch.push(cur); count++;
      if (batch.length >= 20000) flush();
      if (len === maxLen) return;
      for (const c of A) go(cur + c, len + 1);
    };
    go("", 0);
    flush();
  };
  run1(WIDE, X > 1 ? 5 : 4);
  run1(NARROW, X > 1 ? 6 : 5);
  assert.ok(count > 500000, "전수 글 수 " + count);
});

test("WASM 을 못 올렸을 때(wasm·붙임 JS 없음)도 parseBlocks 가 JS 판과 같은 나무를 돌려준다(편집기가 안 죽게)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "odyssey-blocksfail-"));
  mkdirSync(join(dir, "js", "blocks"), { recursive: true });
  for (const m of ["core.js", "datefmt.js", "blocks/model.js"]) copyFileSync(new URL(web(m)), join(dir, "js", m));
  const url = (m) => pathToFileURL(join(dir, "js", m)).href;
  const [C, M] = await Promise.all([import(url("core.js")), import(url("blocks/model.js"))]);
  assert.ok(C.coreLoadError() instanceof Error, "이 시험은 WASM 이 없는 상태여야 한다");
  const r = rng(99);
  for (let i = 0; i < 300; i++) {
    const t = note(r);
    assert.equal(desc(M.parseBlocks(t)), desc(NEW.parseBlocksJs(t)), JSON.stringify(t).slice(0, 300));
  }
});

test("시험이 센 사례 수를 보고한다", () => {
  let total = 0;
  for (const n of stats.values()) total += n;
  console.log(`비교 ${total}건(Rust 와 JS 판), 어긋남 ${mismatches.length}건 — ` + [...stats].map(([c, n]) => `${c} ${n}`).join(" · "));
  console.log("블록 종류별(JS 판 기준) " + [...kindCount].sort().map(([k, n]) => `${k} ${n}`).join(" · "));
  assert.equal(mismatches.length, 0);
  assert.ok(total >= 26000 * X + 500000, `비교 건수 ${total}`);
});

await run();
