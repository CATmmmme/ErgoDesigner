// 앱 저장소(IndexedDB)를 한 번 못 열어도 실패를 붙들고 있지 않고 다음 부를 때 다시 연다(갑작스런 종료 대비 M3)
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

let fails = 1, opens = 0;
const fakeDb = { objectStoreNames: { contains: () => true }, transaction: () => ({ objectStore: () => ({ getAllKeys: () => done([]), getAll: () => done([]) }) }) };
function done(result) { const r = { result }; setTimeout(() => r.onsuccess && r.onsuccess()); return r; }
globalThis.indexedDB = {
  open: () => {
    opens++;
    const r = {};
    setTimeout(() => { if (fails-- > 0) { r.error = new Error("프로필이 깨짐"); r.onerror(); } else { r.result = fakeDb; r.onsuccess(); } });
    return r;
  },
};
const { kvAll } = await import(web("storage.js"));

test("처음 열기 실패는 그 호출만 실패, 다음 호출은 다시 열어 성공", async () => {
  await assert.rejects(kvAll("vaults"), /깨짐/);
  assert.deepEqual(await kvAll("vaults"), []);
  assert.equal(opens, 2);
  await kvAll("vaults");
  assert.equal(opens, 2); // 연 뒤에는 같은 연결을 씀
});

await run();
