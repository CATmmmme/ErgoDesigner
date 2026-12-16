// R0714 상태 기억: 시작 때 마지막 볼트를 조용히 다시 열어도 되는지(canResumeVault). 폴더 볼트는 설치형에서 폴더가 읽힐 때만, 아니면 시작 화면
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const gone = new Set();
globalThis.window = { __TAURI__: { core: { invoke: async () => {} }, dialog: { open: async () => { throw new Error("폴더 고르기 창을 띄우면 안 된다"); } }, fs: { stat: async (p) => { if (gone.has(p)) throw new Error("없음 또는 범위 밖"); return { isDirectory: true }; } } } };
const { canResumeVault } = await import(web("vault-tauri.js"));

test("브라우저 안 볼트는 늘 다시 연다", async () => { assert.equal(await canResumeVault({ kind: "idb", id: "v1" }), true); });
test("PC 폴더 볼트는 폴더가 읽힐 때 다시 연다", async () => { assert.equal(await canResumeVault({ kind: "tauri", id: "v2", path: "D:\\노트" }), true); });
test("폴더가 없어졌거나 범위가 풀렸으면 열지 않는다 — 고르기 창도 안 띄운다(시작 화면으로)", async () => {
  gone.add("D:\\사라짐");
  assert.equal(await canResumeVault({ kind: "tauri", id: "v3", path: "D:\\사라짐" }), false);
});
test("기록이 없거나 모르는 종류(걷어낸 fsa)·경로 없는 폴더 볼트는 열지 않는다", async () => {
  assert.equal(await canResumeVault(null), false);
  assert.equal(await canResumeVault({ kind: "fsa", id: "v4" }), false);
  assert.equal(await canResumeVault({ kind: "tauri", id: "v5" }), false);
});
await run();
