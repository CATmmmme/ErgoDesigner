// 브라우저 저장소: 볼트 목록·키·동기화 상태·스냅샷(IndexedDB, 설치형 앱도 씀), 브라우저 저장소 볼트 어댑터(IdbVault).
import { MemoryVault, parentOf } from "./vaultfs.js";
import { commitWrite } from "./idb-commit.js";

const META_DB = "odyssey-notes"; // 옛 이름 — 기존 자료 호환(R0656): 브라우저 저장소 DB 이름(이 이름과 "odyssey-notes-vault-<id>")은 바꾸면 저장한 볼트가 안 보인다
const META_VER = 2; // 2: 스냅샷 [vault,path,time] 색인(최신 한 개만 찾기)

function req(r) {
  return new Promise((res, rej) => { r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); });
}

let metaDbP = null;
export function metaDb() {
  if (!metaDbP) metaDbP = new Promise((res, rej) => {
    const r = indexedDB.open(META_DB, META_VER);
    r.onupgradeneeded = () => {
      const db = r.result;
      for (const s of ["vaults", "keys", "sync", "kv"]) if (!db.objectStoreNames.contains(s)) db.createObjectStore(s);
      if (!db.objectStoreNames.contains("snapshots")) {
        const st = db.createObjectStore("snapshots", { autoIncrement: true });
        st.createIndex("vaultPath", ["vault", "path"]);
        st.createIndex("time", "time");
      }
      const snaps = r.transaction.objectStore("snapshots"); // 판 1 DB 는 기존 스냅샷을 둔 채 색인만 더한다
      if (!snaps.indexNames.contains("vaultPathTime")) snaps.createIndex("vaultPathTime", ["vault", "path", "time"]);
    };
    // 다른 탭이 새 판으로 열려 하면 닫아 비켜 준다 — 안 닫으면 그 탭의 판 올림이 이 탭이 닫힐 때까지 멈춘다
    r.onsuccess = () => { const db = r.result; db.onversionchange = () => { db.close(); metaDbP = null; }; res(db); };
    r.onerror = () => { metaDbP = null; rej(r.error); }; // 실패를 붙들고 있지 않게 — 다음 부를 때 다시 연다
  });
  return metaDbP;
}

export async function kvGet(store, key) {
  const db = await metaDb();
  return req(db.transaction(store).objectStore(store).get(key));
}
export async function kvSet(store, key, value) {
  const db = await metaDb();
  return commitWrite(db, store, (st) => st.put(value, key));
}
export async function kvDel(store, key) {
  const db = await metaDb();
  return commitWrite(db, store, (st) => st.delete(key));
}
export async function kvAll(store) {
  const db = await metaDb();
  const st = db.transaction(store).objectStore(store);
  const [keys, vals] = await Promise.all([req(st.getAllKeys()), req(st.getAll())]);
  return keys.map((k, i) => [k, vals[i]]);
}

// ---------- 로컬 스냅샷(파일 복구) ----------
export const SNAP_EVERY_MS = 5 * 60 * 1000;
export const SNAP_KEEP_MS = 7 * 24 * 3600 * 1000;

export async function addSnapshot(vaultId, path, text, force = false) {
  const db = await metaDb();
  // prevunique: 가장 늦은 시각, 같은 시각이면 먼저 넣은 것(낮은 키) — listSnapshots()[0] 과 같은 선택
  const idx = db.transaction("snapshots").objectStore("snapshots").index("vaultPathTime");
  const cur = await req(idx.openCursor(IDBKeyRange.bound([vaultId, path, -Infinity], [vaultId, path, Infinity]), "prevunique"));
  const last = cur ? cur.value : undefined;
  if (!force && last && Date.now() - last.time < SNAP_EVERY_MS) return false;
  if (last && last.text === text) return false;
  await commitWrite(db, "snapshots", (st) => st.add({ vault: vaultId, path, time: Date.now(), text }));
  return true;
}

export async function listSnapshots(vaultId, path) {
  const db = await metaDb();
  const idx = db.transaction("snapshots").objectStore("snapshots").index("vaultPath");
  const vals = await req(idx.getAll(IDBKeyRange.only([vaultId, path])));
  return vals.sort((a, b) => b.time - a.time);
}

