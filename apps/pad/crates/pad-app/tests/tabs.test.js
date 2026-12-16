// web/tabs.js 시험: 탭·탭 모음 상태(저장·되살림 포함), 명령 막대 넘침 계산, 테마 전환, 키 단축. DOM 이 없는 순수 논리라 node:vm 에서 바로 돈다.
// 실행: node --test crates/pad-app/tests/tabs.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const ctx = { window: {} };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "web", "tabs.js"), "utf8"), ctx);
const T = ctx.window.padTabs;
const plain = (x) => JSON.parse(JSON.stringify(x)); // 다른 realm 객체라 deepEqual 이 되도록 복사

const doc = (id, p = `C:/${id}.odpad`, extra = {}) => ({ id, path: p, title: "", dirty: false, ...extra });
const model = (...ids) => {
  const m = T.create();
  for (const id of ids) m.upsert(doc(id));
  return m;
};
const order = (m) => m.tabs.map((t) => t.id).join("");
// 불변식: 같은 모음의 탭은 이어져 있고, 모든 모음에 탭이 있다.
const checkContiguous = (m) => {
  for (const g of m.groups) {
    const idx = m.tabs.map((t, i) => (t.group === g.id ? i : -1)).filter((i) => i >= 0);
    assert.ok(idx.length > 0, `빈 모음 ${g.id}`);
    assert.equal(idx.at(-1) - idx[0] + 1, idx.length, `모음 ${g.id} 가 끊김: ${order(m)}`);
  }
  for (const t of m.tabs) assert.ok(!t.group || m.group(t.group), "없는 모음을 가리킴");
};

test("탭 이름: 제목, 없으면 파일 이름, 없으면 새 문서(둘째부터 번호)", () => {
  const m = T.create();
  const a = m.upsert(doc("a", "C:/work/보 처짐.odpad"));
  const b = m.upsert(doc("b", "C:/work/x.odpad", { title: "제목" }));
  const c = m.upsert(doc("c", null));
  const d = m.upsert(doc("d", null));
  assert.deepEqual([a, b, c, d].map((t) => m.label(t)), ["보 처짐", "제목", "새 계산서", "새 계산서 2"]);
  m.upsert(doc("c", "C:/saved.odpad")); // 저장하면 파일 이름
  assert.equal(m.label(c), "saved");
});

test("탭 이름: 프로젝트 보드(.odboard)도 확장자를 뗀다", () => {
  const m = T.create();
  const a = m.upsert(doc("a", "C:/work/이송 유닛.odboard"));
  assert.equal(m.label(a), "이송 유닛");
});

test("탭 닫기: 현재 탭이면 오른쪽 이웃, 없으면 왼쪽, 다른 탭이면 현재 그대로", () => {
  const m = model("a", "b", "c");
  m.activate("b");
  assert.equal(m.remove("a"), null);
  assert.equal(m.active, "b");
  assert.equal(m.remove("b"), "c");
  assert.equal(m.active, "c");
  assert.equal(m.remove("c"), null, "마지막 탭을 닫으면 다음 탭이 없다");
  assert.equal(m.active, null);
});

test("탭 모음: 새 모음에 넣기·모음에서 빼기·빈 모음은 사라짐", () => {
  const m = model("a", "b", "c", "d");
  const g = m.newGroup("b");
  m.addToGroup("d", g);
  assert.equal(order(m), "abdc", "모음에 든 탭은 모음 바로 뒤로 모인다");
  assert.deepEqual(plain(m.members(g).map((t) => t.id)), ["b", "d"]);
  m.ungroup("b");
  assert.equal(order(m), "adbc", "빠진 탭은 모음 오른쪽으로 나온다");
  assert.equal(m.tab("b").group, null);
  m.ungroup("d");
  assert.equal(m.groups.length, 0, "탭이 없는 모음은 사라진다");
  checkContiguous(m);
});

test("모음 이름·색 바꾸기: 이름은 40자까지, 없는 색은 무시", () => {
  const m = model("a");
  const g = m.newGroup("a");
  m.rename(g, "기계요소".repeat(20));
  assert.equal(m.group(g).name.length, 40);
  m.recolor(g, "ochre");
  m.recolor(g, "#ff00ff");
  assert.equal(m.group(g).color, "ochre");
});

