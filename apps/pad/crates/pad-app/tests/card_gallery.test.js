// 카드 펼침 보기(R0742)의 순수 논리: 분류 모으기·거르기·분류 → 색 번호. 화면 동작(펼침 → 카드 → 상세 → 뒤로)은 card_gallery_shots.mjs.
// 실행: node --test crates/pad-app/tests/card_gallery.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const G = require("../web/workbench/card_gallery.js");

const cards = [
  { id: "a", title: "육각 구멍붙이 볼트", summary: "원통 머리 볼트", group: "체결" },
  { id: "b", title: "육각 너트", summary: "볼트와 짝", group: "체결" },
  { id: "c", title: "LM 가이드", summary: "직선 안내", group: "직선 안내·이송" },
  { id: "d", title: "이름 없는 분류", summary: "", group: "" },
];

test("분류는 처음 나온 순서로 개수와 함께, 빈 분류는 기타", () => {
  assert.deepEqual(G.groupsOf(cards), [{ name: "체결", count: 2 }, { name: "직선 안내·이송", count: 1 }, { name: "기타", count: 1 }]);
  assert.deepEqual(G.groupsOf(null), []);
});

test("거르기: 분류 · 낱말 AND(이름·분류·요약) · 빈 조건은 전부", () => {
  const ids = (o) => G.filterCards(cards, o).map((c) => c.id).join("");
  assert.equal(ids({}), "abcd");
  assert.equal(ids({ group: "체결" }), "ab");
  assert.equal(ids({ group: "기타" }), "d");
  assert.equal(ids({ query: "볼트" }), "ab");
  assert.equal(ids({ query: "볼트 너트" }), "b");
  assert.equal(ids({ query: "직선", group: "체결" }), "");
  assert.equal(ids({ query: "LM" }), "c");
});

test("분류 색 번호는 목록 자리 기준 0..5 로 돌고 같은 분류는 늘 같다", () => {
  const groups = G.groupsOf(cards);
  assert.equal(G.toneOf(groups, "체결"), 0);
  assert.equal(G.toneOf(groups, "기타"), 2);
  const many = Array.from({ length: 8 }, (_, i) => ({ name: `g${i}`, count: 1 }));
  assert.equal(G.toneOf(many, "g7"), 1);
  assert.equal(G.toneOf(many, "없음"), 0);
});
