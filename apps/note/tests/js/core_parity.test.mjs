// Rust 핵심(core/, WASM) ↔ 옛 JS 구현(tests/js/legacy/) 차이 시험 — R0625 3단계 첫 묶음(scrypt·diff·merge3).
// 같은 입력에 출력이 한 글자라도 다르면 실패다(기존 문서의 병합 결과가 바뀌면 안 된다). 입력은 고정 씨앗의 난수 + 손으로 고른 경계 사례.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// PARITY_X=20 처럼 곱수를 주면 난수 사례를 그만큼 늘려 돌린다(씨앗도 바뀐다) — 평소 시험은 1
const X = Math.max(1, Number(process.env.PARITY_X) || 1);
const legacy = (m) => import(new URL(`./legacy/${m}`, import.meta.url).href);
const [NS, ND, NM] = await Promise.all(["scrypt.js", "diff.js", "merge3.js"].map((m) => import(web(m))));
const [OS, OD, OM] = await Promise.all(["scrypt.js", "diff.js", "merge3.js"].map(legacy));

// ---------- 난수(고정 씨앗) ----------
function rng(seed) {
  let a = (seed + (X - 1) * 7919) >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p, bytes: (n) => Uint8Array.from({ length: n }, () => int(256)) };
}

const WORDS = ["", "하나", "둘", "셋", "# 제목", "- 항목", "  들여쓴 줄", "한글 가나다라", "emoji 😀 줄", "same", "same", "same", "탭\t줄", "x = 1", "---", "[[링크]]", "결론", "a", "b", "c"];
function doc(r, lines, { crlf = false, finalNewline = true } = {}) {
  const eol = crlf ? "\r\n" : "\n";
  const out = Array.from({ length: lines }, () => r.pick(WORDS) + (r.chance(0.02) ? "\r" : "")).join(eol);
  return out + (finalNewline && lines ? eol : "");
}
function edit(r, text, n) {
  const ls = text.split(/(?<=\n)/);
  for (let i = 0; i < n; i++) {
    const at = r.int(ls.length + 1), kind = r.int(4);
    if (kind === 0) ls.splice(at, 1);
    else if (kind === 1) ls.splice(at, 0, r.pick(WORDS) + "\n");
    else if (kind === 2) ls.splice(at, 1, "바뀜" + r.int(5) + "\n");
    else ls.splice(at, 0, ...ls.slice(r.int(ls.length + 1), r.int(ls.length + 1) + 3));
  }
  return ls.join("");
}
const stringify = (x) => JSON.stringify(x);

// ---------- 값 하나씩 견주는 도우미 ----------
function same(label, a, b) {
  assert.deepStrictEqual(a, b, label);
  assert.equal(stringify(a), stringify(b), label + " (키 순서)");
}

// ---------- scrypt·해시 ----------
test("SHA-256·HMAC·PBKDF2: 길이 0~300·블록 경계·긴 키 난수 200개가 옛 판과 같다", () => {
  const r = rng(1);
  for (let i = 0; i < 200 * X; i++) {
    const msg = r.bytes(r.pick([0, 1, 55, 56, 63, 64, 65, 119, 120, 128, r.int(300)]));
    const key = r.bytes(r.pick([0, 1, 32, 63, 64, 65, 100, r.int(200)]));
    assert.deepEqual(NS.sha256(msg), OS.sha256(msg), `sha256 ${msg.length}`);
    assert.deepEqual(NS.hmacSha256(key, msg), OS.hmacSha256(key, msg), `hmac ${key.length}/${msg.length}`);
    const it = 1 + r.int(5), dk = 1 + r.int(100);
    assert.deepEqual(NS.pbkdf2Sha256(key, msg, it, dk), OS.pbkdf2Sha256(key, msg, it, dk), `pbkdf2 ${it}/${dk}`);
  }
});

