// 찾은 글 강조(R0745): 순수 규칙(findterms.js — 대소문자·NFC/NFD·겹침 합치기)과 편집기 쪽 상태(findmark.js — 칠 자리·첫 일치·고치면 사라짐·Esc).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { EditorState } from "../../web/vendor/codemirror/codemirror-6.bundle.js";
import { matchRanges, foldCase, termVariants } from "../../web/js/findterms.js";
import { parseQuery } from "../../web/js/vaultindex.js";

test("대소문자는 가리지 않고, 위치는 원문 글자 수 그대로", () => {
  assert.deepEqual(matchRanges("Axis AXIS axis", ["axis"]), [[0, 4], [5, 9], [10, 14]]);
  assert.equal(foldCase("İA").length, 2, "소문자가 글자 수를 바꾸는 글자도 위치가 안 어긋난다");
  assert.deepEqual(matchRanges("İstanbul", ["stanbul"]), [[1, 8]]);
});

test("한글은 NFC 로 써도 NFD 로 저장된 글을 칠하고, 그 반대도 된다", () => {
  const nfd = "축 지름 확인".normalize("NFD"), nfc = "축 지름 확인".normalize("NFC");
  assert.notEqual(nfd, nfc);
  assert.equal(matchRanges(nfd, ["지름"]).length, 1);
  assert.equal(matchRanges(nfc, [("지름").normalize("NFD")]).length, 1);
  assert.deepEqual(matchRanges(nfc, ["지름"]), [[2, 4]]);
  assert.ok(termVariants("한").length === 2);
});

test("여러 낱말은 모두 칠하고 겹치거나 맞닿으면 합치며 시작 순", () => {
  assert.deepEqual(matchRanges("하중 계산 하중계산", ["계산", "하중"]), [[0, 2], [3, 5], [6, 10]]);
  assert.deepEqual(matchRanges("abcd", ["ab", "bcd"]), [[0, 4]]);
  assert.deepEqual(matchRanges("abc", []), []);
  assert.deepEqual(matchRanges("abc", [""]), []);
});

test("상한을 넘는 일치는 앞쪽만", () => {
  assert.equal(matchRanges("a ".repeat(100), ["a"], 10).length, 10);
});

test("노트 찾기 문법에서 칠할 낱말만 나온다(빼기·tag·path 는 칠하지 않는다)", () => {
  const { terms } = parseQuery('축 "지름 확인" -임시 tag:#일 path:2026 file:x');
  assert.deepEqual(terms, ["축", "지름 확인"]);
  assert.deepEqual(parseQuery("tag:#일").terms, []);
});

// ---- 편집기 상태 ----
const { findMarks, markFind, clearFind, findOf } = await import(web("findmark.js"));
const fake = (doc) => ({ state: EditorState.create({ doc, extensions: [findMarks()] }), dispatch(t) { this.state = this.state.update(t).state; } });

test("markFind: 첫 일치 자리와 수를 돌려주고, 일치가 없으면 0", () => {
  const v = fake("앞글\n하중 계산\n뒷글 하중");
  assert.deepEqual(markFind(v, ["하중"]), { count: 2, from: 3 });
  assert.deepEqual(findOf(v.state), { terms: ["하중"], at: 3 }, "현재 일치는 첫 일치");
  assert.deepEqual(markFind(v, ["없는말"]), { count: 0, from: null });
  assert.equal(findOf(v.state), null, "일치가 없으면 칠하지 않는다");
  assert.deepEqual(markFind(v, []), { count: 0, from: null });
});

test("글을 고치면 강조가 사라지고, clearFind 도 거둔다", () => {
  const v = fake("하중 계산");
  markFind(v, ["하중"]);
  assert.ok(findOf(v.state));
  v.dispatch({ changes: { from: 0, insert: "x" } });
  assert.equal(findOf(v.state), null, "고치면 거둔다");
  markFind(v, ["하중"]);
  clearFind(v);
  assert.equal(findOf(v.state), null, "clearFind");
  clearFind(v); // 이미 없을 때도 안전
});

await run();
