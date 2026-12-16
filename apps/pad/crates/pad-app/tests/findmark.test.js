// 찾은 글 강조(R0745) 낱말 규칙 — DOM 없는 순수 부분. 화면(가운데 굴리기·칠·Esc)은 browser_smoke.mjs PADFIND-1~3 이 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const FM = require("../web/findmark.js");

test("낱말은 공백으로 나누고 소문자로, 8개·200자까지", () => {
  assert.deepEqual(FM.termsOf("  비틀림강성   SHAFT "), ["비틀림강성", "shaft"]);
  assert.equal(FM.termsOf("a b c d e f g h i j").length, 8);
  assert.equal(FM.termsOf("가".repeat(300))[0].length, 200);
  assert.deepEqual(FM.termsOf(null), []);
});

test("대소문자 무시·위치 보존: İ 처럼 길이를 바꾸는 소문자는 원래 글자로 둔다", () => {
  assert.deepEqual(FM.matchRanges("Shaft SHAFT", ["shaft"]), [[0, 5], [6, 11]]);
  assert.equal(FM.foldCase("İA").length, 2);
  assert.deepEqual(FM.matchRanges("xİy ab", ["ab"]), [[4, 6]]);
});

test("한글은 NFC·NFD 어느 쪽으로 써도 맞는다", () => {
  const nfd = "비틀림".normalize("NFD");
  assert.equal(FM.matchRanges("앞 비틀림 뒤", [nfd]).length, 1);
  assert.equal(FM.matchRanges("앞 " + nfd + " 뒤", ["비틀림"]).length, 1);
});

test("겹치거나 맞닿은 일치는 합치고, 없으면 빈 목록", () => {
  assert.deepEqual(FM.matchRanges("abcd", ["ab", "bc", "cd"]), [[0, 4]]);
  assert.deepEqual(FM.matchRanges("abcd", ["zz"]), []);
  assert.deepEqual(FM.matchRanges("abcd", []), []);
});

test("찾기 막대 옵션: 대소문자 구분·낱말 단위", () => {
  assert.deepEqual(FM.matchRanges("Ab ab", ["ab"], { caseSensitive: true }), [[3, 5]]);
  assert.deepEqual(FM.matchRanges("cab ab", ["ab"], { wholeWord: true }), [[4, 6]]);
});

test("낱말 단위 판정은 일치 앞뒤 한 글자만 본다 — 10만 자·일치 5000개가 100 ms 안(R0745 결함 1)", () => {
  const text = "ab ".repeat(33000).slice(0, 100000); // "ab " 가 3만 3천 번 — 일치 3만 개 넘음, 상한 5000
  const t0 = Date.now();
  const r = FM.matchRanges(text, ["ab"], { wholeWord: true });
  const ms = Date.now() - t0;
  assert.equal(r.length, 5000);
  assert.ok(ms < 100, `걸린 시간 ${ms} ms`);
  // 대리쌍(이모지·보충 평면 글자)은 한 글자로: 앞 글자가 문자면 낱말 일부
  assert.deepEqual(FM.matchRanges("𠀀ab ab", ["ab"], { wholeWord: true }), [[5, 7]]);
});