test("scrypt: RFC 7914 벡터 + 난수 인자(빈 암호·빈 소금·r·p 여럿) 60개가 옛 판과 바이트까지 같다", async () => {
  const r = rng(2);
  const e = new TextEncoder();
  assert.equal(NS.toHex(await NS.scrypt(e.encode("pleaseletmein"), e.encode("SodiumChloride"), 16384, 8, 1, 64)),
    "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2d5432955613f0fcf62d49705242a9af9e61e85dc0d651e40dfcf017b45575887");
  for (let i = 0; i < 60 * X; i++) {
    const N = 2 ** (1 + r.int(9)), rr = 1 + r.int(8), p = 1 + r.int(3), dk = r.pick([1, 16, 32, 64, 65, 100]);
    if (rr < 4 && N >= 2 ** (16 * rr)) continue;
    const pw = r.bytes(r.pick([0, 1, 7, 40, 100])), salt = r.bytes(r.pick([0, 1, 16, 33]));
    assert.deepEqual(await NS.scrypt(pw, salt, N, rr, p, dk), await OS.scrypt(pw, salt, N, rr, p, dk), `N=${N} r=${rr} p=${p} dk=${dk}`);
  }
});

test("scrypt: 볼트 기본 인자(N=32768·r=8·p=1)와 한글 암호가 옛 판과 같다", async () => {
  const pw = new TextEncoder().encode("올바른 암호 1234".normalize("NFKC")), salt = Uint8Array.from({ length: 16 }, (_, i) => i * 7);
  assert.deepEqual(await NS.scrypt(pw, salt, 32768, 8, 1, 64), await OS.scrypt(pw, salt, 32768, 8, 1, 64));
});

test("scrypt: 틀린 인자는 옛 판처럼 거절(같은 인자 목록 · 메시지 글도 같다)", async () => {
  const one = Uint8Array.of(1);
  const bad = [[16, 1, 0, 16], [16, 0, 1, 16], [16, 1, -1, 16], [16, 1, 1.5, 16], [16, 1, 1, 0], [2.5, 1, 1, 16], [16, 1, 1, NaN], [15, 1, 1, 16], [1, 1, 1, 16], [0, 1, 1, 16], [-16, 1, 1, 16], [65536, 1, 1, 64], [16, 2 ** 30, 1, 16], [16, Infinity, 1, 16], [16, 1, 1, 2 ** 53]];
  for (const a of bad) {
    const [o, n] = await Promise.all([OS.scrypt(one, one, ...a).then(() => null, (e) => e.message), NS.scrypt(one, one, ...a).then(() => null, (e) => e.message)]);
    assert.ok(o !== null && n !== null, `${a} 둘 다 거절해야 한다(옛 ${o} / 새 ${n})`);
    assert.equal(n, o, `${a}`);
  }
});

test("scrypt: onProgress 는 끝에 1 로 불린다", async () => {
  const seen = [];
  await NS.scrypt(Uint8Array.of(1), Uint8Array.of(2), 16, 1, 1, 16, (f) => seen.push(f));
  assert.equal(seen.at(-1), 1);
});

// ---------- diff ----------
function diffCase(a, b, label) {
  const al = OD.splitLines(a), bl = OD.splitLines(b);
  same(label + " diffLines", ND.diffLines(al, bl), OD.diffLines(al, bl));
}

test("diff: 난수 문서 쌍 400개(CRLF·끝 개행 없음·빈 글·한글)가 옛 판과 같다", () => {
  const r = rng(4);
  for (let i = 0; i < 400 * X; i++) {
    const opts = { crlf: r.chance(0.3), finalNewline: r.chance(0.7) };
    const a = doc(r, r.pick([0, 1, 2, 5, 20, 80]), opts);
    const b = r.chance(0.1) ? doc(r, r.int(40), opts) : edit(r, a, 1 + r.int(8));
    diffCase(a, b, `쌍 ${i}`);
  }
});

