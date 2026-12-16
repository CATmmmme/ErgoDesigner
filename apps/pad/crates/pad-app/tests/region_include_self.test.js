// web/regions/include.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_include_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/include.js");
const test = require("node:test"), assert = require("node:assert/strict");
const api = mod;
class Element {
  constructor(tag, document) { Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", disabled: false }); }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  click() { return Promise.all((this.events.click || []).map((fn) => fn({}))); }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document = { createElement(tag) { return new Element(tag, this); } };
const tick = () => new Promise((r) => setImmediate(r));
const find = (n, text) => (n.textContent === text ? n : n.children.map((c) => find(c, text)).find(Boolean));
const setup = ({ spec = { path: "sub/b.odpad", mode: "defs" }, call, edit } = {}) => {
  const calls = [], ops = [];
  const row = {
    view: { id: "n1", kind: "include", spec }, body: document.createElement("div"),
    call: call === null ? undefined : call || (async (name, args) => { calls.push([name, args]); return { status: "ok", mode: "defs", lines: ["x := 1"] }; }),
    edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }),
  };
  api.def.draw(row);
  return { row, s: api.states.get(row), calls, ops };
};

test("edge: 문서 폴더 밖·절대·UNC·드라이브·ADS·끝 점/공백·장치 이름은 입력 단계에서 거절", () => {
  for (const bad of ["../a.odpad", "a/../../b.odpad", "/a.odpad", "//srv/s/a.odpad", "C:/a.odpad", "C:a.odpad", "\\\\srv\\s\\a.odpad", "\\\\?\\C:\\a.odpad", "a\\b.odpad", "a.odpad:s", "a.odpad::$DATA", "a./b.odpad", "a.odpad.", "a.odpad ", "con.odpad", "a/NUL.odpad", "lpt1", "", "  ", "a.txt", "a", "a/./b.odpad", "a//b.odpad", "a\u0000.odpad", `${"a".repeat(260)}.odpad`]) {
    assert.ok(api.checkPath(bad), `거절해야 함: ${JSON.stringify(bad)}`);
  }
  for (const good of ["a.odpad", "sub/dir/b.ODPAD", "한글 폴더/계산.odpad", "com0.odpad", "console.odpad"]) assert.equal(api.checkPath(good), null, good);
  assert.throws(() => api.build({}, "../x.odpad", "defs"));
  assert.throws(() => api.build({}, "x.odpad", "all"));
  // 경로·방식이 그대로면 저장값을 지킨다. 바뀌면 옛 저장값(깨진 것 포함)을 지운다(검토 6).
  assert.deepEqual(api.build({ path: "x.odpad", mode: "values", cached_at: "t", zz: 1 }, "x.odpad", "values"), { path: "x.odpad", mode: "values", cached_at: "t", zz: 1 });
  assert.deepEqual(api.build({ path: "x.odpad", mode: "values", cached_at: { at: "t", values: { x: 5 } }, zz: 1 }, "y.odpad", "values"), { path: "y.odpad", mode: "values", zz: 1 });
  assert.deepEqual(api.build({ path: "x.odpad", mode: "values", cached_at: "t" }, "x.odpad", "defs"), { path: "x.odpad", mode: "defs" });
});

// 검토 11·12: core check_path 와 같은 시험 값(U+FEFF 는 정리하지 않고 U+3000 은 정리한다, 위첨자 장치 이름).
test("edge: 장치 이름 — 위첨자 ¹²³ 거절, 끝 글자 정리는 Rust 와 같은 유니코드 공백", () => {
  for (const bad of ["COM¹.odpad", "com².odpad", "a/LPT³.x.odpad", "lpt¹ .odpad", "CON　.odpad", "NUL .odpad"]) assert.ok(api.checkPath(bad), `거절해야 함: ${JSON.stringify(bad)}`);
  for (const good of ["CON﻿.odpad", "COM¹¹.odpad", "COM⁴.odpad", "COM.odpad"]) assert.equal(api.checkPath(good), null, JSON.stringify(good));
});

test("edge: 적용은 경로 앞뒤 공백을 떼지 않는다 — Rust 가 허용한 경로를 바꾸지 않고, 끝 공백은 Rust 와 같이 거절", async () => {
  const x = setup();
  await tick();
  x.s.path.value = " file.odpad"; // 선행 공백 이름은 Rust 가 허용한다
  await find(x.row.body, "적용").click();
  assert.equal(x.ops.at(-1).spec.path, " file.odpad");
  const before = x.ops.length;
  x.s.path.value = "file.odpad ";
  await find(x.row.body, "적용").click();
  assert.equal(x.ops.length, before);
  assert.match(x.s.status.textContent, /끝이 점·공백/);
});