test("접힌 모음은 현재 탭만 보인다", () => {
  const m = model("a", "b", "c");
  const g = m.newGroup("a");
  m.addToGroup("b", g);
  m.activate("c");
  m.toggle(g);
  const shown = () => plain(m.items().filter((x) => x.tab).map((x) => [x.tab.id, x.hidden]));
  assert.deepEqual(shown(), [["a", true], ["b", true], ["c", false]]);
  assert.equal(m.items()[0].count, 2, "이름표에 탭 수");
  m.activate("a");
  assert.deepEqual(shown(), [["a", false], ["b", true], ["c", false]], "현재 탭은 숨기지 않는다");
});

test("끌어 옮기기: 같은 모음 두 탭 사이면 들어가고 모음 밖 끝이면 나온다", () => {
  const m = model("a", "b", "c", "d");
  const g = m.newGroup("a");
  m.addToGroup("b", g);
  m.move("d", 1); // a [d] b → 모음 가운데
  assert.equal(order(m), "adbc");
  assert.equal(m.tab("d").group, g);
  m.move("d", 3); // a b c [d] → 모음 밖(이웃 c 는 모음 없음, 원래 모음 d 의 이웃 b 도 아님)
  assert.equal(order(m), "abcd");
  assert.equal(m.tab("d").group, null);
  m.move("a", 1); // 모음 안에서 순서만 바꿈: 이웃 b 가 같은 모음이라 남는다
  assert.equal(order(m), "bacd");
  assert.equal(m.tab("a").group, g);
  checkContiguous(m);
});

test("끌어 옮기기: 제자리면 아무것도 바꾸지 않는다", () => {
  const m = model("a", "b", "c");
  const g = m.newGroup("b");
  m.move("b", 1);
  assert.equal(order(m), "abc");
  assert.equal(m.tab("b").group, g);
});

test("아무렇게나 섞어도 모음은 늘 이어져 있다", () => {
  let seed = 7;
  const rnd = (n) => (seed = (seed * 1103515245 + 12345) % 2147483648) % n;
  const m = model("a", "b", "c", "d", "e", "f");
  for (let i = 0; i < 400; i += 1) {
    const id = m.tabs[rnd(m.tabs.length)].id;
    const op = rnd(5);
    if (op === 0) m.newGroup(id);
    else if (op === 1 && m.groups.length) m.addToGroup(id, m.groups[rnd(m.groups.length)].id);
    else if (op === 2) m.ungroup(id);
    else if (op === 3) m.move(id, rnd(m.tabs.length));
    else if (m.tabs.length > 2) m.remove(id);
    else m.upsert(doc(`n${i}`));
    checkContiguous(m);
  }
});

test("상태 저장·되살림: 경로 있는 탭만, 모음 소속·접힘·이름·색·현재 탭·테마가 돌아온다", () => {
  const m = model("a", "b", "c");
  m.upsert(doc("u", null)); // 경로 없는 새 문서는 저장하지 않는다
  const g = m.newGroup("a");
  m.addToGroup("c", g);
  m.rename(g, "기계요소");
  m.recolor(g, "brown");
  m.toggle(g);
  m.activate("b");
  const text = JSON.stringify(m.snapshot());
  const saved = T.parse(text);
  assert.deepEqual(plain(saved.tabs), [{ path: "C:/a.odpad", group: g }, { path: "C:/c.odpad", group: g }, { path: "C:/b.odpad", group: null }]);
  assert.equal(saved.active, "C:/b.odpad");

  // 다시 켠 뒤: 저장된 순서대로 문서가 열리며(id 는 새로 받는다) 모음 소속이 경로로 붙는다.
  const again = T.create(saved);
  for (const [i, t] of saved.tabs.entries()) again.upsert(doc(`x${i}`, t.path));
  assert.deepEqual(plain(again.tabs.map((t) => [t.path, t.group])), [["C:/a.odpad", g], ["C:/c.odpad", g], ["C:/b.odpad", null]]);
  assert.deepEqual(plain(again.group(g)), { id: g, name: "기계요소", color: "brown", collapsed: true });
  const g2 = again.newGroup("x2");
  assert.notEqual(g2, g, "새 모음 id 가 옛 id 와 겹치지 않는다");
});

