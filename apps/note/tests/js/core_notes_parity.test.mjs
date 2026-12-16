// Rust 핵심(core/src/notes.rs, WASM) ↔ 옛 JS 구현(tests/js/legacy/links.js) 차이 시험 — R0625 3단계 셋째 묶음. Rust 로 옮긴 wordCount(낱말·글자 수) 하나가 대상이다.
// (링크·태그·제목·코드 가림·parseNote 의 Rust 판은 같은 시험을 450만 건 통과했지만 실측에서 느려 JS 에 남겼다 — 커밋 aa4bf36.)
// 같은 입력에 출력(값·모양·키 순서)과 던진 오류의 종류가 다르면 실패다.
// 입력은 고정 씨앗 난수(링크·태그·제목·코드·주석·머리말 조각·한글·이모지·NFC/NFD·짝 없는 서로게이트·CRLF·홀로 있는 CR·탭·공백 종류·구분 글자 ' ’ _ - .) + 손으로 고른 경계 사례.
// PARITY_X=12 처럼 곱수를 주면 난수 사례를 그만큼 늘린다(씨앗도 바뀐다).
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const X = Math.max(1, Number(process.env.PARITY_X) || 1);
const N = await import(web("links.js"));
const O = await import(new URL("./legacy/links.js", import.meta.url).href);

function rng(seed) {
  let a = (seed + (X - 1) * 7919) >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p };
}

function canon(v) {
  switch (typeof v) {
    case "string": return "s" + JSON.stringify(v);
    case "number": return Object.is(v, -0) ? "n-0" : "n" + String(v);
    case "boolean": return "b" + v;
    case "undefined": return "u";
    case "object": {
      if (v === null) return "null";
      if (Array.isArray(v)) return "[" + Array.from(v, canon).join(",") + "]";
      const p = Object.getPrototypeOf(v);
      return (p === null ? "N" : p === Object.prototype ? "O" : "X") + "{" + Object.keys(v).map((k) => JSON.stringify(k) + ":" + canon(v[k])).join(",") + "}";
    }
    default: return typeof v;
  }
}
function outcome(fn) {
  try { return "ok:" + canon(fn()); } catch (e) { return "err:" + canon(e instanceof Error ? [e.constructor.name, e.message] : e); }
}

const stats = new Map();
const okStats = new Map();
const mismatches = [];
let reported = 0;
function compare(cat, input, oldFn, newFn) {
  stats.set(cat, (stats.get(cat) ?? 0) + 1);
  const a = outcome(oldFn), b = outcome(newFn);
  if (a.startsWith("ok:")) okStats.set(cat, (okStats.get(cat) ?? 0) + 1);
  if (a !== b) mismatches.push({ cat, input: JSON.stringify(input), old: a.slice(0, 500), neu: b.slice(0, 500) });
}
function finish() {
  if (process.env.PARITY_DUMP) writeFileSync(process.env.PARITY_DUMP, JSON.stringify(mismatches));
  const fresh = mismatches.slice(reported);
  reported = mismatches.length;
  if (!fresh.length) return;
  const per = new Map();
  for (const m of fresh) { const l = per.get(m.cat) ?? []; if (l.length < 3) l.push(m); per.set(m.cat, l); }
  const show = [...per.values()].flat().slice(0, 12).map((m) => `[${m.cat}] 입력 ${m.input.slice(0, 400)}\n  옛 ${m.old}\n  새 ${m.neu}`).join("\n");
  const cats = [...new Set(fresh.map((m) => m.cat))].map((c) => `${c} ${fresh.filter((m) => m.cat === c).length}`).join(" · ");
  assert.fail(`옛 판과 다른 결과 ${fresh.length}건(${cats}):\n${show}`);
}

function all(text, tag = "") {
  compare("wordCount" + tag, text, () => O.wordCount(text), () => N.wordCount(text));
}

