// 그림 영역 호스트 시험(imagehost.js): 고르기(대화상자 → image_import / 축소해 image_put)·저장 전 문서 거절·선택식 결과·표시 때 읽기 한 번·＋ 메뉴 켜짐.
// 실행: node --test crates/pad-app/tests/imagehost.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const host = require("../web/imagehost.js");
const kinds = require("../web/kinds.js");
globalThis.padKinds = kinds; // image.js 는 root.padKinds 가 있을 때만 종류를 등록한다
const image = require("../web/regions/image.js");

const PNG = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
const ID = "a".repeat(64);

function setup({ path = "C:/doc/a.odpad", picked = "C:/doc/x.png" } = {}) {
  const calls = [];
  const replies = { dialog_pick: picked, image_import: { asset_id: ID }, image_read: PNG.buffer, image_put: { asset_id: ID }, image_load: PNG.buffer };
  const invoke = async (cmd, args, options) => { calls.push([cmd, args, options]); return replies[cmd]; };
  const shrunk = [];
  const fake = { shrink: async (blob, w, h) => { shrunk.push([blob.type, w, h]); return new Blob([Uint8Array.from([...PNG, 9])], { type: "image/png" }); } };
  const h = host.create(invoke, { getDoc: () => ({ id: "d1", path }), image: fake });
  return { h, calls, replies, shrunk };
}

test("golden: 그림 고르기는 대화상자(그림 확장자) 다음 image_import 로 가고 자산 id 를 돌려준다", async () => {
  const t = setup();
  assert.equal(await t.h.pick({}, null), ID);
  assert.deepEqual(t.calls.map((c) => c[0]), ["dialog_pick", "image_import"]);
  assert.deepEqual(t.calls[0][1].exts, ["png", "jpg", "jpeg", "gif", "webp"]);
  assert.equal(t.calls[0][1].saving, false);
  assert.deepEqual(t.calls[1][1], { id: "d1", path: "C:/doc/x.png" });
});

test("edge: 저장 전 문서는 대화상자를 열기 전에 알림 글로 거절, 취소는 null", async () => {
  const t = setup({ path: null });
  await assert.rejects(t.h.pick({}, null), /먼저 문서를 저장하세요/);
  assert.equal(t.calls.length, 0, "대화상자도 열지 않는다");
  const c = setup({ picked: null });
  assert.equal(await c.h.pick({}, null), null);
  assert.deepEqual(c.calls.map((x) => x[0]), ["dialog_pick"], "취소면 Rust 명령을 부르지 않는다");
});

test("integration: 최대 너비·높이를 적으면 image_read → 축소 → image_put(바이트 본문·x-doc-id 머리글)", async () => {
  const t = setup();
  assert.equal(await t.h.pick({}, { width: 100, height: 50 }), ID);
  assert.deepEqual(t.calls.map((c) => c[0]), ["dialog_pick", "image_read", "image_put"]);
  assert.deepEqual(t.shrunk, [["image/png", 100, 50]]);
  const put = t.calls[2];
  assert.ok(put[1] instanceof Uint8Array && put[1].length === PNG.length + 1);
  assert.deepEqual(put[2], { headers: { "x-doc-id": "d1" } });
});

test("edge: 그림이 아닌 바이트는 읽기·표시에서 거절(형식 판별은 Rust assets::mime 과 같다)", async () => {
  const t = setup();
  t.replies.image_load = new TextEncoder().encode("<svg onload=x>").buffer;
  await assert.rejects(t.h.load({}, ID), /지원하지 않는/);
  assert.equal(host.sniff(Uint8Array.from([0xff, 0xd8, 0xff, 0])), "image/jpeg");
  assert.equal(host.sniff(new TextEncoder().encode("GIF89a")), "image/gif");
  assert.equal(host.sniff(new TextEncoder().encode("RIFF\0\0\0\0WEBP")), "image/webp");
  assert.equal(host.sniff(new TextEncoder().encode("GIF90a")), null);
});

test("edge: 선택식 결과 — 자산 id 면 id, 빈 글·계산 전이면 null, 오류·모양 틀림이면 던짐", async () => {
  assert.equal(host.selectedId({ text: `"${ID}"` }), ID);
  assert.equal(host.selectedId({ text: '""' }), null);
  assert.equal(host.selectedId(null), null);
  assert.throws(() => host.selectedId({ error: "이름 q 가 없습니다" }), /q/);
  assert.throws(() => host.selectedId({ text: '"../x"' }), /자산 id/);
  assert.equal(await setup().h.selected({ result: { text: `"${ID}"` } }), ID);
});

test("edge: 편집이 거절되면(row.edit false) 적용 실패를 던진다", async () => {
  const t = setup();
  await assert.rejects(t.h.apply({ view: { id: "r1" }, edit: async () => false }, {}), /적용하지 못/);
  let sent;
  await t.h.apply({ view: { id: "r1" }, edit: async (op) => { sent = op; return true; } }, { asset_id: ID, alt: "도면", select: "" });
  assert.deepEqual(sent, { op: "kind", kind: "image", region: "r1", spec: { asset_id: ID, alt: "도면", select: "" } });
});

test("integration: 호스트를 이으면 ＋ 메뉴 항목이 켜지고, 같은 자산은 재계산 update 에도 한 번만 읽는다", async () => {
  const item = () => kinds.menuItems().find((m) => m.id === "add-image");
  assert.equal(item().enabled({}), false, "호스트를 잇기 전에는 꺼짐");
  const t = setup();
  const el = () => ({ children: [], style: {}, append(...x) { this.children.push(...x); }, replaceChildren(...x) { this.children = x; }, addEventListener() {}, setAttribute() {} });
  const doc = { createElement: () => el() };
  const row = { body: { ownerDocument: doc, append() {}, }, out: {}, view: { spec: { asset_id: ID, alt: "도면", select: "" } }, result: null };
  Object.assign(row.body, el(), { ownerDocument: doc });
  image.draw(row);
  await row.imageRefresh();
  assert.equal(t.calls.filter((c) => c[0] === "image_load").length, 0, "호스트를 잇기 전에는 읽지 않는다");
  image.connect(t.h);
  await row.imageRefresh();
  await row.imageRefresh();
  assert.equal(t.calls.filter((c) => c[0] === "image_load").length, 1);
  assert.equal(item().enabled(null), false, "열린 문서가 없으면 꺼짐");
  assert.equal(item().enabled({}), true);
});