// 검토 9: 응답을 기다리는 사이 설정이 바뀌면(undo·다른 편집) 낡은 응답은 저장하지 않고, 그 사이 들어온 update 는 잃지 않는다.
test("regression: 낡은 새로고침 응답은 버리고, 읽는 중 들어온 update 는 지금 설정으로 다시 읽는다", async () => {
  const calls = [], ops = [];
  let release;
  const row = {
    view: { id: "n1", kind: "include", spec: { path: "old.odpad", mode: "defs" } }, body: document.createElement("div"),
    call: async (name) => {
      calls.push([name, row.view.spec.path]);
      if (name === "load") return { status: "ok", mode: "defs", lines: [] };
      await new Promise((r) => { release = r; });
      return { status: "ok", mode: "defs", lines: [], spec: { path: "old.odpad", mode: "defs", cached_at: { at: "T", values: {} } } };
    },
    edit: async (op) => { ops.push(op); return true; },
  };
  api.def.draw(row);
  await tick();
  const pending = find(row.body, "새로고침").click();
  await tick();
  row.view.spec = { path: "new.odpad", mode: "defs" }; // 그 사이 설정이 바뀌고 update 가 들어온다(읽는 중이라 무시되지 않고 적어 둔다)
  api.def.update(row);
  release();
  await pending;
  await tick();
  assert.equal(ops.length, 0, "낡은 응답을 저장하면 안 된다");
  assert.deepEqual(calls.at(-1), ["load", "new.odpad"], "지금 설정으로 다시 읽는다");
  assert.equal(api.states.get(row).path.value, "new.odpad");
});

test("regression: 응답 글 — 정의 줄 수·저장값 수·담지 못한 이름·오류·저장값 없음", () => {
  assert.deepEqual(api.describe({ status: "ok", mode: "defs", lines: ["a", "b"] }), ["정의 2줄을 가져왔습니다", false]);
  assert.deepEqual(api.describe({ status: "ok", mode: "values", values: [{}], cached_at: "T", skipped: ["f"] }), ["저장값 1개 (T) · 담지 못한 이름: f", false]);
  assert.deepEqual(api.describe({ status: "error", message: "순환" }), ["순환", true]);
  assert.equal(api.describe({ status: "no_cache" })[1], false);
  assert.equal(api.describe(null)[1], true);
  assert.equal(api.describe({ status: "zz" })[1], true);
});

test("regression: 그릴 때 load 를 부르고, 새로고침은 읽기 → 응답의 본문을 편집 하나로 저장", async () => {
  const calls = [];
  const x = setup({ call: async (name, args) => { calls.push([name, args]); return name === "refresh" ? { status: "ok", mode: "values", values: [], spec: { path: "sub/b.odpad", mode: "values", cached_at: { at: "T", values: {} } } } : { status: "no_cache" }; } });
  await tick();
  assert.deepEqual(calls[0], ["load", { region: "n1" }]);
  await find(x.row.body, "새로고침").click();
  assert.deepEqual(calls.at(-1), ["refresh", { region: "n1" }]);
  assert.equal(x.ops.length, 1);
  assert.deepEqual(x.ops[0], { op: "kind", kind: "include", region: "n1", spec: { path: "sub/b.odpad", mode: "values", cached_at: { at: "T", values: {} } } });
});

test("edge: 오류 응답은 저장하지 않고 그 영역 상태줄에만 알림 / 나쁜 경로 적용은 op 없음", async () => {
  const x = setup({ call: async () => ({ status: "error", message: "문서 폴더 밖을 가리킵니다" }) });
  await tick();
  await find(x.row.body, "새로고침").click();
  assert.equal(x.ops.length, 0);
  assert.equal(x.s.status.textContent, "문서 폴더 밖을 가리킵니다");
  assert.equal(x.s.status.attrs.role, "alert");
  x.s.path.value = "../밖.odpad";
  await find(x.row.body, "적용").click();
  assert.equal(x.ops.length, 0);
  assert.match(x.s.status.textContent, /상위 폴더/);
  x.s.path.value = "ok/in.odpad";
  x.s.mode.value = "values";
  await find(x.row.body, "적용").click();
  assert.deepEqual(x.ops[0].spec, { path: "ok/in.odpad", mode: "values" });
});

test("edge: 연결 없는 화면은 단추를 막고 열기는 호스트 계약이 있을 때만", async () => {
  const x = setup({ call: null, edit: null });
  assert.equal(x.s.refresh.disabled, true);
  assert.equal(x.s.apply.disabled, true);
  assert.equal(x.s.open.disabled, true);
  assert.throws(() => api.connect({}));
  const opened = [];
  api.connect({ open: async (row) => { opened.push(row.view.id); } });
  const y = setup();
  await tick();
  assert.equal(y.s.open.disabled, false);
  assert.equal(y.s.open.hidden, true, ".odpad 포함이면 열기 단추를 숨긴다(판 5단계 — 옛 계산서는 열지 않는다)");
  const z = setup({ spec: { path: "", mode: "defs" } });
  await tick();
  assert.equal(z.s.open.hidden, false, "경로가 비면 .odpad 가 아니니 숨기지 않는다");
  await find(y.row.body, "문서 열기").click();
  assert.deepEqual(opened, ["n1"]);
  api.connect(null);
});