// ---------- 글 조각 ----------
const WORDS = ["a", "b", "key", "tags", "title", "노트", "한글 이름", "x y", "12", "2026", "A", "É", "é", "e\u0301", "ǅ", "😀", "a:b", "it's", "İ", "ß", "Σ", "ǆ", "\ud83d", "\ude00", "\u3000", "\u00a0", "\u2028", "\ufeff", "\ufffe", "한", "가나다", "\u200b", "٣", "Ⅷ", "x_y", "x-y", "x/y", "a.b"];
const PIECES = [
  () => "[[", () => "]]", () => "[", () => "]", () => "(", () => ")", () => "!", () => "|", () => "#", () => "^", () => "\\", () => "`", () => "``", () => "```", () => "~~~", () => "%%", () => "<!--", () => "-->", () => "\"", () => "'", () => "<", () => ">", () => " ", () => "  ", () => "\t", () => "\n", () => "\n", () => "\r\n", () => "\r", () => ":", () => ",", () => ";", () => "%20", () => "%E2%9C%93", () => "%", () => "%zz", () => "%C3", () => "%ED%A0%80", () => "---", () => "...", () => "## ", () => "# ", () => "#### ", () => "####### ", () => "-", () => "_", () => "/", () => "“", () => "‘", () => "’", () => "http://x.y/z", () => "mailto:a@b", () => "./", () => "../", () => ".md", () => "\u00a0", () => "\u3000",
];
function wordOf(r) { return r.pick(WORDS); }
function frag(r) {
  switch (r.int(16)) {
    case 0: return `[[${wordOf(r)}]]`;
    case 1: return `[[${wordOf(r)}#${wordOf(r)}|${wordOf(r)}]]`;
    case 2: return `![[${wordOf(r)}${r.chance(0.3) ? "|" + wordOf(r) : ""}]]`;
    case 3: return `[${wordOf(r)}](${r.pick(["", "./", "../", "a/"])}${wordOf(r)}${r.pick(["", ".md", "#" + wordOf(r), ' "제목"', "%20x", "\\(", "(x)"])})`;
    case 4: return `![${wordOf(r)}](<${wordOf(r)} ${wordOf(r)}.png>)`;
    case 5: return `#${wordOf(r)}${r.pick(["", "/", "/b", "-c", "_d", "1"])}`;
    case 6: return `\`${wordOf(r)}${r.pick(["", " [[x]] ", " #t "])}\``;
    case 7: return "\n```\n[[in code]] #tag\n```\n";
    case 8: return r.pick(["%%", "<!--"]) + " [[hidden]] #hid " + r.pick(["%%", "-->", ""]);
    case 9: return "\n" + "#".repeat(1 + r.int(7)) + r.pick([" ", "  ", "\t", ""]) + wordOf(r) + r.pick(["", " ##", " #", " # x", "  ", "\r", " `c`"]) + "\n";
    case 10: return r.pick(PIECES)();
    case 11: return wordOf(r);
    case 12: return `[[${wordOf(r)}\\|${wordOf(r)}]]`;
    case 13: return `[${wordOf(r)}[${wordOf(r)}]](${wordOf(r)})`;
    case 14: return "(" + r.pick(["#", "x#", "#x"]) + wordOf(r) + ")";
    default: return r.pick(["\n", " ", "\r\n"]);
  }
}
function body(r) { let s = ""; for (let i = 0, n = 1 + r.int(14); i < n; i++) s += frag(r); return s; }
function head(r) {
  const tags = r.pick(["tags: [a, b/c, \"#d\"]", "tags: x, y z", "tags:\n  - one\n  - 두\n", "tag: 한글", "tags: 12", "tags: [1, 2]", "tags:", "tags: [[x]]", "aliases: [al, \"비 교\"]", "alias: single, two", "aliases:\n  - 가\n  - \n", "aliases: 5", "title: t", "tags: [null, \"#\", \"a/\", \"/\", \" \"]", "aliases: [1, true, null]"]);
  const eol = r.pick(["\n", "\n", "\r\n"]);
  return `---${eol}${tags}${eol}${r.chance(0.3) ? "other: " + wordOf(r) + eol : ""}---${eol}`;
}
function noteText(r) {
  let s = "";
  if (r.chance(0.35)) s += head(r);
  if (r.chance(0.04)) s += r.pick(["---\nbad: [\n---\n", "---\na: 1\na: 2\n---\n", "---\n: x\n---\n", "---\nx: 1\n", "---\r\ny: 2\r\n...\r\n"]);
  s += body(r);
  if (r.chance(0.03)) s = "\ufeff" + s;
  if (r.chance(0.03)) s = s.replaceAll("\n", "\r");
  return s;
}
const nfd = (s) => s.normalize("NFD");