test("diff: 경계 사례(빈↔빈·빈↔글·같은 글·\\r 섞임·바뀐 줄 2000 초과 통째 바꿈)", () => {
  for (const [a, b] of [["", ""], ["", "a"], ["a", ""], ["a\n", "a\n"], ["a\r\nb\r\n", "a\nb\n"], ["a", "a\n"], ["\n", ""], ["\n\n\n", "\n"]]) diffCase(a, b, JSON.stringify([a, b]));
  const A = Array.from({ length: 2300 }, (_, i) => `a${i}`).join("\n"), B = Array.from({ length: 2300 }, (_, i) => `b${i}`).join("\n");
  diffCase(A, B, "통째 바꿈");
  diffCase(A + "\n공통", "앞\n" + A.replace("a5\n", "a5x\n"), "큰 글 일부");
});

test("diff: 1 MB 글(수정 20곳)이 옛 판과 같다", () => {
  const r = rng(5);
  const a = Array.from({ length: 30000 }, (_, i) => `줄 ${i} ` + r.pick(WORDS)).join("\n");
  diffCase(a, edit(r, a.replace(/\n/g, "\n"), 20), "1MB");
});

// ---------- merge3.js ----------
test("merge3(줄): 난수 3벌 1500개 · resolve 둘 다가 옛 판과 같다(null·CRLF·끝 개행 없음)", () => {
  const r = rng(7);
  let conflicts = 0;
  for (let i = 0; i < 1500 * X; i++) {
    const opts = { crlf: r.chance(0.3), finalNewline: r.chance(0.6) };
    const base = doc(r, r.pick([0, 1, 2, 3, 8, 30, 100]), opts);
    const mine = r.chance(0.1) ? base : edit(r, base, r.int(6)), theirs = r.chance(0.1) ? mine : edit(r, base, r.int(6));
    for (const resolve of [false, true]) {
      const o = OM.merge3(base, mine, theirs, resolve), n = NM.merge3(base, mine, theirs, resolve);
      assert.strictEqual(n, o, `줄 병합 ${i} resolve=${resolve}`);
      if (o === null) conflicts++;
    }
    assert.strictEqual(NM.mergeText("a.md", base, mine, theirs), OM.mergeText("a.md", base, mine, theirs));
  }
  assert.ok(conflicts > 50, `충돌 사례가 충분히 섞여야 한다(${conflicts})`);
});

test("merge3(줄): 표가 너무 커서(4,000,000 칸 초과) 겹침으로 보는 경계도 같다", () => {
  const a = Array.from({ length: 2300 }, (_, i) => `a${i}\n`).join(""), b = Array.from({ length: 2300 }, (_, i) => `b${i}\n`).join(""), c = Array.from({ length: 2300 }, (_, i) => `c${i}\n`).join("");
  for (const resolve of [false, true]) assert.strictEqual(NM.merge3(a, b, c, resolve), OM.merge3(a, b, c, resolve));
});

