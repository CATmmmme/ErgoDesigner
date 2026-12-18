// 학술팀 7회 지적(loop7 A4·A6) 재현: stat 권한 오류, JSON 키 __proto__ (A2·A4 동기화 쪽은 동기화를 걷으며 뺐다)
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

let statFail = null;
const disk = new Map([["C:\\v\\n.md", 4]]);
globalThis.window = { __TAURI__: { fs: {
  stat: async (p) => { if (statFail) throw new Error(statFail); if (p === "C:\\v") return { isDirectory: true }; if (!disk.has(p)) throw new Error("os error 2"); return { isDirectory: false, isFile: true, size: disk.get(p), mtime: 1 }; },
  exists: async (p) => { if (statFail) throw new Error(statFail); return p === "C:\\v" || disk.has(p); },
  readDir: async () => [{ name: "n.md", isFile: true }],
} } };
const { TauriVault } = await import(web("vault-tauri.js"));
const { mergeJson } = await import(web("merge3.js"));

test("A4: 없는 파일은 그대로 null", async () => {
  const t = new TauriVault({ id: "x", path: "C:\\v" });
  assert.equal(await t.stat("none.md"), null);
  assert.equal((await t.stat("n.md")).size, 4);
});

test("A6: JSON 키 __proto__ 도 병합 결과에 남는다", () => {
  const j = JSON.stringify;
  const out = JSON.parse(mergeJson(j({ keep: 1 }), j({ ["__proto__"]: { x: 1 }, keep: 1 }), j({ keep: 2 })));
  assert.equal(out.keep, 2); assert.ok(Object.hasOwn(out, "__proto__")); assert.deepEqual(out["__proto__"], { x: 1 });
  // 한쪽에만 있는 키 이름이 Object.prototype 의 것이어도 상속값을 읽지 않는다
  assert.deepEqual(JSON.parse(mergeJson(j({ a: 1 }), j({ a: 1, toString: 3 }), j({ a: 2 }))), { a: 2, toString: 3 });
});

await run();