// ====================================================================
test("손으로 고른 사례: 낱말·글자 수가 옛 판과 같다", () => {
  const cases = [
    "", "\n", " ", "[[A]]", "[[A|B]]", "[[A#h]]", "[[A#h|B]]", "[[#h]]", "[[|B]]", "[[ A ]]", "![[A]]", "[[A\\|B]]", "[[A]](b)", "[[A]][[B]]", "[[[A]]]", "[[ ]]", "[[]]", "[[a\nb]]", "[[a]", "[a]]", "[[a#b#c|d|e]]",
    "[x](y)", "![x](y)", "[x](y 'z')", "[x](y \"z\")", "[x](<y z>)", "[x](<y\nz>)", "[x](<>)", "[x]()", "[x](  )", "[x](y", "[x](y)z)", "[x](a(b)c)", "[x](a(b c)", "[x](a\\)b)", "[x](a\\ b)", "[x](#)", "[x](#h)", "[x](a#h)", "[x](a%23b#c%26d)", "[x](a%zz)", "[x](a%C3)", "[x](a%ED%A0%80)", "[x](http://a)", "[x](HTTP://a)", "[x](c:\\a)", "[x](a:b)", "[x](1a:b)", "[x](./a.md)", "[x](../a.md#h)", "[a[b]c](d)", "[a[b[c]]](d)", "\\[x](y)", "\\\\[x](y)", "\\\\\\[x](y)", "[x](y)\\", "![[A]](b)", "[x](y)[z](w)", "[x]( y \"t\" )", "[x](y \"t)", "[x](y\"t\")", "[x](y  \"t\"  )", "[x](<a>\"t\")", "[x](<a> \"t\")",
    "#a", "#a #b", "a #b", "(#a)", ",#a", "x#a", "#1", "#1a", "#a1", "#_", "#-", "#/", "#a/", "#a//", "#一", "#한글", "#😀", "# a", "“#a”", "‘#a’", "[#a]", "\u3000#a", "\u00a0#a", "\t#a", "#a-b_c/d", "#٣", "#Ⅷ", "#ǅ", "#é", "#e\u0301", "\"#a", "'#a", ":#a", ";#a", "#a#b", "##a", "#a.b",
    "# T", "#  T", "# T #", "# T ##  ", "# T # x", "#T", "## T", "###### T", "####### T", "   # T", "    # T", "# ", "#  ", "#   ", "# \t", "#\tT", "##  \n", "# T\r\n## U\r\n", "# a\rb", "# a\u2028b", "# `c` #", "# a #b", "#\u3000T", "# T\\#", "# T \\##", "#  #", "# # #", "# ##x",
    "```\n[[a]]\n```\n[[b]]", "```\n[[a]]\n``` x\n[[b]]\n```\n[[c]]", "~~~\n[[a]]\n```\n[[b]]\n~~~\n[[c]]", "````\n```\n[[a]]\n````\n[[b]]", "```", "```\n", "   ```\n[[a]]\n   ```", "    ```\n[[a]]", "```a`b\n[[x]]", "`[[a]]`", "``[[a]]``", "`[[a]] ``", "`a\n\nb [[c]]`", "`a\nb [[c]]`", "` ` [[d]]", "`a` `b` [[c]]", "```js\ncode\n```\n```\n#x\n",
    "%%[[a]]%% [[b]]", "%% [[a]]", "%%a%%b%%c%%", "<!-- [[a]] --> [[b]]", "<!-- [[a]]", "<!--a--><!--b-->[[c]]", "<!-- %% --> %% [[a]] %%",
    "---\ntags: [a]\n---\n[[x]]", "---\ntags: [a]\n---\n#b", "---\ntitle: x\n---\n# H\n", "---\nx: 1\n---", "---\nx: 1", "---\n---\n[[a]]", "---\r\ntags: a\r\n---\r\n[[a]]\r\n", "---\ntags: a\n...\n[[a]]", "\ufeff---\ntags: a\n---\n[[b]]", "---\na: [\n---\n[[z]]", "---\na: 1\na: 2\n---\n[[z]]", "x\n---\ntags: a\n---\n",
    "---\ntags: [x]\n---\n```\n---\n```\n[[a]]", "\r---\ntags: a\n---\n", "---\rtags: a\r---\r[[a]]", "[[a]]\r[[b]]\r\n[[c]]", "a\rb\r\nc\n# H\rx\n# Y",
    "e\u0301 [[e\u0301]] #e\u0301", "😀 [[😀]] #😀 [x](😀)", "\ud83d [[\ud83d]] #\ud83d\n# \ud83d", "\ude00[[a]]\ud83d", "[[\ufffe]] #\ufffe", "[[\ufffe\ue000]]", "x\ufffe\ue000y [[a]]", "한글 [[한글]] #한글 [x](한글.md)",
    "안녕 hello-world it's 3.14 a_b", "a--b a-b", "a.b.c", "a'b’c", "a_ b", "_a", "'", "x\r\ny\nz\r\r\n", "\n\n\n", "٣٣ Ⅷ ǅ", "한글한글 english", "x'", "x-", "x-1", "1.5.2.1",
  ];
  for (const t of cases) {
    all(t);
    all(nfd(t), "(NFD)");
    all("앞 " + t + " 뒤", "(감쌈)");
    all(t.replaceAll("\n", "\r\n"), "(CRLF)");
  }
  finish();
});

