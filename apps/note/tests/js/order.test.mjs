// 페이지 목록 직접 순서(사용자 2026-10-24 "페이지목록 정렬에 사용자 설정대로 추가") — web/js/pages/order.js 순수 함수 + 나무에 적용.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const O = await import(web("pages/order.js"));
const C = await import(web("pages/core.js"));

const files = ["가.md", "나.md", "다.md", "가/속1.md", "가/속2.md", "폴더/안.md", "사진.png"];
const folders = ["가", "폴더"];
const names = (nodes) => nodes.map((n) => n.path.split("/").pop());

test("목록 없으면 이름순(폴더 먼저) 그대로, 목록 있으면 그 순서 + 없는 것은 끝에 이름순", () => {
  const plain = C.buildPageTree(files, folders);
  assert.deepEqual(names(plain), ["폴더", "가.md", "나.md", "다.md", "사진.png"]);
  const order = { version: 1, folders: { "": ["다.md", "사진.png", "가.md"], 가: ["속2.md"] } };
  const t = C.buildPageTree(files, folders, { orderOf: (d) => order.folders[d] || null });
  assert.deepEqual(names(t), ["다.md", "사진.png", "가.md", "폴더", "나.md"]);
  assert.deepEqual(names(t.find((n) => n.path === "가.md").children), ["속2.md", "속1.md"]);
});

test("다듬기: 이상한 값·겹침·'/' 든 이름 빼기, 빈 목록 빼기", () => {
  const o = O.normalizeOrder({ folders: { "": ["a.md", "a.md", 3, "x/y.md", "b"], 빈: [], 틀림: "a" } });
  assert.deepEqual({ ...o, folders: { ...o.folders } }, { version: 1, folders: { "": ["a.md", "b"] } }); // 폴더 사전은 원형 없는 객체(loop45 3번)
  assert.deepEqual(O.normalizeOrder(null), O.emptyOrder());
  assert.deepEqual(O.normalizeOrder({ folders: [] }), O.emptyOrder());
});

test("놓기: 앞·뒤·맨 끝·여러 개(보이는 순서 유지)·제자리", () => {
  const n = ["a", "b", "c", "d"];
  assert.deepEqual(O.placeNames(n, ["d"], "b"), ["a", "d", "b", "c"]);
  assert.deepEqual(O.placeNames(n, ["a"], "c", true), ["b", "c", "a", "d"]);
  assert.deepEqual(O.placeNames(n, ["a", "c"], "d", true), ["b", "d", "a", "c"]);
  assert.deepEqual(O.placeNames(n, ["b"], null), ["a", "c", "d", "b"]);
  assert.deepEqual(O.placeNames(n, ["b", "c"], "c"), n);
  assert.deepEqual(O.placeNames(n, ["새"], "a", true), ["a", "새", "b", "c", "d"]); // 다른 폴더에서 온 것
});

test("Alt+↑↓: 한 칸씩, 끝에 붙은 묶음은 그대로", () => {
  const n = ["a", "b", "c", "d"];
  assert.deepEqual(O.nudgeNames(n, ["c"], -1), ["a", "c", "b", "d"]);
  assert.deepEqual(O.nudgeNames(n, ["b", "c"], -1), ["b", "c", "a", "d"]);
  assert.deepEqual(O.nudgeNames(n, ["a", "b"], -1), n);
  assert.deepEqual(O.nudgeNames(n, ["a", "c"], -1), ["a", "c", "b", "d"]);
  assert.deepEqual(O.nudgeNames(n, ["b"], 1), ["a", "c", "b", "d"]);
  assert.deepEqual(O.nudgeNames(n, ["c", "d"], 1), n);
});

test("처음 바꿀 때: 지금 보이는 순서가 이름순과 다른 폴더만 적고, 이미 있는 목록은 그대로", () => {
  const cur = new Map([["", ["다.md", "나.md", "가.md"]], ["가", ["속1.md", "속2.md"]]]);
  const base = new Map([["", ["가.md", "나.md", "다.md"]], ["가", ["속1.md", "속2.md"]]]);
  const o = O.seedOrder(O.emptyOrder(), cur, base);
  assert.deepEqual({ ...o.folders }, { "": ["다.md", "나.md", "가.md"] });
  const kept = O.seedOrder({ version: 1, folders: { "": ["나.md"] } }, cur, base);
  assert.deepEqual({ ...kept.folders }, { "": ["나.md"] });
  // 고친 시각순 나무 → treeDirs → 출발점: 직접 순서로 그린 나무가 전과 같다
  const mt = { "가.md": 1, "나.md": 3, "다.md": 2 };
  const byTime = (a) => [...a].sort((x, y) => (mt[y] || 0) - (mt[x] || 0) || x.localeCompare(y));
  const before = C.buildPageTree(files, folders, { sortFiles: byTime });
  const seeded = O.seedOrder(O.emptyOrder(), O.treeDirs(before), O.treeDirs(C.buildPageTree(files, folders)));
  const after = C.buildPageTree(files, folders, { orderOf: (d) => seeded.folders[d] || null });
  assert.deepEqual([...O.treeDirs(after)], [...O.treeDirs(before)]);
});

test("이름 바꾸기 = 그 자리 그대로, 다른 폴더로 옮기기 = 옛 목록에서 빼기, 폴더·하위 열쇠도 새 경로", () => {
  const o = { version: 1, folders: { "": ["다.md", "가.md", "폴더"], 가: ["속2.md", "속1.md"], 폴더: ["안.md"], "폴더/깊이": ["x.md"] } };
  const r1 = O.remapOrder(o, "가.md", "라.md");
  assert.deepEqual(r1.folders[""], ["다.md", "라.md", "폴더"]);
  assert.deepEqual(r1.folders["라"], ["속2.md", "속1.md"]); // 페이지 하위 폴더 열쇠도
  assert.equal(r1.folders["가"], undefined);
  const r2 = O.remapOrder(o, "다.md", "폴더/다.md");
  assert.deepEqual(r2.folders[""], ["가.md", "폴더"]);
  assert.deepEqual(r2.folders["폴더"], ["안.md"]); // 새 폴더 자리는 부르는 쪽이 정한다
  const r3 = O.remapOrder(o, "폴더", "새폴더");
  assert.deepEqual(r3.folders[""], ["다.md", "가.md", "새폴더"]);
  assert.deepEqual(r3.folders["새폴더"], ["안.md"]);
  assert.deepEqual(r3.folders["새폴더/깊이"], ["x.md"]);
  assert.deepEqual(o.folders[""], ["다.md", "가.md", "폴더"]); // 원본은 그대로(되돌리기 사본)
});

test("휴지통: 목록에서 빼고 그 폴더·하위 열쇠 지우기, 저장 글은 열쇠 이름순", () => {
  const o = { version: 1, folders: { "": ["다.md", "가.md"], 가: ["속1.md"], 폴더: ["안.md"] } };
  const r = O.dropFromOrder(o, "가.md");
  assert.deepEqual({ ...r.folders }, { "": ["다.md"], 폴더: ["안.md"] });
  const t = O.orderText({ folders: { 나: ["b"], "": ["a"] } });
  assert.deepEqual(Object.keys(JSON.parse(t).folders), ["", "나"]);
  assert.ok(t.endsWith("\n"));
});

run();