// ---------- JSON 병합 ----------
function rndNumber(r) {
  return r.pick([() => r.int(2000) - 1000, () => 0, () => -0, () => r.next() * 10 ** (r.int(30) - 10), () => 2 ** 53 + r.int(10), () => 1e21, () => 1e-7, () => 123456789012345680000, () => 0.1 + 0.2, () => -(2 ** r.int(60)), () => { const f = new Float64Array(new BigUint64Array([BigInt(r.int(2 ** 30)) << 32n | BigInt(r.int(2 ** 30))]).buffer)[0]; return Number.isFinite(f) ? f : 1; }])();
}
const KEYS = ["id", "x", "y", "width", "text", "color", "1", "2", "10", "01", "b", "a", "__proto__", "toString", "한글", "k\"q", "", "4294967295", "4294967294"];
function rndJson(r, depth = 0) {
  const t = r.int(depth > 3 ? 5 : 8);
  if (t === 0) return rndNumber(r);
  if (t === 1) return r.pick(["", "글", "a\"b\\c", "탭\t줄\n", "\u0001\u001f", "😀", " ", "/slash", "x".repeat(20)]);
  if (t === 2) return r.chance(0.5);
  if (t === 3) return null;
  if (t === 4) return r.int(100);
  if (t === 5 || t === 6) {
    const o = {};
    for (let i = r.int(5); i > 0; i--) Object.defineProperty(o, r.pick(KEYS), { value: rndJson(r, depth + 1), enumerable: true, configurable: true, writable: true });
    return o;
  }
  if (r.chance(0.5)) return Array.from({ length: r.int(5) }, () => rndJson(r, depth + 1));
  return Array.from({ length: r.int(6) }, (_, i) => ({ id: "n" + r.int(8), x: rndNumber(r), t: r.pick(["a", "b"]) })).filter((x, i, xs) => xs.findIndex((y) => y.id === x.id) === i);
}
function mutate(r, v, depth = 0) {
  if (v === null || typeof v !== "object") return r.chance(0.3) ? rndJson(r, 3) : v;
  if (Array.isArray(v)) {
    const out = v.map((x) => (r.chance(0.3) ? mutate(r, x, depth + 1) : x));
    if (r.chance(0.3)) out.splice(r.int(out.length + 1), 0, { id: "n" + r.int(12), x: r.int(9), t: "new" });
    if (r.chance(0.2) && out.length) out.splice(r.int(out.length), 1);
    return out;
  }
  const out = {};
  const put = (k, x) => Object.defineProperty(out, k, { value: x, enumerable: true, configurable: true, writable: true });
  for (const [k, x] of Object.entries(v)) { if (r.chance(0.12)) continue; put(k, r.chance(0.3) ? mutate(r, x, depth + 1) : x); }
  if (r.chance(0.3)) put(r.pick(KEYS), rndJson(r, 2));
  return out;
}
function fmt(r, v) {
  const indent = r.pick(["", "  ", "    ", "\t", " ".repeat(12), "\t\t"]);
  return JSON.stringify(v, null, indent) + (r.chance(0.5) ? "\n" : "");
}

test("mergeJson·mergeText(.canvas/.json): 난수 JSON 3벌 3000개 · resolve 둘 다가 옛 판과 같다(숫자 글꼴·키 순서·들여쓰기)", () => {
  const r = rng(8);
  let merged = 0, conflict = 0, notJson = 0;
  for (let i = 0; i < 3000 * X; i++) {
    const b = rndJson(r);
    const bt = fmt(r, b), mt = fmt(r, r.chance(0.15) ? b : mutate(r, b)), tt = fmt(r, r.chance(0.15) ? b : mutate(r, b));
    for (const resolve of [false, true]) {
      const o = OM.mergeJson(bt, mt, tt, resolve), n = NM.mergeJson(bt, mt, tt, resolve);
      assert.strictEqual(n, o, `json ${i} resolve=${resolve}\nbase ${bt}\nmine ${mt}\ntheirs ${tt}`);
      if (typeof o === "string") merged++; else if (o === null) conflict++; else notJson++;
      for (const path of ["a.canvas", "설정/B.JSON", "n.md"]) assert.strictEqual(NM.mergeText(path, bt, mt, tt, resolve), OM.mergeText(path, bt, mt, tt, resolve), `${path} ${i}`);
    }
  }
  assert.ok(merged > 500 && conflict > 100, `합침·겹침 사례가 섞여야 한다(${merged}/${conflict}/${notJson})`);
});