test("무작위 노트: wordCount 가 옛 판과 같다", () => {
  const r = rng(2026112101);
  for (let i = 0; i < 9000 * X; i++) all(noteText(r));
  finish();
});

test("무작위 노트: 조각을 마구 이은 글(링크 표지끼리 부딪침)", () => {
  const r = rng(2026112102);
  for (let i = 0; i < 9000 * X; i++) {
    let s = "";
    for (let k = 0, n = 2 + r.int(18); k < n; k++) s += r.chance(0.7) ? r.pick(PIECES)() : frag(r);
    all(s, "(조각)");
  }
  finish();
});

test("아주 긴 글도 옛 판과 같고 시간이 선형이다", () => {
  const big = [
    "[[a]] ".repeat(20000),
    "[x](y) ".repeat(20000),
    "#tag ".repeat(30000),
    "a ".repeat(200000) + "[[b]]",
    "[".repeat(5000) + "x" + "]".repeat(5000) + "(y)",
    "[[" + "a".repeat(300000) + "]]",
    "[x](" + "(".repeat(50000) + ")".repeat(50000) + ")",
    "#" + " ".repeat(100000) + "T" + " ".repeat(100000),
    "# T" + " #".repeat(50000) + "\n",
    "# " + " ".repeat(50000) + "\n",
    "`".repeat(50000) + "a" + "`".repeat(49999),
    "`a`".repeat(30000),
    "```\n" + "[[a]]\n".repeat(20000) + "```\n",
    "%%".repeat(30000),
    "<!--".repeat(20000),
    "한 ".repeat(150000),
    "😀".repeat(100000) + "[[a]]",
    "x\n".repeat(100000) + "# H",
    "# " + "a #".repeat(30000),
    "[a](" + "<".repeat(30000),
    "![".repeat(20000),
  ];
  for (const t of big) {
    const t0 = Date.now();
    compare("긴 글 wordCount", [t.length], () => O.wordCount(t), () => N.wordCount(t));
    assert.ok(Date.now() - t0 < 20000, "너무 오래 걸림");
  }
  finish();
});

test("모든 코드 포인트(U+0000~10FFFF, 짝 없는 서로게이트 포함) 하나씩: 낱말 셈이 옛 판과 같다", () => {
  let bad = 0;
  const check = (cat, t, f) => {
    stats.set(cat, (stats.get(cat) ?? 0) + 1);
    const a = outcome(() => O[f](t)), b = outcome(() => N[f](t));
    if (a !== b) { bad++; if (mismatches.length < 50) mismatches.push({ cat, input: JSON.stringify(t), old: a.slice(0, 300), neu: b.slice(0, 300) }); }
  };
  for (let cp = 0; cp <= 0x10ffff; cp++) {
    const ch = String.fromCodePoint(cp); // 서로게이트 구간은 낱개 단위
    check("전수 낱말", `a${ch}b ${ch}c-${ch}`, "wordCount");
    check("전수 머리말 낱말", `---\na: ${ch}\n---\n${ch}1 ${ch}'${ch}`, "wordCount");
  }
  assert.equal(bad, 0);
});

test("글이 아닌 입력: 던지는 오류는 TypeError 로 같은 종류(글은 다르다 — 알려진 차이)", () => {
  for (const v of [5, null, undefined, {}, []]) {
    for (const f of ["wordCount"]) {
      let a, b;
      try { O[f](v); a = "ok"; } catch (e) { a = e.constructor.name; }
      try { N[f](v); b = "ok"; } catch (e) { b = e.constructor.name; }
      assert.equal(b, a === "ok" ? "ok" : "TypeError", `${f}(${String(v)})`);
    }
  }
});

test("String 객체도 옛 판처럼 센다", () => {
  const t = new String("---\na: 1\n---\na b\nc 가-나");
  assert.deepEqual(N.wordCount(t), O.wordCount(t));
});

test("시험이 센 사례 수를 보고한다", () => {
  let total = 0;
  for (const n of stats.values()) total += n;
  const rows = [...stats].filter(([c]) => !c.includes("(")).map(([c, n]) => `${c} ${n}(값 ${okStats.get(c) ?? 0})`).join(" · ");
  console.log(`비교 ${total}건, 어긋남 ${mismatches.length}건 — ${rows}`);
  assert.equal(mismatches.length, 0);
  assert.ok(total >= 12000 * X, `비교 건수 ${total}`);
});

await run();