test("상태 파일이 깨졌거나 이상하면 빈 상태로, 이상한 항목만 버린다", () => {
  const empty = { groups: [], tabs: [], active: null };
  for (const bad of ["", "{", "null", "[]", '{"v":2}', '{"v":1,"tabs":5}']) assert.deepEqual(plain(T.parse(bad)), plain({ ...empty }), bad);
  const s = T.parse(JSON.stringify({ v: 1, theme: "neon", groups: [{ id: "g1", name: 5, color: "pink", collapsed: "yes" }, { id: "g1" }, null], tabs: [{ path: "C:/a.odpad", group: "g9" }, { path: "" }, { path: "C:/a.odpad" }, { path: "C:/b.odpad", group: "g1" }, 3], active: 7 }));
  assert.equal(s.theme, undefined, "옛 파일의 theme 는 읽지 않는다");
  assert.deepEqual(plain(s.groups), [{ id: "g1", name: "", color: "teal", collapsed: false }]);
  assert.deepEqual(plain(s.tabs), [{ path: "C:/a.odpad", group: null }, { path: "C:/b.odpad", group: "g1" }]);
  assert.equal(s.active, null);
});

test("모음 이름표가 접힌 모음의 탭 수를 센다", () => {
  const m = model("a", "b");
  const g = m.newGroup("a");
  m.addToGroup("b", g);
  assert.equal(m.items().filter((x) => x.chip).length, 1);
  assert.equal(m.items()[0].count, 2);
});


// ---- 키 단축 ----
const k = (key, extra = {}) => plain(T.shortcut({ key, ctrlKey: true, altKey: false, metaKey: false, shiftKey: false, ...extra }));
test("키 단축: Ctrl+Tab·Shift·숫자·N O S W, Ctrl 없이나 Alt 가 있으면 무시", () => {
  assert.deepEqual(k("Tab"), { act: "next" });
  assert.deepEqual(k("Tab", { shiftKey: true }), { act: "prev" });
  assert.deepEqual(k("3"), { act: "nth", n: 3 });
  assert.deepEqual(k("9"), { act: "nth", n: 9 });
  assert.deepEqual([k("n"), k("O"), k("s"), k("w")].map((x) => x.act), ["new", "open", "save", "close"]);
  assert.equal(k("0"), null);
  assert.equal(k("w", { shiftKey: true }), null);
  assert.equal(k("w", { altKey: true }), null);
  assert.equal(k("w", { ctrlKey: false }), null);
  assert.equal(k("z"), null, "되돌리기는 app.js 몫");
});

test("탭 돌기: 끝에서 처음으로, 현재 탭이 없으면 처음(뒤로는 끝)", () => {
  assert.equal(T.cycle(["a", "b", "c"], "c", 1), "a");
  assert.equal(T.cycle(["a", "b", "c"], "a", -1), "c");
  assert.equal(T.cycle(["a", "b", "c"], null, 1), "a");
  assert.equal(T.cycle(["a", "b", "c"], null, -1), "c");
  assert.equal(T.cycle([], "a", 1), null);
});

test("검토7 snapshot: activeId 를 주면 그 탭을 현재 탭으로 담고, 안 주면 지금 현재 탭", () => {
  const m = T.create();
  m.upsert({ id: "a", path: "C:/a.odpad", title: "", dirty: false });
  m.upsert({ id: "b", path: "C:/b.odpad", title: "", dirty: false });
  m.activate("b");
  assert.equal(m.snapshot().active, "C:/b.odpad");
  assert.equal(m.snapshot("a").active, "C:/a.odpad");
  assert.equal(m.snapshot("없음").active, null);
});

test("접근성 메뉴 키: Home/End 는 메뉴 항목 위에서만 가로챈다(select·input 은 제 Home/End), ↑↓ 는 돌아가며", () => {
  assert.equal(T.menuStep("Home", 2, 4, true), 0);
  assert.equal(T.menuStep("End", 0, 4, true), 3);
  assert.equal(T.menuStep("Home", 2, 4, false), null, "select 위 Home 은 건드리지 않음");
  assert.equal(T.menuStep("End", 0, 4, false), null);
  assert.equal(T.menuStep("ArrowDown", 3, 4, true), 0);
  assert.equal(T.menuStep("ArrowUp", 0, 4, true), 3);
  assert.equal(T.menuStep("a", 0, 4, true), null);
  assert.equal(T.menuStep("End", 0, 0, true), null);
});