test("JSON 숫자 글꼴: 난수 이중정밀수 30만 개를 읽었다 쓴 글이 JS 의 JSON.stringify 와 같다(짧은 표기·지수·한가운데 동률 포함)", () => {
  const r = rng(10);
  const f64 = new Float64Array(1), u64 = new BigUint64Array(f64.buffer);
  const one = () => {
    const k = r.int(6);
    if (k === 0) { u64[0] = (BigInt(r.int(2 ** 30)) << 34n) ^ (BigInt(r.int(2 ** 30)) << 4n) ^ BigInt(r.int(16)); return Number.isFinite(f64[0]) ? f64[0] : 1; }
    if (k === 1) return (r.int(2 ** 30) * 4 + r.int(4)) / 4 + 2 ** (48 + r.int(6)); // 2^48~2^53 쪽의 .25 .5 .75 (한가운데 동률이 생기는 곳)
    if (k === 2) return (r.next() - 0.5) * 10 ** (r.int(40) - 15);
    if (k === 3) return r.int(1e9) * 10 ** r.int(25);
    if (k === 4) return r.int(1000) / 10 ** (1 + r.int(8));
    return 2 ** (r.int(2000) - 1000);
  };
  for (let i = 0; i < 300 * X; i++) {
    const xs = Array.from({ length: 1000 }, one).filter(Number.isFinite);
    const text = JSON.stringify(xs);
    assert.strictEqual(NM.mergeJson("[]", text, text), text, `배치 ${i}`);
  }
});

test("mergeJson: JSON 아닌 입력·섞인 입력·깊은 중첩·큰 수·서로게이트 낱개는 옛 판과 같게", () => {
  const cases = [["", "{}", "{}"], ["{}", "x", "{}"], ["{}", "{}", "{"], ["[]", "[]", "[]"], ["null", "1", "2"], ["1", "1", "1"], ['{"a":1}', '{"a":1,"b":2}', '{"a":1,"c":3}'], ['{"a":01}', "{}", "{}"], ['{"n":12345678901234567890}', '{"n":12345678901234567891,"x":1}', '{"n":12345678901234567890,"y":2}'], ["{}", '{"a":1e999}', "{}"], ['{"a":"\\ud800"}', '{"a":"\\ud800","b":1}', '{"a":"\\ud800"}'], [" \n{} ", "{\n \t\"a\": 1\n}", "{}"], ['{"a":[1,2]}', '{"a":[1,2,3]}', '{"a":[0,1,2]}']];
  for (const [b, m, t] of cases) for (const resolve of [false, true]) {
    const o = OM.mergeJson(b, m, t, resolve), n = NM.mergeJson(b, m, t, resolve);
    assert.strictEqual(n, o, `${JSON.stringify([b, m, t, resolve])}`);
  }
});

test("mergeText: serde_json 이 못 읽던 JSON(서로게이트 낱개·1e999·중첩 200단)도 옛 판과 같은 키 단위 병합이다(결함 찾기 C — 세부는 core_review.test.mjs)", () => {
  const deep = "[".repeat(200) + "]".repeat(200);
  for (const [b, m, t] of [['{"a":"\\ud800"}', '{"a":"\\ud800","b":1}', '{"a":"\\ud800"}'], ['{"a":1e999}', '{"a":1e999,"b":1}', '{"a":1e999}'], [deep, deep, deep]]) {
    for (const resolve of [false, true]) {
      assert.strictEqual(NM.mergeJson(b, m, t, resolve), OM.mergeJson(b, m, t, resolve));
      assert.strictEqual(NM.mergeText("a.json", b, m, t, resolve), OM.mergeText("a.json", b, m, t, resolve));
    }
  }
});

test("merge3: 큰 글(1 MB, 흩어진 수정 30곳씩)이 옛 판과 같다", () => {
  const r = rng(9);
  const base = Array.from({ length: 30000 }, (_, i) => `줄 ${i} ` + r.pick(WORDS) + "\n").join("");
  const mine = edit(r, base, 30), theirs = edit(r, base, 30);
  for (const resolve of [false, true]) assert.strictEqual(NM.merge3(base, mine, theirs, resolve), OM.merge3(base, mine, theirs, resolve));
});

await run();
