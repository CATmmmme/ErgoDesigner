// 화면 분할 나무 시험(web/js/panes/tree.js, DOM 없음): 나누기·빼기·중첩·펴기·저장 검사·놓을 자리·경계 크기·탭 옮기기·탭 그룹 순서, panes.css 값.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const T = await import(web("panes/tree.js"));

const shape = (n) => (T.isLeaf(n) ? n.id : `${n.dir}(${n.children.map(shape).join(",")})`);
const sum = (a) => a.reduce((x, y) => x + y, 0);
const near = (a, b) => Math.abs(a - b) < 1e-9;

// ---------- 나누기 ----------
test("나누기: 오른쪽 → row, 아래 → col, 왼쪽·위는 앞자리", () => {
  let r = T.leaf("a");
  r = T.splitLeaf(r, "a", "right", "b");
  assert.equal(shape(r), "row(a,b)");
  r = T.splitLeaf(r, "b", "bottom", "c");
  assert.equal(shape(r), "row(a,col(b,c))");
  r = T.splitLeaf(r, "a", "left", "d");
  assert.equal(shape(r), "row(d,a,col(b,c))");
  r = T.splitLeaf(r, "c", "top", "e");
  assert.equal(shape(r), "row(d,a,col(b,e,c))");
  assert.deepEqual(T.leafIds(r), ["d", "a", "b", "e", "c"]);
});

test("나누기: 같은 방향 안에서는 그 칸 몫을 반으로, 비율 합은 1", () => {
  let r = T.splitLeaf(T.leaf("a"), "a", "right", "b"); // [.5,.5]
  r = T.splitLeaf(r, "a", "right", "c"); // a 를 반으로
  assert.equal(shape(r), "row(a,c,b)");
  assert.deepEqual(r.sizes, [0.25, 0.25, 0.5]);
  assert.ok(near(sum(r.sizes), 1));
});

test("나누기: 칸 수 제한 없음(40칸 중첩) · 없는 칸·틀린 방향은 오류", () => {
  let r = T.leaf("p0");
  for (let i = 1; i < 40; i++) r = T.splitLeaf(r, "p" + (i - 1), i % 2 ? "right" : "bottom", "p" + i);
  assert.equal(T.leaves(r).length, 40);
  assert.throws(() => T.splitLeaf(r, "없음", "right", "x"));
  assert.throws(() => T.splitLeaf(r, "p0", "middle", "x"));
});

// ---------- 빼기(빈 칸 자동 닫힘) ----------
test("빼기: 자식 하나 남은 나눔은 걷히고, 같은 방향 겹침은 펴진다", () => {
  let r = T.leaf("a");
  r = T.splitLeaf(r, "a", "right", "b");
  r = T.splitLeaf(r, "b", "bottom", "c");
  r = T.splitLeaf(r, "c", "right", "d"); // row(a,col(b,row(c,d)))
  assert.equal(shape(r), "row(a,col(b,row(c,d)))");
  r = T.removeLeaf(r, "b"); // col 이 row(c,d) 하나만 → 걷혀서 바깥 row 와 같은 방향 → 펴짐
  assert.equal(shape(r), "row(a,c,d)");
  assert.ok(near(sum(r.sizes), 1));
  r = T.removeLeaf(r, "c");
  r = T.removeLeaf(r, "d");
  assert.equal(shape(r), "a");
  assert.equal(T.removeLeaf(r, "a"), null, "마지막 칸을 빼면 빈 나무");
});

test("빼기: 몫은 남은 칸에 비율대로", () => {
  let r = T.splitLeaf(T.leaf("a"), "a", "right", "b");
  r = T.splitLeaf(r, "b", "right", "c"); // [.5,.25,.25]
  r = T.removeLeaf(r, "a");
  assert.deepEqual(r.sizes, [0.5, 0.5]);
});

// ---------- 저장·검사 ----------
test("저장 왕복: serialize → normalize 같은 모양, act 는 칸에 남는다", () => {
  let r = T.splitLeaf(T.leaf("a"), "a", "right", "b");
  r = T.splitLeaf(r, "b", "bottom", "c");
  const saved = JSON.parse(JSON.stringify(T.serialize(r, (id) => ({ a: 0, b: 2 })[id])));
  const back = T.normalize(saved);
  assert.equal(shape(back), shape(r));
  assert.equal(T.findLeaf(back, "b").act, 2);
  assert.equal(T.findLeaf(back, "c").act, undefined);
});

test("검사: 망가진 저장 값은 버리거나 고친다(겹친 id·모르는 type·음수 비율·너무 깊음)", () => {
  assert.equal(T.normalize(null), null);
  assert.equal(T.normalize({ type: "evil" }), null);
  assert.equal(T.normalize({ type: "leaf", id: "" }), null);
  const dup = T.normalize({ type: "split", dir: "row", sizes: [1, 1], children: [{ type: "leaf", id: "x" }, { type: "leaf", id: "x" }] });
  assert.equal(shape(dup), "x", "겹친 id 는 하나만");
  const neg = T.normalize({ type: "split", dir: "col", sizes: [-5, "a"], children: [{ type: "leaf", id: "a" }, { type: "leaf", id: "b" }] });
  assert.deepEqual(neg.sizes, [0.5, 0.5]);
  const bad = T.normalize({ type: "split", dir: "diag", children: [] });
  assert.equal(bad, null);
  let deep = { type: "leaf", id: "z" };
  for (let i = 0; i < 100; i++) deep = { type: "split", dir: i % 2 ? "row" : "col", children: [deep, { type: "leaf", id: "q" + i }] };
  const d = T.normalize(deep);
  assert.ok(d && T.leaves(d).length <= 34, "깊이 32 넘는 가지는 버림");
});

