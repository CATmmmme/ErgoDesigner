// 최적화 3건(R0507 6·7·8)이 동작을 바꾸지 않는지: 언급 캐시 = 새로 센 값, 감시 묶음 = 해석기 1회·같은 색인, 스냅샷 최신 찾기 = 옛 정렬 선택
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// ---------- 합성 IndexedDB(판 올림·색인·prevunique 커서만) ----------
const cmp = (a, b) => {
  if (Array.isArray(a)) { for (let i = 0; i < Math.min(a.length, b.length); i++) { const c = cmp(a[i], b[i]); if (c) return c; } return a.length - b.length; }
  return a < b ? -1 : a > b ? 1 : 0;
};
const keyOf = (v, kp) => (Array.isArray(kp) ? kp.map((k) => v[k]) : v[kp]);
const later = (fn) => { const r = {}; setImmediate(() => { try { r.result = fn(); r.onsuccess?.(); } catch (e) { r.error = e; r.onerror?.(); } }); return r; };
const dbs = new Map(); // 이름 → {version, stores: Map(이름 → {rows: Map(키 → 값), next, indexes: Map(이름 → keyPath)})}
function storeApi(s) {
  return {
    indexNames: { contains: (n) => s.indexes.has(n) },
    createIndex: (n, kp) => s.indexes.set(n, kp),
    add: (v) => later(() => { const k = s.next++; s.rows.set(k, structuredClone(v)); return k; }),
    index(n) {
      if (!s.indexes.has(n)) throw Object.assign(new Error(`색인 없음: ${n}`), { name: "NotFoundError" });
      const kp = s.indexes.get(n);
      const rows = (range) => [...s.rows].map(([pk, v]) => ({ pk, v, key: keyOf(v, kp) }))
        .filter((x) => cmp(x.key, range.lower) >= 0 && cmp(x.key, range.upper) <= 0)
        .sort((a, b) => cmp(a.key, b.key) || a.pk - b.pk);
      return {
        getAll: (range) => later(() => rows(range).map((x) => structuredClone(x.v))),
        openCursor: (range, dir) => later(() => {
          assert.equal(dir, "prevunique");
          const all = rows(range);
          if (!all.length) return null;
          const top = all.at(-1).key, first = all.find((x) => !cmp(x.key, top)); // 같은 키면 가장 낮은 기본 키
          return { value: structuredClone(first.v), primaryKey: first.pk };
        }),
      };
    },
  };
}
function conn(d) {
  return {
    objectStoreNames: { contains: (n) => d.stores.has(n) },
    createObjectStore: (n) => { const s = { rows: new Map(), next: 1, indexes: new Map() }; d.stores.set(n, s); return storeApi(s); },
    transaction(name) {
      const tx = { objectStore: (n) => storeApi(d.stores.get(n)), abort() {} };
      setImmediate(() => setImmediate(() => tx.oncomplete?.()));
      return tx;
    },
  };
}
globalThis.IDBKeyRange = { only: (v) => ({ lower: v, upper: v }), bound: (lower, upper) => ({ lower, upper }) };
globalThis.indexedDB = {
  open(name, ver) {
    const r = {};
    setImmediate(() => {
      let d = dbs.get(name);
      if (!d) dbs.set(name, (d = { version: 0, stores: new Map() }));
      r.result = conn(d);
      if (d.version < ver) { r.transaction = { objectStore: (n) => storeApi(d.stores.get(n)) }; r.onupgradeneeded?.(); d.version = ver; }
      r.onsuccess();
    });
    return r;
  },
};

// 판 1 앱이 만든 DB(색인 두 개, 스냅샷 있음)를 미리 둔다
const v1 = { version: 1, stores: new Map() };
for (const n of ["vaults", "keys", "sync", "kv"]) v1.stores.set(n, { rows: new Map(), next: 1, indexes: new Map() });
const snapStore = { rows: new Map(), next: 1, indexes: new Map([["vaultPath", ["vault", "path"]], ["time", "time"]]) };
v1.stores.set("snapshots", snapStore);
const put = (vault, path, time, text) => snapStore.rows.set(snapStore.next++, { vault, path, time, text });
put("v", "a.md", 1000, "옛 글");
dbs.set("odyssey-notes", v1);

const { addSnapshot, listSnapshots, SNAP_EVERY_MS } = await import(web("storage.js"));
const realNow = Date.now;

test("7 판 1 DB 를 판 2 로 열면 스냅샷은 그대로, [vault,path,time] 색인이 생김", async () => {
  Date.now = () => 1000 + SNAP_EVERY_MS + 1;
  try { assert.equal(await addSnapshot("v", "a.md", "새 글"), true); } finally { Date.now = realNow; }
  assert.equal(v1.version, 2);
  assert.deepEqual(snapStore.indexes.get("vaultPathTime"), ["vault", "path", "time"]);
  assert.deepEqual((await listSnapshots("v", "a.md")).map((s) => s.text), ["새 글", "옛 글"]);
});

// 옛 판의 판단: 모두 읽어 시각 내림차순(안정 정렬) 첫째와 비교
const oldDecide = (rows, vault, path, text, force, now) => {
  const last = rows.filter((r) => r.vault === vault && r.path === path).sort((a, b) => b.time - a.time)[0];
  if (!force && last && now - last.time < SNAP_EVERY_MS) return false;
  return !(last && last.text === text);
};

