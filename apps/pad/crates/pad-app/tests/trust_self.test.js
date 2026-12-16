// web/trust.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/trust_self.test.js
const _path = require("node:path");
const mod = require("../web/trust.js");
const WEB_FILE = _path.join(__dirname, "../web/trust.js");
const WEB_DIR = _path.dirname(WEB_FILE);
const { test } = require("node:test");
const assert = require("node:assert/strict");
function fixture(invoke) {
  let def;
  const document = { createElement: () => ({ children: [], append(...xs) { this.children.push(...xs); }, setAttribute() {} }) };
  mod.install({ register(kind, value) { assert.equal(kind, "untrusted_code"); def = value; } }, document, invoke);
  return { def, band: def.band({ view: { document_id: "d1" } }) };
}
test("regression: 승인 버튼은 열린 문서 id 만 보내고 경로는 보내지 않는다", async () => {
  const sent = [];
  const { def, band } = fixture(async (...args) => { sent.push(args); return {}; });
  assert.equal(def.draw(), false);
  assert.deepEqual(def.tools(), []);
  await band.children[0].onclick();
  assert.deepEqual(sent, [["doc_trust", { id: "d1", folder: false }]]);
  assert.match(band.children[2].textContent, /^신뢰했습니다\./);
});
test("edge: 취소하면 신뢰 표시를 붙이지 않고 다시 시도할 수 있다", async () => {
  const { band } = fixture(async () => null);
  await band.children[1].onclick();
  assert.equal(band.children[2].textContent, "");
  assert.equal(band.children[0].disabled, false);
});
test("edge: 저장 실패는 글자로 표시하고 버튼 잠금을 푼다", async () => {
  const { band } = fixture(async () => { throw new Error("저장 실패"); });
  await band.children[0].onclick();
  assert.equal(band.children[2].textContent, "Error: 저장 실패");
  assert.equal(band.children[1].disabled, false);
});
test("regression: 네이티브 초기화 뒤 C2 등록표가 생기면 머리띠를 등록한다", () => {
  const vm = require("node:vm");
  const fs = require("node:fs");
  const window = { document: {}, __TAURI__: { core: { invoke() {} } } };
  vm.runInNewContext(fs.readFileSync(WEB_FILE, "utf8"), { window });
  let kind;
  window.padKinds = { register(name) { kind = name; } };
  assert.equal(kind, "untrusted_code");
  assert.equal(typeof window.padKinds.register, "function");
});
test("edge: 폴더 승인 응답을 기다리는 동안 두 버튼을 잠근다", async () => {
  let finish;
  const { band } = fixture((command, args) => {
    assert.equal(command, "doc_trust");
    assert.equal(args.folder, true);
    return new Promise((resolve) => { finish = resolve; });
  });
  const pending = band.children[1].onclick();
  assert.equal(band.children[0].disabled, true);
  assert.equal(band.children[1].disabled, true);
  finish(null);
  await pending;
  assert.equal(band.children[1].disabled, false);
});
