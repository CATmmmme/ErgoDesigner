// web/regions/image.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_image_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/image.js");
const test = require("node:test");
const assert = require("node:assert/strict");
const api = mod;
test("regression: 비율 유지 축소·확대 금지", () => {
  assert.deepEqual(api.fitSize(1600, 800, 400, 400), [400, 200]);
  assert.deepEqual(api.fitSize(30, 60, 400, 400), [30, 60]);
  assert.deepEqual(api.fitSize(1, 900, 1, 1), [1, 1]);
});
test("edge: 0·음수·분수·무한 크기와 경로를 거절", () => {
  for (const n of [0, -1, 0.5, Infinity, NaN]) assert.throws(() => api.fitSize(n, 1, 1, 1));
  for (const id of ["../a", "C:/a", "a:ads", "A".repeat(64)]) assert.equal(api.validId(id), false);
  for (const url of ["file:///C:/x", "https://a/x", "data:image/svg+xml;base64,PHN2Zz4=", "javascript:alert(1)"]) assert.equal(api.safeSrc(url), false);
  assert.equal(api.safeSrc(api.dataURL(new Uint8Array([1, 2, 3]), "image/png")), true);
});
test("regression: 대체 글은 마크업으로 해석하지 않고 인쇄에도 유지", () => {
  const doc = { createElement: (tag) => ({ tag, style: {}, children: [], append(...x) { this.children.push(...x); } }) };
  const fig = api.print(doc, { spec: { alt: '<img onerror="x">' }, image_src: "data:image/png;base64,AQID" });
  assert.equal(fig.children[0].alt, '<img onerror="x">');
  assert.equal(fig.children[0].src, "data:image/png;base64,AQID");
  const fallback = api.print(doc, { spec: { alt: "단면도" }, image_src: "https://x" });
  assert.equal(fallback.children[0].textContent, "단면도");
});
test("regression: PNG 축소와 bitmap 자원 해제", async () => {
  let closed = 0; let size;
  const result = new Blob(["smaller"], { type: "image/png" });
  const platform = { createImageBitmap: async () => ({ width: 100, height: 50, close() { closed++; } }), document: { createElement: () => ({ getContext: () => ({ drawImage(...args) { size = args.slice(3); } }), toBlob(done, mime) { assert.equal(mime, "image/png"); done(result); } }) } };
  assert.equal(await api.shrink(new Blob(["x"], { type: "image/png" }), 20, 20, platform), result);
  assert.deepEqual(size, [20, 10]); assert.equal(closed, 1);
});
test("edge: 축소 오류도 자원을 해제하고 원본은 유지", async () => {
  let closed = false;
  const blob = new Blob(["original"], { type: "image/jpeg" });
  const platform = { createImageBitmap: async () => ({ width: 10, height: 10, close() { closed = true; } }), document: { createElement: () => ({ getContext: () => null }) } };
  await assert.rejects(api.shrink(blob, 1, 1, platform));
  assert.equal(closed, true); assert.equal(await blob.text(), "original");
  await assert.rejects(api.shrink(new Blob(["svg"], { type: "image/svg+xml" }), 1, 1, platform));
  assert.throws(() => api.connect({ pick() {} }));
});
