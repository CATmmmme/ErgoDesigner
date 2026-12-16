// R0524: 브라우저 저장소 볼트는 탭 하나만 쓴다(navigator.locks). 잠금 관리자·IndexedDB 는 가짜.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 가짜 Web Locks: 이름마다 독점 하나, ifAvailable 이면 못 잡을 때 cb(null), 아니면 줄 서기
function fakeLocks() {
  const held = new Set(), waiting = new Map();
  const grant = async (name, cb) => {
    held.add(name);
    try { return await cb({ name }); }
    finally {
      held.delete(name);
      const q = waiting.get(name);
      if (q && q.length) { const [c, res, rej] = q.shift(); grant(name, c).then(res, rej); }
    }
  };
  return {
    held,
    request(name, opts, cb) {
      if (typeof opts === "function") { cb = opts; opts = {}; }
      if (!held.has(name)) return grant(name, cb);
      if (opts.ifAvailable) return Promise.resolve().then(() => cb(null));
      return new Promise((res, rej) => { if (!waiting.has(name)) waiting.set(name, []); waiting.get(name).push([cb, res, rej]); });
    },
  };
}
const setNavigator = (v) => Object.defineProperty(globalThis, "navigator", { value: v, configurable: true, writable: true });

// 가짜 IndexedDB: 볼트 DB 마다 Map 하나(탭끼리 같은 저장소를 본다)
const dbs = new Map();
const fakeDb = (d) => ({
  transaction() {
    const t = { objectStore: () => ({ put: (x, k) => d.set(k, x), delete: (k) => d.delete(k), getAll: () => { const r = {}; setImmediate(() => { r.result = [...d.values()]; r.onsuccess(); }); return r; } }) };
    queueMicrotask(() => t.oncomplete && t.oncomplete());
    return t;
  },
});
globalThis.indexedDB = { open: (name) => { const r = {}; if (!dbs.has(name)) dbs.set(name, new Map()); setImmediate(() => { r.result = fakeDb(dbs.get(name)); r.onsuccess(); }); return r; } };

const { IdbVault } = await import(web("storage.js"));
const tick = () => new Promise((r) => setImmediate(r));

test("첫 탭은 쓰기, 둘째 탭은 읽기 전용 — 쓰기 메서드 모두 거부하고 저장소는 그대로", async () => {
  const locks = fakeLocks(); setNavigator({ locks });
  const a = await new IdbVault("v1", "볼트").open();
  await a.writeText("노트.md", "첫 탭");
  const b = await new IdbVault("v1", "볼트").open();
  assert.equal(a.readOnly, undefined);
  assert.equal(b.readOnly, true);
  assert.equal(await b.readText("노트.md"), "첫 탭", "읽기는 됨");
  for (const call of [() => b.writeText("노트.md", "둘째 탭"), () => b.mkdir("폴더"), () => b.remove("노트.md"), () => b.rename("노트.md", "새.md"), () => b.trash("노트.md")])
    await assert.rejects(call(), /다른 탭에서 열려 있어 읽기 전용입니다/);
  const d = dbs.get("odyssey-notes-vault-v1");
  assert.deepEqual([...d.keys()], ["노트.md"]);
  assert.equal(new TextDecoder().decode(d.get("노트.md").data), "첫 탭");
  await a.writeText("노트.md", "첫 탭 계속");
  assert.equal(new TextDecoder().decode(d.get("노트.md").data), "첫 탭 계속", "첫 탭은 계속 씀");
  a.close();
});

test("다른 볼트는 서로 막지 않음", async () => {
  setNavigator({ locks: fakeLocks() });
  const a = await new IdbVault("v2", "가").open(), b = await new IdbVault("v3", "나").open();
  assert.ok(!a.readOnly && !b.readOnly);
  a.close(); b.close();
});

test("첫 탭이 잠금을 놓으면 읽기 전용 탭의 freed 가 풀리고(승격은 안 함), 새로 연 탭은 쓰기", async () => {
  const locks = fakeLocks(); setNavigator({ locks });
  const a = await new IdbVault("v4", "볼트").open();
  const b = await new IdbVault("v4", "볼트").open();
  let freed = false; b.freed.then(() => { freed = true; });
  await tick();
  assert.equal(freed, false, "쥐고 있는 동안은 안 풀림");
  a.close(); // 탭 닫힘과 같음
  await tick();
  assert.equal(freed, true);
  assert.equal(b.readOnly, true, "자동 승격 없음 — 새로고침 안내만");
  const c = await new IdbVault("v4", "볼트").open(); // 새로고침
  assert.ok(!c.readOnly);
  await c.writeText("x.md", "쓰기");
  c.close();
});

test("같은 탭에서 close 뒤 같은 볼트를 다시 열면 쓰기(시작 화면에서 다시 열기)", async () => {
  setNavigator({ locks: fakeLocks() });
  const a = await new IdbVault("v5", "볼트").open();
  a.close();
  const again = await new IdbVault("v5", "볼트").open();
  assert.ok(!again.readOnly);
  again.close();
});

test("navigator.locks 가 없으면 예전처럼 두 탭 다 쓰기", async () => {
  setNavigator({});
  const a = await new IdbVault("v6", "볼트").open(), b = await new IdbVault("v6", "볼트").open();
  assert.ok(!a.readOnly && !b.readOnly);
  await b.writeText("n.md", "둘째");
  assert.equal(await b.readText("n.md"), "둘째");
  a.close(); b.close(); // 잠금이 없어도 close 는 안전
});

test("잠금 요청이 실패하면 open 도 실패(조용히 쓰기로 열지 않음)", async () => {
  setNavigator({ locks: { request: () => Promise.reject(new Error("SecurityError")) } });
  await assert.rejects(new IdbVault("v7", "볼트").open(), /SecurityError/);
});

await run();