test("regression: 인쇄는 경로·방식·시각만, 입력 칸 없음", () => {
  const box = api.def.print(document, { spec: { path: "a.odpad", mode: "values", cached_at: { at: "T", values: {} } } });
  assert.equal(box.children[0].textContent, "포함: a.odpad · 값 · T");
});

// ---- 외부 참조(W7-11 XR1) ----
const fire = (node, type) => Promise.all((node.events[type] || []).map((fn) => fn({})));
const WATCHED = { path: "b.odpad", mode: "values", xref: { watch: true, poll_s: 5, cache: { at: "T0", hash: "h0", algo: "x" } } };
const refreshed = { status: "ok", mode: "values", values: [{ name: "x", text: "(3e-3 m)" }], spec: { ...WATCHED, cached_at: { at: "T1", values: {} } } };
const ext = (spec, reply) => {
  const calls = [];
  return { ...setup({ spec, call: async (name, args) => { calls.push([name, args]); return typeof reply === "function" ? reply(name, args) : reply; } }), calls };
};

test("edge: 경로·방식을 바꾸면 지문 캐시(xref.cache)도 지운다 — watch·모르는 키는 남기고, 그대로면 전부 지킨다", () => {
  const base = { path: "x.odpad", mode: "values", cached_at: { at: "t", values: {} }, xref: { watch: true, poll_s: 5, cache: { at: "t", hash: "h" } } };
  assert.deepEqual(api.build(base, "y.odpad", "values"), { path: "y.odpad", mode: "values", xref: { watch: true, poll_s: 5 } });
  assert.deepEqual(api.build(base, "x.odpad", "defs"), { path: "x.odpad", mode: "defs", xref: { watch: true, poll_s: 5 } });
  assert.deepEqual(api.build(base, "x.odpad", "values"), base);
  assert.deepEqual(api.build({ path: "x.odpad", mode: "values", xref: 5 }, "y.odpad", "values"), { path: "y.odpad", mode: "values", xref: 5 });
});

test("regression: 자동 갱신 체크는 xref.watch 만 바꾼 본문을 편집 하나로 저장하고(다른 키 보존), 켜면 자동 표지로 한 번 읽는다", async () => {
  const x = ext({ path: "b.odpad", mode: "values", xref: { watch: false, poll_s: 5, cache: { at: "T0", hash: "h0" } } }, refreshed);
  await tick();
  assert.equal(x.s.watch.checked, false);
  x.s.watch.checked = true;
  await fire(x.s.watch, "change");
  assert.deepEqual(x.ops[0], { op: "kind", kind: "include", region: "n1", spec: { path: "b.odpad", mode: "values", xref: { watch: true, poll_s: 5, cache: { at: "T0", hash: "h0" } } } });
  assert.deepEqual(x.calls.at(-1), ["refresh", { region: "n1", auto: true }]);
  assert.equal(x.ops.length, 2, "읽은 결과 저장");
  x.row.view.spec = x.ops[0].spec;
  const calls = x.calls.length;
  x.s.watch.checked = false;
  await fire(x.s.watch, "change");
  assert.equal(x.ops[2].spec.xref.watch, false);
  assert.equal(x.ops[2].spec.xref.poll_s, 5);
  assert.equal(x.calls.length, calls, "끄면 읽지 않는다");
  // 저장 실패면 체크를 되돌리고 알린다.
  const y = ext({ path: "b.odpad", mode: "values" }, refreshed);
  y.row.edit = async () => false;
  y.s.watch.checked = true;
  await fire(y.s.watch, "change");
  assert.equal(y.s.watch.checked, false);
  assert.equal(y.s.status.attrs.role, "alert");
});

test("regression: 원본 변경 알림 → 같은 새로고침 길(auto) → 본문이 있으면 편집 하나, unchanged 면 편집 없음", async () => {
  const x = ext(WATCHED, refreshed);
  await tick();
  assert.equal(api.def.xref(x.row, { state: "changed" }), true);
  await tick(); await tick();
  assert.deepEqual(x.calls.at(-1), ["refresh", { region: "n1", auto: true }]);
  assert.deepEqual(x.ops, [{ op: "kind", kind: "include", region: "n1", spec: refreshed.spec }]);
  const y = ext(WATCHED, { status: "ok", mode: "values", unchanged: true, hash: "h0" });
  await tick();
  api.def.xref(y.row, { state: "changed" });
  await tick(); await tick();
  assert.equal(y.calls.at(-1)[0], "refresh");
  assert.equal(y.ops.length, 0, "시각만 바뀐 저장 — 편집 없음");
  assert.match(y.s.status.textContent, /같습니다/);
});