test("7 같은 시각 여러 개·force·본문 비교: 옛 정렬 선택과 결과가 같음(무작위 400회)", async () => {
  let seed = 7;
  const rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed % n; };
  const texts = ["가", "나", "다"];
  for (let round = 0; round < 400; round++) {
    snapStore.rows.clear();
    const count = rnd(5);
    for (let i = 0; i < count; i++) put("v", rnd(2) ? "a.md" : "b.md", 1000 + rnd(3) * 100, texts[rnd(3)]); // 시각 3가지 → 같은 시각이 잦다
    put("w", "a.md", 9999, texts[rnd(3)]); // 다른 볼트는 섞이지 않아야
    const rows = [...snapStore.rows.values()].map((r) => ({ ...r }));
    const text = texts[rnd(3)], force = !!rnd(2), now = 1000 + rnd(2) * SNAP_EVERY_MS + 150;
    const want = oldDecide(rows, "v", "a.md", text, force, now);
    Date.now = () => now;
    try { assert.equal(await addSnapshot("v", "a.md", text, force), want, JSON.stringify({ rows, text, force, now })); } finally { Date.now = realNow; }
  }
});

test("7 같은 시각 두 개면 먼저 넣은 것과 비교(force)", async () => {
  snapStore.rows.clear();
  put("v", "a.md", 500, "먼저");
  put("v", "a.md", 500, "나중");
  assert.equal(await addSnapshot("v", "a.md", "먼저", true), false);
  snapStore.rows.clear();
  put("v", "a.md", 500, "먼저");
  put("v", "a.md", 500, "나중");
  assert.equal(await addSnapshot("v", "a.md", "나중", true), true);
});

// ---------- 6·8 색인 ----------
const { VaultIndex } = await import(web("vaultindex.js"));
const file = (path) => ({ path, kind: "file", mtime: 1, size: 1 });
const snapshot = (ix) => ({
  files: [...ix.files.keys()].sort(),
  notes: [...ix.notes.keys()].sort(),
  links: [...ix.notes.keys()].sort().map((p) => ix.links(p).map((l) => l.resolved)),
  back: [...ix.files.keys()].sort().map((p) => ix.backlinks(p).map((b) => b.source)),
});

test("8 감시 묶음 반영: 새 파일 20개·삭제 3개에 해석기 1회, 최종 색인은 하나씩 반영과 같음", () => {
  const make = () => {
    const ix = new VaultIndex();
    ix.setFiles(["a.md", "b.md", "c.md", "d.md"].map(file));
    for (const p of ["a.md", "b.md", "c.md"]) ix.setNote(p, `[[n3]] [[d]] [[${p === "a.md" ? "b" : "a"}]]`);
    ix.backlinks("a.md"); // 역링크를 만든 상태에서 시작
    return ix;
  };
  const up = Array.from({ length: 20 }, (_, i) => file(`new/n${i}.md`)).concat([file("a.md")]), gone = ["b.md", "d.md", "없는.md"];
  const one = make();
  for (const p of gone) one.removeFile(p);
  for (const f of up) one.addFile(f);
  const many = make();
  let calls = 0;
  const orig = many._refreshResolver;
  many._refreshResolver = function () { calls++; return orig.call(this); };
  many.applyFiles(up, gone);
  assert.equal(calls, 1);
  assert.deepEqual(snapshot(many), snapshot(one));
  calls = 0;
  many.applyFiles([file("a.md")], []); // 이미 있는 파일만이면 다시 만들지 않음(옛 addFile 과 같음)
  assert.equal(calls, 0);
});

test("6 언급 캐시: 본문·별칭·경로 변경과 삭제 뒤에도 캐시 없는 새 색인 계산과 같음", () => {
  const notes = new Map([
    ["회의.md", "---\naliases: [미팅]\n---\n회의 노트"],
    ["a.md", "회의 내용 `회의 코드` [[회의]] 미팅도"],
    ["b.md", "아무것도 없음"],
    ["f/c.md", "회의록 말고 회의 하나"],
  ]);
  const ix = new VaultIndex();
  const build = () => { const f = new VaultIndex(); f.setFiles([...notes.keys()].map(file)); for (const [p, t] of notes) f.setNote(p, t); return f; };
  ix.setFiles([...notes.keys()].map(file));
  for (const [p, t] of notes) ix.setNote(p, t);
  const same = (target) => assert.deepEqual(ix.unlinkedMentions(target), build().unlinkedMentions(target), target);
  same("회의.md"); same("회의.md"); same("a.md");
  notes.set("b.md", "이제 회의 언급"); ix.setNote("b.md", notes.get("b.md")); same("회의.md"); // 본문 변경
  notes.set("회의.md", "---\naliases: [모임]\n---\n회의 노트"); ix.setNote("회의.md", notes.get("회의.md")); notes.set("a.md", "모임 회의"); ix.setNote("a.md", notes.get("a.md")); same("회의.md"); // 별칭 변경
  notes.delete("f/c.md"); ix.removeFile("f/c.md"); same("회의.md"); // 삭제
  notes.set("g/c.md", "회의 둘 회의"); ix.addFile(file("g/c.md")); ix.setNote("g/c.md", notes.get("g/c.md")); same("회의.md"); // 경로 변경(옮김)
  notes.set("모임.md", notes.get("회의.md")); notes.delete("회의.md"); ix.removeFile("회의.md"); ix.addFile(file("모임.md")); ix.setNote("모임.md", notes.get("모임.md")); same("모임.md"); // 대상 이름 변경
  for (let i = 0; i < 12; i++) ix.unlinkedMentions(`t${i}.md`); // 노트당 8개 상한을 넘겨도
  same("모임.md");
});

await run();
