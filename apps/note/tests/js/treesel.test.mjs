// 페이지 나무 여러 개 고르기(파일 탐색기 방식, 사용자 2026-10-24) — web/js/pages/select.js 순수 함수.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const S = await import(web("pages/select.js"));
const order = ["가.md", "가/나.md", "다.md", "라", "라/마.md", "바.png"];
const arr = (st) => [...st.sel].sort();

test("그냥 누르기 = 하나만, 기준·초점도 그 줄", () => {
  let st = S.clickSelect(S.emptySel(), order, "다.md");
  st = S.clickSelect(st, order, "가.md");
  assert.deepEqual([...st.sel], ["가.md"]);
  assert.equal(st.anchor, "가.md");
  assert.equal(st.focus, "가.md");
});

test("Ctrl+누르기 = 더하기·빼기", () => {
  let st = S.clickSelect(S.emptySel(), order, "가.md");
  st = S.clickSelect(st, order, "다.md", { ctrl: true });
  st = S.clickSelect(st, order, "바.png", { ctrl: true });
  assert.deepEqual(arr(st), ["가.md", "다.md", "바.png"]);
  st = S.clickSelect(st, order, "다.md", { ctrl: true });
  assert.deepEqual(arr(st), ["가.md", "바.png"]);
});

test("Shift+누르기 = 기준부터 범위(기준은 그대로, 다시 Shift 하면 범위만 바뀜)", () => {
  let st = S.clickSelect(S.emptySel(), order, "가/나.md");
  st = S.clickSelect(st, order, "라/마.md", { shift: true });
  assert.deepEqual([...st.sel], ["가/나.md", "다.md", "라", "라/마.md"]);
  assert.equal(st.anchor, "가/나.md");
  st = S.clickSelect(st, order, "가.md", { shift: true });
  assert.deepEqual([...st.sel], ["가.md", "가/나.md"]);
});

test("Ctrl+Shift+누르기 = 범위 더하기", () => {
  let st = S.clickSelect(S.emptySel(), order, "가.md");
  st = S.clickSelect(st, order, "라", { ctrl: true });
  st = S.clickSelect(st, order, "바.png", { ctrl: true, shift: true });
  assert.deepEqual(arr(st), ["가.md", "라", "라/마.md", "바.png"]);
});

test("키: 위·아래·Home·End, Shift 범위, Ctrl 초점만, Ctrl+Space 켜고 끄기", () => {
  let st = S.keySelect(S.emptySel(), order, "ArrowDown");
  assert.deepEqual([...st.sel], ["가.md"]);
  st = S.keySelect(st, order, "ArrowDown", { shift: true });
  st = S.keySelect(st, order, "ArrowDown", { shift: true });
  assert.deepEqual([...st.sel], ["가.md", "가/나.md", "다.md"]);
  st = S.keySelect(st, order, "ArrowDown", { ctrl: true });
  assert.equal(st.focus, "라");
  assert.deepEqual([...st.sel], ["가.md", "가/나.md", "다.md"]);
  st = S.toggleFocus(st);
  assert.ok(st.sel.has("라"));
  st = S.toggleFocus(st);
  assert.ok(!st.sel.has("라"));
  st = S.keySelect(st, order, "End");
  assert.deepEqual([...st.sel], ["바.png"]);
  st = S.keySelect(st, order, "Home", { shift: true });
  assert.equal(st.sel.size, order.length);
  st = S.keySelect(st, order, "ArrowUp");
  assert.deepEqual([...st.sel], ["가.md"]);
});

test("Ctrl+A·없어진 경로 빼기·옮긴 경로 따라가기", () => {
  let st = S.selectAll(S.emptySel(), order);
  assert.equal(st.sel.size, 6);
  st = S.pruneSel(st, (p) => p !== "바.png", (p) => (p === "다.md" ? "라/다.md" : p));
  assert.ok(!st.sel.has("바.png"));
  assert.ok(st.sel.has("라/다.md"));
});

test("글자 쳐서 찾기: 같은 글자 되풀이는 다음 줄로 돌고, 여러 글자는 앞부분 맞추기", () => {
  const names = { "가.md": "가", "가/나.md": "나", "다.md": "다", "라": "라", "라/마.md": "마", "바.png": "바.png", "x.md": "가방" };
  const o = [...order, "x.md"];
  const nm = (p) => names[p];
  assert.equal(S.typeAhead(o, nm, "가.md", "가"), "x.md");
  assert.equal(S.typeAhead(o, nm, "x.md", "가"), "가.md");
  assert.equal(S.typeAhead(o, nm, "가.md", "가가"), "x.md");
  assert.equal(S.typeAhead(o, nm, "가.md", "가방"), "x.md");
  assert.equal(S.typeAhead(o, nm, null, "다"), "다.md");
  assert.equal(S.typeAhead(o, nm, null, "없"), null);
});

test("사각형 고르기: 겹치는 줄만, Ctrl 이면 원래 고른 것에 더하기", () => {
  const rows = order.map((path, i) => ({ path, left: 0, right: 200, top: i * 30, bottom: i * 30 + 28 }));
  assert.deepEqual([...S.marqueeSelect(rows, { x1: 50, y1: 40, x2: 10, y2: 95 })], ["가/나.md", "다.md", "라"]);
  assert.deepEqual([...S.marqueeSelect(rows, { x1: 300, y1: 0, x2: 400, y2: 200 })], []);
  assert.deepEqual([...S.marqueeSelect(rows, { x1: 0, y1: 150, x2: 5, y2: 160 }, ["가.md"])].sort(), ["가.md", "바.png"]);
});