test("edge: 알림 처리 — 감시를 껐으면 무시, 오류 알림은 그 영역 상태 줄에만, 읽는 중이면 끝난 뒤 한 번", async () => {
  const off = ext({ path: "b.odpad", mode: "values", xref: { watch: false } }, refreshed);
  await tick();
  const before = off.calls.length;
  assert.equal(api.def.xref(off.row, { state: "changed" }), true);
  await tick();
  assert.equal(off.calls.length, before, "watch 꺼짐 — 읽지 않는다");
  assert.equal(api.def.xref({}, { state: "changed" }), false, "그려지지 않은 영역은 호스트가 보관");
  const err = ext(WATCHED, refreshed);
  await tick();
  api.def.xref(err.row, { state: "error", message: "원본 파일을 읽을 수 없습니다: b.odpad" });
  assert.equal(err.s.status.textContent, "원본 파일을 읽을 수 없습니다: b.odpad");
  assert.equal(err.s.status.attrs.role, "alert");
  assert.equal(err.calls.filter((c) => c[0] === "refresh").length, 0);
  let release; let n = 0;
  const slow = ext(WATCHED, async (name) => { if (name === "refresh" && ++n === 1) await new Promise((r) => { release = r; }); return name === "refresh" ? { status: "ok", mode: "values", unchanged: true } : { status: "no_cache" }; });
  await tick();
  api.def.xref(slow.row, { state: "changed" });
  await tick();
  api.def.xref(slow.row, { state: "changed" }); // 읽는 중에 또 옴
  api.def.xref(slow.row, { state: "changed" });
  release();
  await tick(); await tick(); await tick();
  assert.equal(slow.calls.filter((c) => c[0] === "refresh").length, 2, "읽는 중 알림은 끝난 뒤 한 번으로 합친다");
});

test("regression: 원본 이름 단추 — 값·정의 응답에서 이름을 모아 보여 주고, 누르면 이름을 클립보드에 넣는다", async () => {
  const copied = [];
  const nav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  Object.defineProperty(globalThis, "navigator", { value: { clipboard: { writeText: async (t) => { copied.push(t); } } }, configurable: true });
  const names = (n) => n.children.map((b) => b.textContent);
  const v = ext({ path: "b.odpad", mode: "values" }, { status: "ok", mode: "values", values: [{ name: "L", text: "1" }, { name: "σ_y", text: "2" }, { name: "L", text: "3" }] });
  await tick();
  assert.deepEqual(names(v.s.names), ["L", "σ_y"]);
  await v.s.names.children[1].click();
  assert.deepEqual(copied, ["σ_y"]);
  assert.match(v.s.status.textContent, /σ_y/);
  const d = ext({ path: "b.odpad", mode: "defs" }, { status: "ok", mode: "defs", lines: ["f(x) := x^2", "k := 2", "표현식만", " := 3"] });
  await tick();
  assert.deepEqual(names(d.s.names), ["f", "k"]);
  assert.deepEqual(api.namesOf({ status: "ok", mode: "defs", lines: [] }), []);
  // 오류·내용 같음 응답은 있던 목록을 지킨다.
  await find(d.row.body, "새로고침").click();
  assert.deepEqual(names(d.s.names), ["f", "k"]);
  d.row.call = async () => ({ status: "error", message: "깨짐" });
  await find(d.row.body, "새로고침").click();
  assert.deepEqual(names(d.s.names), ["f", "k"]);
  Object.defineProperty(globalThis, "navigator", { value: {}, configurable: true });
  await d.s.names.children[0].click();
  assert.equal(d.s.status.attrs.role, "alert", "클립보드가 없으면 알린다");
  if (nav) Object.defineProperty(globalThis, "navigator", nav); else delete globalThis.navigator;
});

test("regression: 그리기 전에 온 알림(host.pending)이 있으면 첫 읽기를 자동 표지 새로고침으로 한다", async () => {
  const taken = [];
  api.connect({ open: async () => {}, pending: (row) => { taken.push(row.view.id); return { state: "changed" }; } });
  const x = ext(WATCHED, refreshed);
  await tick(); await tick();
  assert.deepEqual(x.calls[0], ["refresh", { region: "n1", auto: true }]);
  assert.deepEqual(taken, ["n1"]);
  assert.throws(() => api.connect({ open: async () => {}, pending: 5 }));
  api.connect(null);
});