// ---------- 놓을 자리·경계 ----------
test("놓을 자리: 가장자리 25% 는 그 방향, 가운데는 합치기, 밖은 null", () => {
  const rect = { left: 0, top: 0, width: 400, height: 200 };
  assert.equal(T.dropZone(rect, 10, 100), "left");
  assert.equal(T.dropZone(rect, 390, 100), "right");
  assert.equal(T.dropZone(rect, 200, 5), "top");
  assert.equal(T.dropZone(rect, 200, 195), "bottom");
  assert.equal(T.dropZone(rect, 200, 100), "center");
  assert.equal(T.dropZone(rect, 500, 100), null);
});

test("경계 끌기: 두 칸 합은 그대로, 최소 몫 지킴", () => {
  assert.deepEqual(T.resizeAt([0.5, 0.5], 0, 0.2, 0.1).map((x) => Math.round(x * 100)), [70, 30]);
  assert.deepEqual(T.resizeAt([0.5, 0.5], 0, 0.9, 0.1).map((x) => Math.round(x * 100)), [90, 10]);
  assert.deepEqual(T.resizeAt([0.2, 0.3, 0.5], 1, -1, 0.05).map((x) => Math.round(x * 100)), [20, 5, 75]);
  assert.deepEqual(T.resizeAt([1], 0, 0.3), [1]);
});

test("오른쪽 위 칸·가까운 칸", () => {
  let r = T.splitLeaf(T.leaf("a"), "a", "right", "b");
  r = T.splitLeaf(r, "b", "bottom", "c");
  assert.equal(T.topRightLeaf(r).id, "b");
  assert.equal(T.nearestLeaf(r, "b"), "a");
  assert.equal(T.nearestLeaf(r, "a"), "b");
});

// ---------- 탭 줄·그룹 ----------
const tabs = (spec) => spec.split(" ").map((s) => { const [path, pane, group] = s.split(":"); const t = { path, pane }; if (group) t.group = group; return t; });
const names = (list) => list.map((t) => t.path + ":" + t.pane + (t.group ? ":" + t.group : "")).join(" ");

test("탭 옮기기: 다른 칸 끝·특정 탭 앞, 칸 안 순서 바꾸기", () => {
  const L = tabs("a:p1 b:p1 c:p2 d:p2");
  let out = T.moveTabs(L, [L[0]], "p2");
  assert.equal(names(out), "b:p1 c:p2 d:p2 a:p2");
  out = T.moveTabs(out, [L[3]], "p2", L[2]); // d 를 c 앞으로
  assert.equal(names(out), "b:p1 d:p2 c:p2 a:p2");
  out = T.moveTabs(out, [L[1]], "p9"); // 탭이 없는 새 칸 → 줄 끝
  assert.equal(names(out), "d:p2 c:p2 a:p2 b:p9");
});

test("탭 그룹: 같은 칸 안 그룹 탭은 첫 탭 자리에 모이고, 다른 칸으로 흩어지면 그룹이 풀린다", () => {
  const L = tabs("a:p1:g b:p1 c:p1:g d:p2:g");
  const out = T.groupContiguous(L);
  assert.equal(names(out), "a:p1:g c:p1:g b:p1 d:p2");
});

test("탭 그룹 정리: 탭 없는 그룹 지움·모르는 그룹 떼기·색 검사", () => {
  const L = tabs("a:p1:g1 b:p1:zz");
  const g = T.pruneGroups({ g1: { name: "일", color: "purple", collapsed: 1 }, g2: { name: "빈" }, zz: null }, L);
  assert.deepEqual(Object.keys(g), ["g1"]);
  assert.deepEqual(g.g1, { name: "일", color: "purple", collapsed: true });
  assert.equal(L[1].group, undefined);
  const g3 = T.pruneGroups({ g1: { color: "#ff0000" } }, tabs("a:p1:g1"));
  assert.equal(g3.g1.color, "blue", "모르는 색은 기본 파랑");
  assert.equal(T.GROUP_COLORS.length, 10);
});

test("놓은 자리의 그룹·이웃 탭", () => {
  const L = tabs("a:p1:g b:p1:g c:p1");
  assert.equal(T.groupAtDrop(L, [L[2]], L[1]), "g", "그룹 두 탭 사이 → 그룹에 낌");
  assert.equal(T.groupAtDrop(L, [L[2]], L[0]), null, "그룹 앞 → 안 낌");
  assert.equal(T.groupAtDrop(L, [L[0]], null), null);
  assert.equal(T.neighborTab(L, L[1]), L[2]);
  assert.equal(T.neighborTab(L, L[2]), L[1]);
  assert.equal(T.neighborTab([L[0]], L[0]), null);
});

test("panes.css: 색 hex·px 직접 값 없음(theme.css 변수만), 새 토큰은 theme.css 에", () => {
  const css = readFileSync(new URL("../../web/css/panes.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const bad = css.split("\n").filter((l) => /#[0-9a-fA-F]{3,8}\b/.test(l) || /\d+px\b/.test(l));
  assert.deepEqual(bad, []);
  const theme = readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8");
  for (const v of ["--pane-gutter", "--pane-split-min", "--tab-group-h", "--tab-group-min"]) assert.ok(theme.includes(v + ":"), v);
  for (const c of T.GROUP_COLORS.filter((c) => c !== "default")) assert.ok(theme.includes(`--c-${c}:`) && css.includes(`.grp-${c}`), c);
  const js = readFileSync(new URL("../../web/js/panes/panes.js", import.meta.url), "utf8");
  assert.ok(!/\d+px\b/.test(js) && !/#[0-9a-fA-F]{6}\b/.test(js), "panes.js 에도 px·hex 없음");
});

run();
