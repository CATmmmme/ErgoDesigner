// web/board/library.js 의 순수 부분 시험(보드 1단계): 도구 목록 → 라이브러리 항목(편람·부품·선정기·메모), 찾기.
// 실행: node --test crates/pad-app/tests/board_library.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require(path.join(__dirname, "..", "web", "board", "library.js"));

// 지어낸 도구 목록: 편람 도구 하나(card 입력 선택지 둘 + 'any'), 메커니즘북(책 창 도구 — 선정기로 안 나옴), pick 도구, 계산 도구
const book = {
  PARTS: [{ id: "hand", title: "편람 · 설계", tool: "designbook", key: "card" }, { id: "mech", title: "메커니즘", tool: "mechbook", key: "mech" }],
  entriesOf: (part, tool) => tool.inputs.find((i) => i.key === part.key).options.filter((o) => o.value !== "any").map((o) => ({ value: o.value, title: o.label })),
};
const wb = { specOf: (t) => t.wb ?? null, isPick: (s) => s.kind === "pick" };
const tools = [
  { id: "designbook", title: "설계 편람", inputs: [{ key: "card", options: [{ value: "any", label: "전부" }, { value: "bolt_torque", label: "볼트 조임 토크" }, { value: "fit", label: "끼워맞춤 공차" }] }] },
  { id: "mechbook", title: "메커니즘북", inputs: [] },
  { id: "lmguide_pick", title: "LM 가이드 HSR", inputs: [], wb: { kind: "pick" } },
  { id: "bolt_calc", title: "볼트 체결 계산", inputs: [], wb: { kind: "calc" } },
];

test("도구 목록 → 항목: 편람 항목·부품(pick)·선정기(그 밖, 책 도구 빼고)·계산·표·시트·메모", () => {
  const items = L.itemsOf(tools, book, wb);
  assert.deepEqual(items.map((i) => [i.kind, i.title]), [
    ["handbook", "볼트 조임 토크"], ["handbook", "끼워맞춤 공차"], ["parts", "LM 가이드 HSR"], ["selector", "볼트 체결 계산"],
    ["calc", "계산"], ["table", "표"], ["sheet", "시트"], ["memo", "메모"],
  ]);
  assert.deepEqual({ ...items[0] }, { kind: "handbook", tool: "designbook", pin: "card", entry: "bolt_torque", title: "볼트 조임 토크", group: "편람 · 설계" });
  assert.deepEqual(L.itemsOf([], book, wb).map((i) => i.kind), ["calc", "table", "sheet", "memo"], "팩이 없으면 도구 없이 넣는 네 가지만(3단계)");
});

test("찾기: 낱말이 모두 든 항목, 띄어쓰기·대소문자 무시, 종류 거르기", () => {
  const items = L.itemsOf(tools, book, wb);
  assert.deepEqual(L.search(items, "볼트").map((i) => i.title), ["볼트 조임 토크", "볼트 체결 계산"]);
  assert.deepEqual(L.search(items, "볼트조임").map((i) => i.title), ["볼트 조임 토크"]);
  assert.deepEqual(L.search(items, "hsr").map((i) => i.kind), ["parts"]);
  assert.deepEqual(L.search(items, "볼트", "selector").map((i) => i.tool), ["bolt_calc"]);
  assert.equal(L.search(items, "").length, items.length);
});

test("제조사: 부품·선정기 항목은 도구의 maker 를 지니고 찾기에 쓰인다(같은 이름 도구를 가른다)", () => {
  const two = [
    { id: "lmguide", title: "LM가이드 선정기", maker: "THK", inputs: [], wb: { kind: "pick" } },
    { id: "iko_lmguide", title: "IKO LM 가이드 선정기", maker: "IKO", inputs: [], wb: { kind: "pick" } },
    { id: "cyl_force", title: "실린더 추력", maker: "CYL", inputs: [], wb: { kind: "calc" } },
    { id: "nomaker", title: "이름만", inputs: [] },
  ];
  const items = L.itemsOf(two, book, wb);
  assert.deepEqual(items.filter((i) => i.tool).map((i) => [i.tool, i.maker]), [["lmguide", "THK"], ["iko_lmguide", "IKO"], ["cyl_force", "CYL"], ["nomaker", undefined]]);
  assert.ok(!("maker" in items.find((i) => i.tool === "nomaker")), "maker 가 없는 도구는 키를 만들지 않는다");
  assert.deepEqual(L.search(items, "thk").map((i) => i.tool), ["lmguide"]);
  assert.deepEqual(L.search(items, "iko 가이드").map((i) => i.tool), ["iko_lmguide"]);
  assert.deepEqual(L.search(items, "가이드", "parts").map((i) => i.tool), ["lmguide", "iko_lmguide"]);
});
