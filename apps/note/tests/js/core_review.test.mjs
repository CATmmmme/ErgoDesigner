// R0625 3단계 첫 묶음 결함 찾기 1회차(note-rust-core 1) 지적 A~K 를 고정하는 시험 — 지적마다 고치기 전에 이 시험이 먼저 실패(red)했다.
// 건마다 이름 앞에 지적 글자를 붙였다. 옛 판 기준은 tests/js/legacy/*.js.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { test, run, web } from "./harness.mjs";

const legacy = (m) => import(new URL(`./legacy/${m}`, import.meta.url).href);
const [NS, ND, NM] = await Promise.all(["scrypt.js", "diff.js", "merge3.js"].map((m) => import(web(m))));
const [OS, OD, OM] = await Promise.all(["scrypt.js", "diff.js", "merge3.js"].map(legacy));
const glue = await import(new URL("../../web/core/ergo_note_wasm.js", import.meta.url).href);
const WEB = new URL("../../web/", import.meta.url);
const enc = new TextEncoder();

function rng(seed) {
  let a = seed >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p, bytes: (n) => Uint8Array.from({ length: n }, () => int(256)) };
}
const find = (hay, needle) => {
  const out = [];
  outer: for (let i = hay.indexOf(needle[0]); i >= 0 && i + needle.length <= hay.length; i = hay.indexOf(needle[0], i + 1)) {
    for (let k = 1; k < needle.length; k++) if (hay[i + k] !== needle[k]) continue outer;
    out.push(i);
  }
  return out;
};
const call = (f) => { try { return { v: f() }; } catch (e) { return { err: `${e?.constructor?.name}` }; } };
const msg = (f) => { try { f(); return null; } catch (e) { return e; } };

// ---------- A. 도출 키·scrypt 중간값이 WASM 메모리에 남지 않는다 ----------
test("A: scrypt 가 끝난 뒤 WASM 메모리 전체에 도출 키(통째·반쪽)·scrypt 첫 블록·암호 글이 0곳", async () => {
  const wasm = await glue.default(); // 이미 올라가 있으면 같은 인스턴스의 내보내기
  const r = rng(31);
  const pw = enc.encode("가장-비밀스런-볼트-암호-Zq9!x".normalize("NFKC")), salt = r.bytes(16);
  const first = OS.pbkdf2Sha256(pw, salt, 1, 128 * 8); // scrypt 첫 블록 B(= PBKDF2(암호, 소금, 1)) — 옛 JS 로 만든다
  const key = await NS.scrypt(pw, salt, 32768, 8, 1, 64);
  const copy = key.slice();
  key.fill(0); // 호출처(vaultcrypto.deriveKeys)가 하는 그대로
  const mem = new Uint8Array(wasm.memory.buffer);
  const hits = {
    "암호 글": find(mem, pw).length,
    "도출 키 통째": find(mem, copy).length,
    "AES 키(앞 32)": find(mem, copy.subarray(0, 32)).length,
    "HMAC 키(뒤 32)": find(mem, copy.subarray(32)).length,
    "첫 블록 앞 64": find(mem, first.subarray(0, 64)).length,
    "첫 블록 뒤 64": find(mem, first.subarray(first.length - 64)).length,
    "암호 XOR 0x36(HMAC 안쪽 패드)": find(mem, pw.map((b) => b ^ 0x36)).length,
    "암호 XOR 0x5c(HMAC 바깥 패드)": find(mem, pw.map((b) => b ^ 0x5c)).length,
  };
  assert.deepEqual(Object.values(hits).filter(Boolean), [], `남은 곳: ${JSON.stringify(hits)}`);
});

test("A: 다른 호출을 부르고 두 번째 scrypt 를 한 뒤에도 첫 키·암호가 남지 않는다", async () => {
  const wasm = await glue.default();
  const r = rng(32);
  const pw = enc.encode("두번째-시험-암호-Qw3#v"), salt = r.bytes(16);
  const key = await NS.scrypt(pw, salt, 4096, 8, 1, 64);
  const copy = key.slice(); key.fill(0);
  for (let i = 0; i < 20; i++) { NM.merge3("a\nb\nc\n", "a\nB\nc\n", "a\nb\nC\n" + i); ND.diffLines(["x"], ["y"]); NS.sha256(r.bytes(100)); }
  (await NS.scrypt(enc.encode("둘째"), r.bytes(16), 4096, 8, 1, 64)).fill(0);
  const mem = new Uint8Array(wasm.memory.buffer);
  assert.deepEqual([find(mem, pw).length, find(mem, copy).length, find(mem, copy.subarray(0, 32)).length, find(mem, copy.subarray(32)).length], [0, 0, 0, 0]);
});

