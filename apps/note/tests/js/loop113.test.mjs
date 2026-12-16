// 학술팀 113회 지적 재현(loop113 A.md 1~5번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// ---------- 1. 볼트를 바꾼 뒤 늦게 끝난 옛 읽기가 새 볼트 종류 기록을 덮어쓰지 않는다 ----------
test("1: 옛 볼트 types.json 읽기가 늦게 끝나도 새 볼트 기록 보존 + 새 종류 추가", async () => {
  const { setPropsHost, loadTypes, forgetTypes, saveType, typesNow } = await import(web("props/host.js"));
  let active = "A", release;
  const files = { A: JSON.stringify({ types: { onlyA: "text" } }), B: JSON.stringify({ types: { onlyB: "date" } }) };
  const pending = new Promise((r) => { release = r; });
  setPropsHost({ readFile: () => (active === "A" ? pending : Promise.resolve(files.B)), writeFile: async (p, t) => { files[active] = t; } });
  const old = loadTypes();
  active = "B"; forgetTypes();
  const save = saveType("newB", "number");
  release(files.A);
  await Promise.all([old, save]);
  assert.deepEqual(JSON.parse(files.B).types, { onlyB: "date", newB: "number" });
  assert.deepEqual(JSON.parse(files.A).types, { onlyA: "text" });
  assert.deepEqual({ ...typesNow() }, { onlyB: "date", newB: "number" });
});

test("1: 쓰는 중 볼트가 바뀌면 옛 볼트에 쓴 기록을 새 볼트 캐시로 두지 않는다", async () => {
  const { setPropsHost, forgetTypes, saveType, typesNow, loadTypes } = await import(web("props/host.js"));
  let active = "A", done;
  const files = { A: JSON.stringify({ types: { onlyA: "text" } }), B: JSON.stringify({ types: { onlyB: "date" } }) };
  const gate = new Promise((r) => { done = r; });
  setPropsHost({ readFile: async () => files[active], writeFile: async (p, t) => { const at = active; await gate; files[at] = t; } });
  const save = saveType("x", "number");
  await new Promise((r) => setTimeout(r, 0)); // 쓰기가 시작될 때까지
  active = "B"; forgetTypes();
  done();
  await save;
  assert.deepEqual(JSON.parse(files.A).types, { onlyA: "text", x: "number" });
  assert.deepEqual(JSON.parse(files.B).types, { onlyB: "date" });
  assert.deepEqual({ ...typesNow() }, {}); // 캐시는 비어 있어 다음에 B 를 새로 읽는다
  assert.deepEqual({ ...(await loadTypes()).types }, { onlyB: "date" });
});

// ---------- 2. 여러 줄 문자열을 고치지 않고 초점만 떠나면 커밋하지 않는다 ----------
test("2: 줄바꿈이 든 글 값 — 수정 없이 blur 하면 쓰지 않는다", async () => {
  // 한 줄 입력칸은 값의 CR/LF 를 지운다(HTML text 입력 규칙) — 그 동작만 흉내 낸 최소 DOM
  const prev = globalThis.document;
  globalThis.document = { addEventListener() {}, createElement() {
    return { children: [], events: {}, classList: { add() {} }, setAttribute() {}, append(...x) { this.children.push(...x); },
      addEventListener(k, f) { this.events[k] = f; }, set value(v) { this._v = String(v).replace(/[\r\n]/g, ""); }, get value() { return this._v ?? ""; } };
  } };
  try {
    const { valueEditor } = await import(web("props/editors.js"));
    const writes = [];
    const box = valueEditor("text", "가\r\n나", { onCommit: (v) => writes.push(v) });
    const input = box.children[0];
    input.events.blur();
    await Promise.resolve();
    assert.deepEqual(writes, []);
    input.value = "다";
    input.events.blur();
    await Promise.resolve();
    assert.deepEqual(writes, ["다"]); // 실제로 고치면 그대로 쓴다
  } finally { globalThis.document = prev; }
});