export async function pruneSnapshots() {
  const db = await metaDb();
  const st = db.transaction("snapshots", "readwrite").objectStore("snapshots");
  const keys = await req(st.index("time").getAllKeys(IDBKeyRange.upperBound(Date.now() - SNAP_KEEP_MS)));
  for (const k of keys) st.delete(k);
  return keys.length;
}

// ---------- 브라우저 저장소 볼트 ----------
export class IdbVault extends MemoryVault {
  constructor(id, name) {
    super(name);
    this.id = id;
    this.kind = "idb";
    this.db = null;
  }

  async open() {
    this.db = await new Promise((res, rej) => {
      const r = indexedDB.open("odyssey-notes-vault-" + this.id, 1);
      r.onupgradeneeded = () => r.result.createObjectStore("entries");
      r.onsuccess = () => res(r.result);
      r.onerror = () => rej(r.error);
    });
    const st = this.db.transaction("entries").objectStore("entries");
    const vals = await req(st.getAll());
    for (const v of vals) {
      if (v.kind === "folder") this.folders.add(v.path);
      else this.files.set(v.path, { data: new Uint8Array(v.data), mtime: v.mtime });
    }
    await this._lock();
    return this;
  }

  // 여러 탭이 같은 볼트를 쓰면 메모리 복사본끼리 덮어쓴다(R0524) — 볼트마다 잠금 하나, 못 잡은 탭은 읽기 전용.
  // 읽기 전용 탭의 this.freed 는 쓰던 탭이 잠금을 놓으면 풀린다(자동 승격은 안 함 — 새로고침 안내만).
  _lock() {
    const locks = globalThis.navigator?.locks;
    if (!locks) return; // 잠금 API 가 없으면 예전처럼 늘 쓰기
    const name = "odyssey-notes-vault-" + this.id;
    return new Promise((res, rej) => {
      locks.request(name, { ifAvailable: true }, (lock) => {
        if (!lock) { this.readOnly = true; this.freed = locks.request(name, () => {}); res(); return; }
        res();
        return new Promise((r) => { this._unlock = r; }); // 탭이 닫히거나 close() 까지 쥔다
      }).catch(rej);
    });
  }
  /** 다른 볼트로 옮길 때 쓰기 잠금을 놓는다 */
  close() { this._unlock?.(); }

  // 메모리 복사본에서 변경을 계산하고 DB가 확정된 뒤에만 공개한다. 동시 변경도 차례대로 처리한다.
  _change(method, args) {
    if (this.readOnly) return Promise.reject(new Error("다른 탭에서 열려 있어 읽기 전용입니다."));
    const run = (this._changing || Promise.resolve()).catch(() => {}).then(async () => {
      const next = new MemoryVault(this.name);
      next.files = new Map(this.files); next.folders = new Set(this.folders); next.clock = this.clock;
      next._persist = (p, folder) => this._persist(p, folder, next);
      next._forget = (paths) => this._forget(paths);
      next._moved = (pairs) => this._moved(pairs, next);
      await MemoryVault.prototype[method].apply(next, args);
      this.files = next.files; this.folders = next.folders;
    });
    this._changing = run;
    return run;
  }
  write(...args) { return this._change("write", args); }
  mkdir(...args) { return this._change("mkdir", args); }
  remove(...args) { return this._change("remove", args); }
  rename(...args) { return this._change("rename", args); }

  async _persist(p, folder = false, next = this) {
    return commitWrite(this.db, "entries", (st) => {
      let d = parentOf(folder ? p + "/x" : p);
      while (d) { st.put({ path: d, kind: "folder" }, d); d = parentOf(d); }
      if (folder) st.put({ path: p, kind: "folder" }, p);
      else { const f = next.files.get(p); st.put({ path: p, kind: "file", data: f.data, mtime: f.mtime }, p); }
    });
  }

  async _forget(paths) {
    return commitWrite(this.db, "entries", (st) => {
      for (const p of paths) st.delete(p);
    });
  }

  async _moved(pairs, next = this) {
    return commitWrite(this.db, "entries", (st) => {
      for (const [a, b] of pairs) {
        st.delete(a);
        let d = parentOf(b);
        while (d) { st.put({ path: d, kind: "folder" }, d); d = parentOf(d); }
        const f = next.files.get(b);
        if (f) st.put({ path: b, kind: "file", data: f.data, mtime: f.mtime }, b);
        else st.put({ path: b, kind: "folder" }, b);
      }
    });
  }
}