// ---------- B. WASM 을 못 올려도 앱이 뜬다 ----------
function copyWeb(withWasm, withGlue = true) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "odyssey-corefail-"));
  fs.mkdirSync(path.join(dir, "js")); fs.mkdirSync(path.join(dir, "core"));
  for (const m of ["core.js", "scrypt.js", "diff.js", "merge3.js"]) fs.copyFileSync(new URL(`js/${m}`, WEB), path.join(dir, "js", m));
  if (withGlue) fs.copyFileSync(new URL("core/ergo_note_wasm.js", WEB), path.join(dir, "core", "ergo_note_wasm.js"));
  if (withWasm) fs.copyFileSync(new URL("core/ergo_note_wasm_bg.wasm", WEB), path.join(dir, "core", "ergo_note_wasm_bg.wasm"));
  return dir;
}
for (const [label, withWasm, withGlue] of [["wasm 파일이 없을 때", false, true], ["붙임 JS·wasm 둘 다 없을 때", false, false]]) {
  test(`B: ${label} 래퍼 모듈이 그래도 평가되고 셋은 한국어 오류로 실패하며 실패 알림 값이 남는다`, async () => {
    const dir = copyWeb(withWasm, withGlue);
    const url = (m) => pathToUrl(path.join(dir, "js", m));
    const [S, D, M, C] = await Promise.all(["scrypt.js", "diff.js", "merge3.js", "core.js"].map((m) => import(url(m))));
    const korean = (e) => e instanceof Error && /[가-힣]/.test(e.message);
    assert.ok(korean(msg(() => S.sha256(new Uint8Array(1)))), "scrypt 계열");
    assert.ok(korean(await S.scrypt(new Uint8Array(1), new Uint8Array(1), 16, 1, 1, 16).then(() => null, (e) => e)), "scrypt");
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

// ---------- E. scrypt 인자 상한 ----------
test("E: 볼트 머리가 조작한 큰 인자(N=2^20·p 크게·r 크게)는 계산하지 않고 한국어 오류, 메모리도 안 불어난다(인자마다 5초 안)", () => {
  const script = (N, r, p) => `import { scrypt } from ${JSON.stringify(web("scrypt.js"))};
const glue = await import(${JSON.stringify(new URL("../../web/core/ergo_note_wasm.js", import.meta.url).href)});
const wasm = await glue.default(); const before = wasm.memory.buffer.byteLength;
const e = await scrypt(Uint8Array.of(1), Uint8Array.of(1), ${N}, ${r}, ${p}, 64).then(() => null, (x) => x);
console.log(JSON.stringify({ msg: e && e.message, grown: wasm.memory.buffer.byteLength - before }));`;
  for (const [N, r, p] of [[2 ** 20, 8, 1], [2 ** 24, 8, 1], [2 ** 15, 8, 4096], [2 ** 10, 8, 2 ** 20], [2, 2 ** 20, 8]]) {
    const res = spawnSync(process.execPath, ["--input-type=module", "-e", script(N, r, p)], { encoding: "utf8", timeout: 5000 });
    assert.equal(res.status, 0, `N=${N} r=${r} p=${p}: 5초 안에 거절하지 못했다(${res.error?.message ?? res.stderr.slice(0, 200)})`);
    const out = JSON.parse(res.stdout.trim());
    assert.ok(out.msg && /[가-힣]/.test(out.msg), `N=${N} r=${r} p=${p} 거절 글 ${out.msg}`);
    assert.ok(out.grown < 64 * 2 ** 20, `N=${N} r=${r} p=${p} 메모리 증가 ${out.grown / 2 ** 20} MiB`);
  }
});
test("E: 앱이 만드는 N=32768·r=8·p=1 과 그보다 센 N=131072 는 읽힌다(옛 판과 같은 값)", async () => {
  const pw = enc.encode("pw"), salt = Uint8Array.from({ length: 16 }, (_, i) => i);
  assert.deepEqual(await NS.scrypt(pw, salt, 32768, 8, 1, 64), await OS.scrypt(pw, salt, 32768, 8, 1, 64));
  assert.equal((await NS.scrypt(pw, salt, 131072, 8, 1, 32)).length, 32);
});

// ---------- F. u32 접힘 ----------
test("F: dkLen 이 2^32 를 넘으면 접히거나 죽지 않고 거절한다", async () => {
  const one = Uint8Array.of(1);
  for (const dk of [2 ** 32, 2 ** 32 + 64, 2 ** 33 + 16, 2 ** 37 - 25]) {
    const e = await NS.scrypt(one, one, 16, 1, 1, dk).then((v) => `통과 ${v.length}바이트`, (x) => x);
    assert.ok(e instanceof Error, `dkLen=${dk}: ${e}`);
  }
  assert.ok(msg(() => NS.pbkdf2Sha256(one, one, 1, 2 ** 32 + 64)) instanceof RangeError);
  assert.ok(msg(() => NS.pbkdf2Sha256(one, one, 1, -1)) instanceof RangeError);
  assert.ok(msg(() => NS.pbkdf2Sha256(one, one, 1, 2 ** 37 - 25)) instanceof RangeError);
});
test("F: pbkdf2 반복 횟수가 -1·2^32 이상이어도 끝나지 않거나 접히지 않는다(5초 안에 끝나고 RangeError 또는 옛 판과 같은 값)", () => {
  const script = `import { pbkdf2Sha256, toHex } from ${JSON.stringify(web("scrypt.js"))};
const one = Uint8Array.of(1); const out = [];
for (const it of [-1, 0, 1.9, 2 ** 32, 2 ** 32 + 1, NaN]) { try { out.push(toHex(pbkdf2Sha256(one, one, it, 8))); } catch (e) { out.push(e.constructor.name); } }
console.log(JSON.stringify(out));`;
  const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8", timeout: 5000 });
  assert.equal(r.status, 0, `끝나지 않았거나 실패: ${r.error?.message ?? r.stderr}`);
  const got = JSON.parse(r.stdout.trim());
  const want = [-1, 0, 1.9, NaN].map((it) => OS.toHex(OS.pbkdf2Sha256(Uint8Array.of(1), Uint8Array.of(1), it, 8)));
  assert.deepEqual([got[0], got[1], got[2], got[5]], [want[0], want[1], want[2], want[3]], "옛 판이 값을 내는 입력은 같은 값(반복 ≤1 은 1회)");
  assert.deepEqual([got[3], got[4]], ["RangeError", "RangeError"]);
});
test("F: scrypt/pbkdf2 의 정상 인자·옛 판이 받던 꼴(실수 dkLen 1.5)은 그대로", () => {
  const one = Uint8Array.of(1);
  assert.deepEqual(NS.pbkdf2Sha256(one, one, 2, 33), OS.pbkdf2Sha256(one, one, 2, 33));
  assert.deepEqual(NS.pbkdf2Sha256(one, one, 1, 1.5), OS.pbkdf2Sha256(one, one, 1, 1.5));
  assert.deepEqual(NS.pbkdf2Sha256(one, one, 1, 0), OS.pbkdf2Sha256(one, one, 1, 0));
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
  const script = `delete process.getBuiltinModule; const { sha256, toHex } = await import(${JSON.stringify(web("scrypt.js"))}); console.log(toHex(sha256(new Uint8Array([97,98,99]))));`;
  const r = spawnSync(process.execPath, ["--input-type=module", "-e", script], { encoding: "utf8", timeout: 20000 });
  assert.equal(r.stdout.trim(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", r.stderr.slice(0, 400));
});

// ================= 2회차(회귀만, A2) =================
// ---------- 2-1. core.js 가 lookbehind 를 쓰면 WebKit 16.3 이하에서 모듈 전체가 구문 오류로 안 읽힌다 ----------
test("2-1: 로더와 래퍼 넷 파일·붙임 JS 에 lookbehind((?<!·(?<=)가 없다(웹뷰 구문 오류로 앱 전체가 죽지 않게)", () => {
  const files = ["core.js", "scrypt.js", "diff.js", "merge3.js"].map((f) => [`web/js/${f}`, new URL(`js/${f}`, WEB)]);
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
