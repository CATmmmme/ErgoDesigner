// 찾은 글 강조(R0745) 허브 쪽 낱말 규칙 — 브라우저 없이. 패드 사본(apps/pad/.../web/findmark.js)과 같은 규칙인지(같은 입력·같은 답)도 맞대 본다.
// 사용: node tests/web/findmark_check.mjs   (화면 쪽 가운데 맞춤은 헤드리스 크롬 시험 — docs 설계도 '찾기 탭에서 건너온 검색어')
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import { termsOf, matchRanges, foldCase } from "../../web/js/findmark.js";

const here = dirname(fileURLToPath(import.meta.url));
const pad = createRequire(import.meta.url)(join(here, "../../../pad/crates/pad-app/web/findmark.js"));
let n = 0;
const t = (name, fn) => { fn(); n += 1; console.log("통과 ", name); };

t("낱말 나누기·소문자·상한", () => {
  assert.deepEqual(termsOf("  비틀림강성   SHAFT "), ["비틀림강성", "shaft"]);
  assert.equal(termsOf("a b c d e f g h i j").length, 8);
  assert.equal(termsOf("가".repeat(300))[0].length, 200);
});
t("대소문자·NFC/NFD·합치기", () => {
  assert.deepEqual(matchRanges("Shaft SHAFT", ["shaft"]), [[0, 5], [6, 11]]);
  assert.equal(foldCase("İA").length, 2);
  assert.equal(matchRanges("앞 " + "비틀림".normalize("NFD") + " 뒤", ["비틀림"]).length, 1);
  assert.deepEqual(matchRanges("abcd", ["ab", "bc", "cd"]), [[0, 4]]);
});
t("패드 사본과 같은 답", () => {
  for (const [text, q] of [["Shaft SHAFT 축", "shaft 축"], ["앞 " + "비틀림".normalize("NFD"), "비틀림"], ["xİy ab", "ab"], ["abcd", "ab bc cd"], ["없음", "zz"]]) {
    assert.deepEqual(matchRanges(text, termsOf(q)), pad.matchRanges(text, pad.termsOf(q)), `${text} / ${q}`);
  }
});
t("낱말 단위 판정은 일치 앞뒤 한 글자만 본다 — 10만 자·일치 5000개가 100 ms 안(결함 1)", () => {
  const text = "ab ".repeat(33000).slice(0, 100000);
  const t0 = Date.now();
  const r = matchRanges(text, ["ab"], { wholeWord: true });
  const ms = Date.now() - t0;
  assert.equal(r.length, 5000);
  assert.ok(ms < 100, `걸린 시간 ${ms} ms`);
  assert.deepEqual(matchRanges("𠀀ab ab", ["ab"], { wholeWord: true }), [[5, 7]]);
});
console.log(`\n${n}/${n} 통과`);
