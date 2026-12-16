// 학술팀 33회 A 지적 2~7 재현: 종류 동시 저장, 저장 중 다음 변경, 키·값 YAML 코어 스키마 인용, 안전 정수, 쉼표 묶음
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { dom, byTag } from "./db/dom.mjs";

globalThis.document = dom().document;
document.addEventListener = () => {};
const H = await import(web("props/host.js"));
const { valueEditor } = await import(web("props/editors.js"));
const Y = await import(web("props/propyaml.js"));
const T = await import(web("props/proptypes.js"));
const F = await import(web("db/frontmatter.js"));

test("A2: 종류 두 개를 동시에 저장해도 둘 다 남는다", async () => {
  let disk = JSON.stringify({ types: {} });
  // 가짜 비동기 저장: 쓰기마다 한 틱 쉰다(브라우저 파일 쓰기 대역)
  H.setPropsHost({ readFile: async () => disk, writeFile: async (_p, t) => { await new Promise(setImmediate); disk = t; } });
  await Promise.all([H.saveType("a", "number"), H.saveType("b", "checkbox"), H.renameType("a", "c")]);
  assert.deepEqual(JSON.parse(disk).types, { b: "checkbox", c: "number" });
  assert.deepEqual({ ...H.typesNow() }, { b: "checkbox", c: "number" });
});

test("A3: 저장 중 다음 변경은 버리지 않고 마지막 값을 저장한다", async () => {
  let release; const gate = new Promise((r) => (release = r));
  const stored = [];
  const box = valueEditor("checkbox", false, { onCommit: async (v) => { await gate; stored.push(v); } });
  const c = byTag(box, "input")[0];
  c.checked = true; const first = c.events.get("change")[0]();
  c.checked = false; const second = c.events.get("change")[0]();
  release(); await first; await second;
  assert.equal(stored.at(-1), false, "화면값(false)과 저장값이 같아야 한다");
});

// YAML 1.2.2 10.3.2 코어 스키마 태그 해석: null|Null|NULL|~, true|True|TRUE|false|False|FALSE,
// [-+]?[0-9]+, 0o[0-7]+, 0x[0-9a-fA-F]+, 부동소수 → 무인용이면 글이 아니다. https://yaml.org/spec/1.2.2/#1032-tag-resolution
test("A4: 글 키 true·null·True 는 인용해 써서 다시 읽힌다(만들기·propyaml·이름 바꾸기)", () => {
  for (const k of ["true", "null", "True", "FALSE", "Null"]) {
    for (const s of [F.updateFrontmatter("", k, "v"), Y.setProp("", k, "v"), F.renameFrontmatterKey("---\nx: v\n---\n", "x", k)]) {
      assert.deepEqual({ ...F.readFrontmatter(s).data }, { [k]: "v" }, JSON.stringify(s));
      assert.ok(!new RegExp(`^${k}:`, "mu").test(s), `무인용 키: ${JSON.stringify(s)}`);
    }
  }
  assert.equal(Y.setProp("", "제목", "v"), "---\n제목: v\n---\n", "보통 키는 그대로 무인용");
});

test("A5: 코어 스키마에서 숫자·참거짓·null 로 읽히는 글은 인용한다", () => {
  for (const s of ["0123", "True", "0x10", "0o7", "1.", ".5", "+1", "FALSE", "NULL", ".inf", "-.Inf", ".NaN", "1e3"]) {
    const enc = Y.encodeScalar(s);
    assert.ok(/^["']/u.test(enc), `${s} → ${enc}`);
    assert.equal(F.readFrontmatter(Y.setProp("", "v", s)).data.v, s);
  }
  assert.equal(Y.encodeScalar("abc"), "abc", "보통 글은 무인용 그대로");
});

// MDN Number.MAX_SAFE_INTEGER = 2^53-1 = 9007199254740991; 9007199254740993 은 Number 로 정확히 못 담는다
test("A6: 안전 정수 범위 밖 숫자는 입력·직렬화에서 거절", () => {
  assert.throws(() => T.parseNumber("9007199254740993"));
  assert.throws(() => T.parseNumber("-9007199254740993"));
  assert.equal(T.parseNumber("9007199254740991"), 9007199254740991);
  assert.throws(() => Y.setProp("", "n", 2 ** 53));
  assert.throws(() => Y.encodeScalar(2 ** 53));
  assert.equal(Y.setProp("", "n", 1.5), "---\nn: 1.5\n---\n");
});

test("A7: 쉼표는 천 단위 묶음일 때만 받는다", () => {
  for (const s of ["1,2", "1,,2", "1e,3", ",123", "1234,567", "1,234,56", "1.2,345"]) assert.throws(() => T.parseNumber(s), s);
  assert.equal(T.parseNumber("1,234"), 1234);
  assert.equal(T.parseNumber("-12,345,678.5"), -12345678.5);
  assert.equal(T.parseNumber(" 1,200 "), 1200);
});

await run();