test("놓을 자리: 위¼ 앞·아래¼ 뒤·가운데 안, 하위 못 갖는 줄은 앞·뒤만", () => {
  assert.equal(S.dropPos(100, 32, 102), "before");
  assert.equal(S.dropPos(100, 32, 116), "inside");
  assert.equal(S.dropPos(100, 32, 130), "after");
  assert.equal(S.dropPos(100, 32, 116, false), "after");
  assert.equal(S.dropPos(100, 32, 110, false), "before");
  const isF = (p) => p === "라";
  assert.equal(S.dropFolder("가.md", isF("가.md"), "inside"), "가");
  assert.equal(S.dropFolder("라", true, "inside"), "라");
  assert.equal(S.dropFolder("라/마.md", false, "before"), "라");
  assert.equal(S.dropFolder("바.png", false, "inside"), "");
  assert.equal(S.dropFolder(null, false, "inside"), "");
});

test("옮기기 계획: 하위에 든 것은 같이 가므로 빼고, 자기 하위·같은 폴더는 건너뜀", () => {
  const isF = (p) => p === "라";
  assert.deepEqual(S.topLevel(["가.md", "가/나.md", "라", "라/마.md", "다.md"], isF), ["가.md", "라", "다.md"]);
  const r = S.planMove(["가.md", "가/나.md", "다.md", "바.png"], "가", { isFolder: isF });
  assert.deepEqual(r.moves, [{ from: "다.md", to: "가/다.md" }, { from: "바.png", to: "가/바.png" }]);
  assert.deepEqual(r.skipped, [{ path: "가.md", why: "self" }]);
  const r2 = S.planMove(["라/마.md"], "라", { isFolder: isF });
  assert.deepEqual(r2.skipped, [{ path: "라/마.md", why: "same" }]);
  const r3 = S.planMove(["라/마.md"], "라", { isFolder: isF, copy: true });
  assert.deepEqual(r3.moves, [{ from: "라/마.md", to: "라/마.md" }]);
  const r4 = S.planMove(["라"], "라/속", { isFolder: isF });
  assert.deepEqual(r4.skipped, [{ path: "라", why: "self" }]);
});

test("되돌리기: 최근 30개, 짝은 거꾸로", () => {
  let st = [];
  for (let i = 0; i < 35; i++) st = S.pushUndo(st, { kind: "move", pairs: [{ from: "a" + i, to: "b" + i }] });
  assert.equal(st.length, 30);
  assert.equal(st[0].pairs[0].from, "a5");
  assert.deepEqual(S.undoPairs({ pairs: [{ from: "a", to: "x/a" }, { from: "b", to: "x/b" }] }), [{ from: "x/b", to: "b" }, { from: "x/a", to: "a" }]);
});

test("Windows 탐색기에서 끌어 온 파일: 놓은 폴더에 베끼고 겹치면 ' 1'", async () => {
  const { MemoryVault, importFiles } = await import(web("vaultfs.js"));
  const v = new MemoryVault();
  await v.writeText("자료/표.csv", "옛것");
  const file = (name, text) => ({ name, arrayBuffer: async () => new TextEncoder().encode(text).buffer });
  const made = await importFiles(v, [file("표.csv", "새것"), file("사진.png", "img")], "자료");
  assert.deepEqual(made, ["자료/표 1.csv", "자료/사진.png"]);
  assert.equal(await v.readText("자료/표.csv"), "옛것");
  assert.equal(await v.readText("자료/표 1.csv"), "새것");
  assert.deepEqual(await importFiles(v, [file("새.txt", "x")], "없던"), ["없던/새.txt"]);
  assert.deepEqual(await importFiles(v, [file("맨위.md", "x")], ""), ["맨위.md"]);
  // 동시에 두 번 끌어 놓아도 같은 빈 이름을 골라 덮어쓰지 않는다
  const bin = (n) => ({ name: "x.md", arrayBuffer: async () => Uint8Array.of(n).buffer });
  const [a, b] = await Promise.all([importFiles(v, [bin(1)], ""), importFiles(v, [bin(2)], "")]);
  assert.deepEqual([a, b], [["x.md"], ["x 1.md"]]);
  assert.deepEqual([[...await v.read("x.md")], [...await v.read("x 1.md")]], [[1], [2]]);
  // 앞 가져오기가 실패해도 다음 가져오기는 돈다
  const bad = { name: "y.md", arrayBuffer: async () => { throw new Error("못 읽음"); } };
  await assert.rejects(importFiles(v, [bad], ""), /못 읽음/);
  assert.deepEqual(await importFiles(v, [bin(3)], ""), ["x 2.md"]);
});

test("writeChunks(메모리·브라우저 볼트): 생산자가 버퍼를 다시 써도 받은 때의 조각대로", async () => {
  const { MemoryVault } = await import(web("vaultfs.js"));
  const v = new MemoryVault();
  async function* g() { const b = Uint8Array.of(1); yield b; b[0] = 2; yield b; }
  await v.writeChunks("x", g());
  assert.deepEqual([...await v.read("x")], [1, 2]);
});

run();
