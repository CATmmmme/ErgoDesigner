// R0625 3단계 첫 묶음 결함 찾기 1회차(note-rust-core 1) 지적(A 와 E·F 는 암호 모듈과 함께 걷음) 를 고정하는 시험 — 지적마다 고치기 전에 이 시험이 먼저 실패(red)했다.
// 건마다 이름 앞에 지적 글자를 붙였다. 옛 판 기준은 tests/js/legacy/*.js.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { test, run, web } from "./harness.mjs";

const legacy = (m) => import(new URL(`./legacy/${m}`, import.meta.url).href);
const [ND, NM] = await Promise.all(["diff.js", "merge3.js"].map((m) => import(web(m))));
const [OD, OM] = await Promise.all(["diff.js", "merge3.js"].map(legacy));
const WEB = new URL("../../web/", import.meta.url);

function rng(seed) {
  let a = seed >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p, bytes: (n) => Uint8Array.from({ length: n }, () => int(256)) };
}
const msg = (f) => { try { f(); return null; } catch (e) { return e; } };

// ---------- B. WASM 을 못 올려도 앱이 뜬다 ----------
function copyWeb(withWasm, withGlue = true) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "odyssey-corefail-"));
  fs.mkdirSync(path.join(dir, "js")); fs.mkdirSync(path.join(dir, "core"));
  for (const m of ["core.js", "diff.js", "merge3.js"]) fs.copyFileSync(new URL(`js/${m}`, WEB), path.join(dir, "js", m));
  if (withGlue) fs.copyFileSync(new URL("core/ergo_note_wasm.js", WEB), path.join(dir, "core", "ergo_note_wasm.js"));
  if (withWasm) fs.copyFileSync(new URL("core/ergo_note_wasm_bg.wasm", WEB), path.join(dir, "core", "ergo_note_wasm_bg.wasm"));
  return dir;
}
for (const [label, withWasm, withGlue] of [["wasm 파일이 없을 때", false, true], ["붙임 JS·wasm 둘 다 없을 때", false, false]]) {
  test(`B: ${label} 래퍼 모듈이 그래도 평가되고 글 비교·병합은 한국어 오류로 실패하며 실패 알림 값이 남는다`, async () => {
    const dir = copyWeb(withWasm, withGlue);
    const url = (m) => pathToUrl(path.join(dir, "js", m));
    const [D, M, C] = await Promise.all(["diff.js", "merge3.js", "core.js"].map((m) => import(url(m))));
    const korean = (e) => e instanceof Error && /[가-힣]/.test(e.message);
    assert.ok(korean(msg(() => D.diffLines(["a"], ["b"]))), "diff");
    assert.ok(korean(msg(() => M.merge3("a\n", "b\n", "c\n"))), "merge3");
    assert.equal(typeof C.coreLoadError, "function");
    assert.ok(C.coreLoadError() instanceof Error && /[가-힣]/.test(C.coreLoadError().message), "알림에 쓸 한국어 오류");
  });
}
test("B: 정상일 때 coreLoadError() 는 null", async () => {
  const C = await import(web("core.js"));
  assert.equal(typeof C.coreLoadError, "function");
  assert.equal(C.coreLoadError(), null);
});
test("B: app.js 의 boot 가 실패 값을 보고 toast 로 알린다", () => {
  const src = fs.readFileSync(new URL("js/app.js", WEB), "utf8");
  assert.match(src, /import \{ coreLoadError \} from "\.\/core\.js"/);
  assert.match(src.slice(src.indexOf("async function boot()"), src.indexOf("async function startScreen()")), /coreLoadError\(\)[\s\S]*toast\(/);
});
function pathToUrl(p) { return new URL("file://" + p.split(path.sep).map(encodeURIComponent).join("/")).href; }

// ---------- C. JSON 병합이 JSON.parse 가 읽는 입력을 못 읽어 줄 병합으로 내려가던 문제 ----------
const isJson = (s) => { try { JSON.parse(s); return true; } catch { return false; } };
const deep = (n, leaf = "0") => "[".repeat(n) + leaf + "]".repeat(n);
const C_CASES = [
  ["외톨이 서로게이트 이스케이프", '{"a":"\\ud83d","k":1}', '{"a":"\\ud83d","k":1,"m":2}', '{"a":"\\ud83d","k":1,"t":3}'],
  ["외톨이 낮은 서로게이트·키", '{"\\udc00":1,"z":1}', '{"\\udc00":2,"z":1}', '{"\\udc00":1,"z":9}'],
  ["넘치는 수 1e400", '{"a":1e400,"k":1}', '{"a":1e400,"k":1,"m":2}', '{"a":1e400,"k":1,"t":3}'],
  ["넘치는 수 -1e400·작은 수 1e-400", '{"a":-1e400,"b":1e-400}', '{"a":-1e400,"b":1e-400,"m":2}', '{"a":-1e400,"b":1e-400,"t":3}'],
  ["중첩 150단", `{"d":${deep(150)},"k":1}`, `{"d":${deep(150)},"k":1,"m":2}`, `{"d":${deep(150)},"k":1,"t":3}`],
];
for (const [label, b, m, t] of C_CASES) {
  test(`C: ${label} — 옛 판과 같은 키 단위 병합`, () => {
    for (const resolve of [false, true]) {
      assert.strictEqual(NM.mergeJson(b, m, t, resolve), OM.mergeJson(b, m, t, resolve), `mergeJson resolve=${resolve}`);
      for (const p of ["c.canvas", "x.JSON"]) assert.strictEqual(NM.mergeText(p, b, m, t, resolve), OM.mergeText(p, b, m, t, resolve), `${p} resolve=${resolve}`);
    }
  });
}
test("C: 한쪽이 지운 노드를 되살리거나 JSON 이 아닌 글을 저장하지 않는다(캔버스 3벌 난수 600개, 옛 판과 같은 결과)", () => {
  const r = rng(11);
  const canvas = (nodes) => JSON.stringify({ nodes, edges: [] }, null, "\t") + "\n";
  const mut = (ns) => { const o = ns.map((x) => ({ ...x })); const k = r.int(4); if (k === 0) o.push({ id: "n" + r.int(1e6), x: r.int(100), text: "새" }); else if (k === 1 && o.length > 1) o.splice(1 + r.int(o.length - 1), 1); else if (k === 2) o[r.int(o.length)].x = r.int(1000); else o[r.int(o.length)].text = "고침" + r.int(9); return o; };
  let total = 0;
  for (let i = 0; i < 600; i++) {
    const b = [{ id: "a", x: 0, text: "메모 \ud83d" }, { id: "z", x: 1, text: "큰수", w: 1e400 === Infinity ? 1 : 0 }, ...Array.from({ length: 1 + r.int(4) }, (_, k) => ({ id: "b" + k, x: k, text: "글" + k }))];
    const m = mut(b), t = mut(b);
    const bt = canvas(b), mt = canvas(m), tt = canvas(t);
    if (mt === bt || tt === bt || mt === tt) continue;
    total++;
    for (const resolve of [true, false]) {
      const o = OM.mergeText("c.canvas", bt, mt, tt, resolve), n = NM.mergeText("c.canvas", bt, mt, tt, resolve);
      assert.strictEqual(n, o);
      if (n !== null) assert.ok(isJson(n), "결과가 JSON 이어야 한다");
    }
  }
  assert.ok(total > 300, `사례가 충분해야 한다(${total})`);
});
test("C: 아주 깊은 중첩(5000단)은 줄 병합으로 내려가 JSON 이 아닌 글을 저장하는 대신 충돌(null)로 간다", () => {
  const b = deep(5000, "1"), m = deep(5000, "2"), t = deep(5000, "3");
  assert.ok(isJson(b) && isJson(m) && isJson(t));
  for (const resolve of [false, true]) {
    const n = NM.mergeText("a.json", b, m, t, resolve);
    assert.ok(n === null || isJson(n), `resolve=${resolve} 결과 ${String(n).slice(0, 40)}`);
  }
});
test("C: 중첩 512단까지는 옛 판과 같고(키 단위 병합·되쓰기가 WASM 스택 안에서 돈다) 513단부터는 충돌(null)이다", () => {
  const nest = (n, leaf) => { let t = JSON.stringify(leaf); for (let i = 0; i < n - 1; i++) t = `{"a":${t},"k":${i}}`; return `{"a":${t}}`.replace(/^\{"a":/, "{\"a\":"); };
  const wrap = (n, leaf) => { let t = leaf; for (let i = 0; i < n - 1; i++) t = `{"a":${t}}`; return t; }; // 객체 n 단
  for (const [n, ok] of [[500, true], [511, true], [512, true], [513, false], [600, false]]) {
    const b = wrap(n, '{"x":1}'), m = wrap(n, '{"x":1,"m":2}'), t = wrap(n, '{"x":1,"t":3}');
    for (const resolve of [false, true]) {
      const got = NM.mergeJson(b, m, t, resolve);
      if (ok) assert.strictEqual(got, OM.mergeJson(b, m, t, resolve), `${n}단 resolve=${resolve}`);
      else assert.strictEqual(got, null, `${n}단은 충돌 ${resolve}`);
    }
  }
  void nest;
});
test("C: JSON 문법 경계 — 망가뜨린 글 30000개가 JSON.parse 와 같은 판정(읽힘·안 읽힘)과 같은 되쓰기", () => {
  const r = rng(77);
  const seeds = ['{"a":1,"b":[true,false,null],"c":{"d":"x\\ny"}}', '[1,-2.5e3,0,-0,1E+2,0.5]', '{"k":"\\u00e9\\ud83d\\ude00\\ud800"}', '  [ ]  ', '{}', '"문자열"', '12', '{"a":{"b":{"c":[[],{}]}}}', "[\"tab\\there\"]"];
  const alpha = ['{', '}', '[', ']', ',', ':', '"', '\\', ' ', '\t', '\n', '\r', '-', '+', '.', 'e', 'E', '0', '1', '9', 't', 'f', 'n', 'u', 'x', '\u2028', '\u0001', '\u00a0', '\ufeff', '\\u', '\\ud800', '\\udc00', '\\u00', 'true', 'null', 'é', '😀'];
  let valid = 0, invalid = 0;
  for (let i = 0; i < 30000; i++) {
    let t = r.pick(seeds);
    for (let k = r.int(3); k >= 0; k--) {
      const at = r.int(t.length + 1), op = r.int(3);
      if (op === 0) t = t.slice(0, at) + r.pick(alpha) + t.slice(at);
      else if (op === 1) t = t.slice(0, at) + t.slice(at + 1 + r.int(3));
      else t = t.slice(0, at) + r.pick(alpha) + t.slice(at + 1);
    }
    const o = OM.mergeJson("[0]", t, "[0]"), n = NM.mergeJson("[0]", t, "[0]");
    assert.strictEqual(n, o, `글 ${JSON.stringify(t)}`);
    if (o === undefined) invalid++; else valid++;
  }
  assert.ok(valid > 3000 && invalid > 3000, `읽힘·안 읽힘이 섞여야 한다(${valid}/${invalid})`);
});
test("C: 깊이 한도를 넘어도 WASM 이 죽지 않는다(그 뒤 정상 호출)", () => {
  NM.mergeText("a.json", deep(100000, "1"), deep(100000, "2"), deep(100000, "3"), true);
  assert.equal(NM.mergeText("a.json", '{"a":1}', '{"a":1,"b":2}', '{"a":1,"c":3}'), OM.mergeText("a.json", '{"a":1}', '{"a":1,"b":2}', '{"a":1,"c":3}'));
});

// ---------- I. 외톨이 서로게이트 ----------
test("I: 글에 든 외톨이 서로게이트가 조용히 바뀌거나 버려지지 않는다 — merge3(줄) 사례", () => {
  assert.strictEqual(NM.merge3("a\n", "\uD800\n", "\uDC00\n"), OM.merge3("a\n", "\uD800\n", "\uDC00\n"));
  assert.strictEqual(NM.merge3("a\n", "\uD800\n", "\uDC00\n", true), OM.merge3("a\n", "\uD800\n", "\uDC00\n", true));
  assert.strictEqual(NM.merge3("a\nb\n", "\uD800\nb\n", "a\n\uDC00\n"), OM.merge3("a\nb\n", "\uD800\nb\n", "a\n\uDC00\n"));
});
test("I: 난수 글 800벌(외톨이 서로게이트·U+FFFD·U+FFFE·사설 영역 섞음)이 merge3·mergeText·diff 전부에서 옛 판과 한 글자도 다르지 않다", () => {
  const r = rng(13);
  const BITS = ["a", "b", "줄", "\uD800", "\uDC00", "\uDBFF", "\uDFFF", "\u{1F600}", "\uFFFD", "\uFFFE", "\uFFFF", "\uE000", "\uE800", "\uFFFE\uE800", "😀\uD800", "\uDE00x"];
  const line = () => Array.from({ length: 1 + r.int(3) }, () => r.pick(BITS)).join("");
  const doc = (n) => Array.from({ length: n }, line).join("\n") + (r.chance(0.5) ? "\n" : "");
  const edit = (t) => { const ls = t.split("\n"); for (let i = r.int(3); i >= 0; i--) { const at = r.int(ls.length + 1); if (r.chance(0.4)) ls.splice(at, 1); else if (r.chance(0.5)) ls.splice(at, 0, line()); else ls[at] = line(); } return ls.join("\n"); };
  for (let i = 0; i < 800; i++) {
    const b = doc(r.pick([0, 1, 3, 6])), m = r.chance(0.1) ? b : edit(b), t = r.chance(0.1) ? m : edit(b);
    for (const resolve of [false, true]) {
      assert.strictEqual(NM.merge3(b, m, t, resolve), OM.merge3(b, m, t, resolve), `merge3 ${i}`);
      assert.strictEqual(NM.mergeText("n.md", b, m, t, resolve), OM.mergeText("n.md", b, m, t, resolve), `mergeText ${i}`);
    }
    const al = OD.splitLines(b), bl = OD.splitLines(m);
    assert.deepStrictEqual(ND.diffLines(al, bl), OD.diffLines(al, bl), `diffLines ${i}`);
  }
});
test("I: JSON 병합도 외톨이 서로게이트(날것·이스케이프)·U+FFFE 가 든 글을 옛 판과 같게 다룬다", () => {
  const cases = [
    ['{"a":"x"}', '{"a":"x","b":"\uD800"}', '{"a":"x","c":"\uDC00"}'],
    ['{"a":"\uD800"}', '{"a":"\uD800","b":1}', '{"a":"\\ud800","c":2}'],
    ['{"a":"\\ud800"}', '{"a":"\\ud800\\udc00","b":1}', '{"a":"\\ud800"}'],
    ['{"a":"\\ud83d\\ude00"}', '{"a":"😀","b":1}', '{"a":"\\ud83d\\ude00","c":1}'],
    ['{"a":"\\ufffe\\ue800"}', '{"a":"\uFFFE\uE800","b":1}', '{"a":"\\ufffe\\ue800","c":1}'],
    ['{"a":"\uFFFE"}', '{"a":"\uFFFE","b":"\uD800"}', '{"a":"\uFFFE"}'],
    ['{"\\ud800":1}', '{"\\ud800":2,"\uD800":3}', '{"\\ud800":1,"q":1}'],
  ];
  for (const [b, m, t] of cases) for (const resolve of [false, true]) {
    assert.strictEqual(NM.mergeJson(b, m, t, resolve), OM.mergeJson(b, m, t, resolve), JSON.stringify([b, m, t, resolve]));
    assert.strictEqual(NM.mergeText("a.json", b, m, t, resolve), OM.mergeText("a.json", b, m, t, resolve));
  }
});

// ---------- J. Node 판 ----------
test("J: process.getBuiltinModule 이 없는 Node 에서도 로더가 뜬다", () => {
  const script = `delete process.getBuiltinModule; const { diffLines } = await import(${JSON.stringify(web("diff.js"))}); console.log(JSON.stringify(diffLines(["x"], ["y"])));`;
  const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8", timeout: 20000 });
  assert.equal(r.stdout.trim(), '[{"type":"del","a":0,"b":-1,"line":"x"},{"type":"add","a":-1,"b":0,"line":"y"}]', r.stderr.slice(0, 400));
});

// ================= 2회차(회귀만, A2) =================
// ---------- 2-1. core.js 가 lookbehind 를 쓰면 WebKit 16.3 이하에서 모듈 전체가 구문 오류로 안 읽힌다 ----------
test("2-1: 로더와 래퍼 셋 파일·붙임 JS 에 lookbehind((?<!·(?<=)가 없다(웹뷰 구문 오류로 앱 전체가 죽지 않게)", () => {
  const files = ["core.js", "diff.js", "merge3.js"].map((f) => [`web/js/${f}`, new URL(`js/${f}`, WEB)]);
  files.push(["web/core/ergo_note_wasm.js", new URL("core/ergo_note_wasm.js", WEB)]);
  for (const [name, url] of files) assert.ok(!/\(\?<[!=]/.test(fs.readFileSync(url, "utf8")), `${name} 에 lookbehind`);
  // 원래 있던 다른 파일의 lookbehind 는 이 시험이 건드리지 않는다(보고용 목록만): blocks/calcview.js·livescan.js·diagram-parse.js
});
test("2-1: lookbehind 없는 짝 없는 서로게이트 판정(hasLone)이 옛 정규식과 무작위 글 20000개에서 같은 답을 낸다", async () => {
  const { hasLone } = await import(web("core.js"));
  assert.equal(typeof hasLone, "function");
  const OLD = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/;
  const r = rng(77);
  const parts = ["\uD800", "\uDBFF", "\uDC00", "\uDFFF", "\uD83D", "\uDE00", "😀", "a", "한", "￾", "", "\n", "", "퟿", ""];
  let lone = 0;
  for (let i = 0; i < 20000; i++) {
    let t = ""; for (let k = r.int(8); k > 0; k--) t += r.pick(parts);
    const want = OLD.test(t);
    if (want) lone++;
    assert.equal(hasLone(t), want, JSON.stringify(t));
    assert.equal(hasLone(t), !t.isWellFormed(), "isWellFormed 와도 같다");
  }
  assert.ok(lone > 3000 && lone < 19000, `짝 없는 글 비율이 한쪽으로 쏠림 ${lone}`);
  for (const t of ["", "a", "\uD800", "\uDC00", "𐀀", "\uDC00\uD800", "\uD800𐀀", "𐀀\uDC00"]) assert.equal(hasLone(t), OLD.test(t), JSON.stringify(t));
});
test("2-1: isWellFormed 가 없는 엔진(Safari 16.3 이하 등)에서도 wtfIn 이 옛 판처럼 지켜 준다", () => {
  const script = `delete String.prototype.isWellFormed; const { wtfIn, wtfOut } = await import(${JSON.stringify(web("core.js"))});
    const t = ["a\\uD800b", "\\uDC00", "😀", "\\uFFFE\\uD800", "plain"]; let bad = 0;
    for (const s of t) { const w = wtfIn(s); if (wtfOut(w) !== s) bad++; if (s.includes("\\uD800") || s === "\\uDC00") { if (w === s) bad++; } else if (s !== "\\uFFFE\\uD800" && w !== s) bad++; }
    console.log(bad);`;
  const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8", timeout: 20000 });
  assert.equal(r.stdout.trim(), "0", r.stderr.slice(0, 400));
});

// ---------- 2-㉠. 깊이 상한(512)의 재귀가 wasm 스택 1 MiB 안에서 돈다 ----------
test("2-㉠: 512 단 문서(객체·배열·섞음, 층마다 양쪽이 다른 형제 키·끝에서 충돌)를 병합·되쓰기해도 wasm 이 죽지 않는다", () => {
  const mk = (n, side, mode) => {
    let t = side === "b" ? '{"x":1}' : side === "m" ? '{"x":1,"m":2}' : '{"x":1,"t":3}';
    for (let i = 0; i < n - 1; i++) {
      const sib = side === "b" ? "" : side === "m" ? `,"m${i}":${i}` : `,"t${i}":${i}`;
      t = mode === "arr" ? `[${t},${i}]` : mode === "mix" ? (i % 2 ? `{"a":${t},"k":${i}${sib}}` : `[${t}]`) : `{"a":${t},"k":${i}${sib}}`;
    }
    return t;
  };
  for (const mode of ["obj", "arr", "mix"]) for (const resolve of [false, true]) {
    const b = mk(512, "b", mode), m = mk(512, "m", mode), t = mk(512, "t", mode);
    assert.strictEqual(NM.mergeJson(b, m, t, resolve), OM.mergeJson(b, m, t, resolve), `${mode} resolve=${resolve}`);
  }
});

await run();
