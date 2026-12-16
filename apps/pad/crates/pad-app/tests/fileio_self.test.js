// web/fileio.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/fileio_self.test.js
const _path = require("node:path");
const mod = require("../web/fileio.js");
const test = require("node:test");
const assert = require("node:assert/strict");
const { create, usesFiles } = mod;
const tick = () => new Promise((resolve) => setImmediate(resolve));
const ok = (writes = [], updates = []) => ({ status: "ok", reads: 1, writes, updates });
const writing = (status = "approval_needed", extra = {}) => ({ region: "r1", path: "out.txt", status, ...extra });
function fixture(reply = () => ok()) {
  const node = () => ({ children: [], attrs: {}, textContent: "", append(...xs) { this.children.push(...xs); }, replaceChildren(...xs) { this.children = xs; }, setAttribute(k, v) { this.attrs[k] = v; }, addEventListener(k, fn) { this[k] = fn; } });
  const row = { docId: "d1", view: { id: "r1", kind: "math", source: 'writetext("out.txt", "값")' }, body: node(), el: node() };
  let doc = { id: "d1", rows: new Map([["r1", row]]) };
  const calls = [], changes = [], messages = [];
  const api = create({ document: { createElement: node }, getDoc: () => doc,
    invoke: async (cmd, args) => { calls.push([cmd, args]); return reply(cmd, args); },
    land: async (id, update) => changes.push([id, update]), say: (...args) => messages.push(args) });
  api.draw(row);
  return { api, row, calls, changes, messages, doc: () => doc, switch: (value) => { doc = value; },
    box: () => row.el.children.at(-1), sync: () => api.sync(doc) };
}
const textOf = (node) => node.textContent + node.children.map(textOf).join("");
test("regression: 파일 함수 이름 열 개는 식 source 에서만 가린다", () => {
  for (const name of ["readcsv", "readtext", "readjson", "readwav", "readimage", "writecsv", "writetext", "lib", "wasm_call", "py_call"]) assert.equal(usesFiles({ kind: "math", source: `${name} ("a")` }), true);
  for (const source of ["readcsv", "myreadcsv(1)", "library(1)", "x := 2"]) assert.equal(usesFiles({ kind: "math", source }), false);
  assert.equal(usesFiles({ kind: "text", source: 'readcsv("a")' }), false);
});
test("regression: 파일 함수가 없으면 명령을 안 보내고 파일 식이면 한 번 보낸다", async () => {
  const x = fixture();
  x.row.view.source = "x := 1";
  await x.sync();
  assert.equal(x.calls.length, 0);
  x.row.view.source = 'lib("표", "행")';
  await x.sync();
  assert.deepEqual(x.calls, [["files_sync", { id: "d1" }]]);
});
test("regression: 진행 중 두 번 더 청하면 끝난 뒤 한 번만 더 돈다", async () => {
  let release;
  let count = 0;
  const x = fixture(() => ++count === 1 ? new Promise((resolve) => { release = resolve; }) : ok());
  const pending = x.sync();
  await tick();
  x.sync(); x.sync();
  assert.equal(count, 1);
  release(ok());
  await pending;
  assert.equal(count, 2);
});
test("edge: untrusted 는 갱신·상태 줄·전역 글을 바꾸지 않는다", async () => {
  let trusted = true;
  const x = fixture(() => trusted ? ok([writing()]) : { status: "untrusted", writes: [writing("error")], updates: [1] });
  await x.sync();
  const before = textOf(x.box());
  trusted = false;
  await x.sync();
  assert.equal(textOf(x.box()), before);
  assert.deepEqual(x.changes, []);
  assert.deepEqual(x.messages, []);
});
test("regression: 승인 필요 → 단추 → 승인 → 새로고침, 다음 읽기에서 쓴 표시를 지운다", async () => {
  let count = 0;
  const x = fixture((cmd) => cmd === "files_approve_write" ? "C:/out.txt" : ok(++count === 1 ? [writing()] : count === 2 ? [writing("written")] : []));
  await x.sync();
  assert.equal(x.calls.length, 1, "자동 승인 대화상자는 없다");
  const status = x.box().children[1];
  assert.equal(status.attrs.role, "status");
  const allow = status.children[0].children[1];
  assert.equal(allow.type, "button");
  assert.equal(allow.attrs["aria-label"], "out.txt 쓰기 승인…");
  await allow.click();
  assert.deepEqual(x.calls[1], ["files_approve_write", { id: "d1", path: "out.txt" }]);
  assert.match(textOf(x.box()), /파일에 썼습니다: out.txt/);
  await x.box().children[0].click();
  assert.doesNotMatch(textOf(x.box()), /파일에 썼습니다/);
});
test("edge: 승인 취소 null 은 새로 읽지 않고 승인 필요 상태를 남긴다", async () => {
  const x = fixture((cmd) => cmd === "files_sync" ? ok([writing()]) : null);
  await x.sync();
  await x.box().children[1].children[0].children[1].click();
  assert.equal(x.calls.filter(([cmd]) => cmd === "files_sync").length, 1);
  assert.match(textOf(x.box()), /쓰기 승인 필요: out.txt/);
});
test("edge: 승인 오류는 그 영역과 say 에 보이고 중복 단추는 승인 하나만 보낸다", async () => {
  let reject;
  const x = fixture((cmd) => cmd === "files_sync" ? ok([writing()]) : new Promise((_, fail) => { reject = fail; }));
  await x.sync();
  const allow = x.box().children[1].children[0].children[1];
  const pending = allow.click();
  await allow.click();
  assert.equal(x.calls.length, 2);
  assert.equal(x.box().children[1].children[0].children[1].disabled, true);
  reject(Error("경로가 다릅니다"));
  await pending;
  assert.match(textOf(x.box()), /경로가 다릅니다/);
  assert.equal(x.messages[0][1], true);
});
test("edge: 다른 문서로 옮긴 뒤 온 응답과 승인 결과는 버린다", async () => {
  let release;
  const x = fixture(() => new Promise((resolve) => { release = resolve; }));
  const pending = x.sync();
  await tick();
  x.switch({ id: "d2", rows: new Map() });
  release(ok([writing()], [1]));
  await pending;
  assert.deepEqual(x.changes, []);
  assert.doesNotMatch(textOf(x.box()), /승인 필요/);
  const y = fixture((cmd) => cmd === "files_sync" ? ok([writing()]) : new Promise((resolve) => { release = resolve; }));
  await y.sync();
  const approving = y.box().children[1].children[0].children[1].click();
  y.switch({ id: "d2", rows: new Map() });
  release("C:/out.txt");
  await approving;
  assert.equal(y.calls.length, 2);
});
test("regression: updates 는 순서대로 반영하고 안 그린 영역의 마지막 상태도 나중에 그린다", async () => {
  const x = fixture(() => ok([writing("error", { message: "이미 있는 파일입니다" })], [1, 2]));
  x.row.materialized = false;
  await x.sync();
  assert.deepEqual(x.changes, [["d1", 1], ["d1", 2]]);
  x.row.materialized = true;
  x.row.body = {};
  x.row.el.children = [];
  x.api.draw(x.row);
  assert.match(textOf(x.box()), /이미 있는 파일입니다/);
  x.row.view.source = "x := 1";
  x.api.draw(x.row);
  assert.equal(x.box().hidden, true);
});
test("edge: 새로고침 명령 오류는 say 로 알리고 다음 요청은 다시 보낸다", async () => {
  const x = fixture(() => { throw Error("읽기 실패"); });
  await x.sync(); await x.sync();
  assert.equal(x.calls.length, 2);
  assert.deepEqual(x.messages, [["Error: 읽기 실패", true], ["Error: 읽기 실패", true]]);
});