// ---------- 3. 제목 → 파일 이름 자르기가 서로게이트 쌍을 가르지 않는다 ----------
test("3: 120자 경계의 이모지가 반쪽으로 남지 않는다", async () => {
  const { titleToFileName } = await import(web("pages/core.js"));
  const s = titleToFileName("가".repeat(119) + "😀" + "나");
  assert.ok(s.isWellFormed(), s);
  assert.equal(s, "가".repeat(119) + "😀");
  assert.equal(titleToFileName("😀".repeat(130)), "😀".repeat(120));
});

test("3: 같은 원인 자르기(기기 이름·그룹 이름·DB 제목 등)도 코드 포인트 단위", async () => {
  const { readFileSync } = await import("node:fs");
  const { fileURLToPath } = await import("node:url");
  const src = (m) => readFileSync(fileURLToPath(web(m)), "utf8");
  // 저장·파일 이름으로 남는 자르기 자리에 UTF-16 단위 .slice(0, n) 가 남지 않았는지
  for (const [m, re] of [
    ["sync.js", /trim\(\)\.slice\(0, 32\)/u],
    ["vault-tauri.js", /name\.slice\(0, 80\)/u],
    ["panes/panes.js", /trim\(\)\.slice\(0, 80\)/u],
    ["panes/tree.js", /v\.name\.slice\(0, 80\)/u],
    ["db/folderpage.js", /trim\(\)\.slice\(0, (?:200|120)\)/u],
    ["db/dbconfig.js", /r\.template\.slice\(0, 300\)/u],
  ]) assert.doesNotMatch(src(m), re, m);
});

// ---------- 4. 날짜 값의 시각 범위 검사(구간 양 끝) ----------
test("4: 25시·61분·61초·잘못된 오프셋은 거절, 경계값은 통과", async () => {
  const { coerceValue, parseDateValue } = await import(web("db/props.js"));
  for (const bad of ["2026-10-30T25:61:00+09:00", "2026-10-30T24:00", "2026-10-30T23:60", "2026-10-30T23:59:61",
    "2026-10-30T10:00+24:00", "2026-10-30T10:00+09:60", "2026-10-30/2026-10-31T24:00", "2026-10-30T24:00/2026-10-31"]) {
    assert.equal(parseDateValue(bad), null, bad);
    assert.throws(() => coerceValue("date", bad), /날짜/u, bad);
  }
  for (const ok of ["2026-10-30T00:00", "2026-10-30T23:59:60Z", "2026-10-30 23:59:59.5-23:59", "2026-10-30T10:00+0900", "2026-10-30T00:00/2026-10-31T23:59"]) {
    assert.ok(parseDateValue(ok), ok);
    assert.equal(coerceValue("date", ok), ok);
  }
});

// ---------- 5. 첫 실행이 실패해도 예약된 재실행은 돈다 ----------
test("5: 실행 중 추가 호출 + 첫 실행 실패 → 두 번째 실행, 대기 호출은 마지막 결과", async () => {
  const { singleFlight } = await import(web("singleflight.js"));
  let n = 0, fail;
  const run = singleFlight(async () => { if (++n === 1) await new Promise((ok, no) => { fail = no; }); });
  const a = run(), b = run();
  fail(new Error("temporary read error"));
  assert.deepEqual((await Promise.allSettled([a, b])).map((x) => x.status), ["fulfilled", "fulfilled"]);
  assert.equal(n, 2);
  // 마지막 실행이 실패하면 모두 그 오류로 거절
  let m = 0, go;
  const run2 = singleFlight(async () => { if (++m === 1) await new Promise((ok) => { go = ok; }); else throw new Error("last"); });
  const c = run2(), d = run2();
  go();
  const r = await Promise.allSettled([c, d]);
  assert.deepEqual(r.map((x) => x.status), ["rejected", "rejected"]);
  assert.equal(r[0].reason.message, "last");
  assert.equal(m, 2);
  // 실패 뒤 다시 부르면 새로 돈다
  await assert.rejects(run2(), /last/);
  assert.equal(m, 3);
});

await run();
