// 동기화 2단계 순수 로직(R0455·R0456): 줄 3방향 병합·json 키 병합. 저장 연동은 판 계약 뒤.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { merge3, mergeJson, mergeText } = await import(web("merge3.js"));

const base = "제목\n\n첫 문단\n둘째 문단\n셋째 문단\n";

test("줄 병합: 서로 다른 문단을 고치면 둘 다 들어간다", () => {
  const mine = "제목\n\n첫 문단 (내 수정)\n둘째 문단\n셋째 문단\n";
  const theirs = "제목\n\n첫 문단\n둘째 문단\n셋째 문단 (서버 수정)\n";
  assert.equal(merge3(base, mine, theirs), "제목\n\n첫 문단 (내 수정)\n둘째 문단\n셋째 문단 (서버 수정)\n");
});

test("줄 병합: 같은 줄을 서로 다르게 고치면 겹침(null), 같게 고치면 하나로", () => {
  const mine = base.replace("둘째 문단", "둘째 A"), theirs = base.replace("둘째 문단", "둘째 B");
  assert.equal(merge3(base, mine, theirs), null);
  assert.equal(merge3(base, mine, mine), mine);
});

test("줄 병합: 같은 자리 끼워 넣기 둘은 겹침, 떨어진 끼워 넣기·지우기는 합쳐짐", () => {
  assert.equal(merge3(base, base + "A\n", base + "B\n"), null);
  const mine = "새 첫 줄\n" + base, theirs = base.replace("둘째 문단\n", "");
  assert.equal(merge3(base, mine, theirs), "새 첫 줄\n제목\n\n첫 문단\n셋째 문단\n");
});

test("줄 병합: 한쪽만 고쳤거나 빈 기준본, CRLF 줄끝 그대로", () => {
  assert.equal(merge3(base, base, "다름\n"), "다름\n");
  assert.equal(merge3("", "a\n", "a\n"), "a\n");
  assert.equal(merge3("", "a\n", "b\n"), null);
  const b = "가\r\n나\r\n다\r\n";
  assert.equal(merge3(b, "가!\r\n나\r\n다\r\n", "가\r\n나\r\n다!\r\n"), "가!\r\n나\r\n다!\r\n");
});

test("줄 병합: 아주 큰 다른 부분은 표를 만들지 않고 겹침으로", () => {
  const big = (p) => Array.from({ length: 3000 }, (_, i) => `${p}${i}\n`).join("");
  assert.equal(merge3(big("b"), big("m"), big("t")), null);
});

const canvas = (nodes, edges = []) => JSON.stringify({ nodes, edges }, null, "\t");
const n = (id, x = 0, text = id) => ({ id, type: "text", x, y: 0, width: 100, height: 50, text });

test("json 병합: canvas 양쪽에 노드를 더하면 둘 다, 들여쓰기(탭) 그대로", () => {
  const b = canvas([n("a")]);
  const r = mergeJson(b, canvas([n("a"), n("m")]), canvas([n("a"), n("t")]));
  assert.deepEqual(JSON.parse(r).nodes.map((x) => x.id), ["a", "m", "t"]);
  assert.match(r, /\n\t"nodes"/);
});

test("json 병합: 같은 노드의 다른 키는 합치고, 같은 키를 다르게 고치면 겹침", () => {
  const b = canvas([n("a")]);
  const moved = canvas([n("a", 50)]), retext = canvas([n("a", 0, "새 글")]);
  assert.deepEqual(JSON.parse(mergeJson(b, moved, retext)).nodes[0], { ...n("a", 50, "새 글") });
  assert.equal(mergeJson(b, moved, canvas([n("a", 70)])), null);
});

test("json 병합: 지운 노드와 고친 노드는 겹침, 지우기끼리·지우기와 무관한 수정은 합쳐짐", () => {
  const b = canvas([n("a"), n("b")]);
  assert.equal(mergeJson(b, canvas([n("b")]), canvas([n("a", 9), n("b")])), null);
  assert.deepEqual(JSON.parse(mergeJson(b, canvas([n("b")]), canvas([n("a"), n("b", 9)]))).nodes, [n("b", 9)]);
});

test("json 병합: 깨진 json 은 undefined(mergeText 는 줄 병합으로)", () => {
  assert.equal(mergeJson("{", "{}", "{}"), undefined);
  assert.equal(mergeText("x.canvas", "{\n", "{\na\n", "{\n"), "{\na\n");
  assert.equal(mergeText("a.md", base, base, base), base);
});

await run();
