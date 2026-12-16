// 볼트 저장소 어댑터의 공통 틀과 메모리 판(시험·브라우저 저장소 판의 바탕).
// 어댑터 약속(모두 async): list · read · readText · write · mkdir · remove · rename · stat · exists · trash

export const enc = new TextEncoder();
export const dec = new TextDecoder();

export function toBytes(data) {
  if (data instanceof Uint8Array) return data;
  if (data instanceof ArrayBuffer) return new Uint8Array(data);
  return enc.encode(String(data));
}

export function normPath(p) {
  const parts = String(p).replace(/\\/g, "/").split("/").filter((s) => s && s !== ".");
  if (parts.some((s) => s === "..")) throw new Error("볼트 밖 경로는 쓸 수 없어요: " + p);
  return parts.join("/");
}

export function parentOf(p) { const i = p.lastIndexOf("/"); return i < 0 ? "" : p.slice(0, i); }

/** 설치형 저장의 임시 파일(대상과 같은 폴더, `.이름.<UUID>.odtmp`, R0468) — 목록·동기화에서 뺀다 */
export const isTempName = (p) => /^\..*\.[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\.odtmp$/.test(p.slice(p.lastIndexOf("/") + 1));

/** 같은 이름이 있으면 ' 1', ' 2' … 를 붙인 경로 */
export async function uniquePath(vault, path) {
  if (!(await vault.exists(path))) return path;
  const dir = parentOf(path);
  const base = path.slice(dir ? dir.length + 1 : 0);
  const dot = base.lastIndexOf(".");
  const stem = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot) : "";
  for (let n = 1; ; n++) {
    const cand = (dir ? dir + "/" : "") + `${stem} ${n}${ext}`;
    if (!(await vault.exists(cand))) return cand;
  }
}

/** 볼트별 만들기 대기열: 이름 고르기~쓰기를 차례로 — 새 노트·캔버스·가져오기·그림 저장이 같은 빈 이름을 골라 서로 덮지 않게 */
const createQueues = new WeakMap(); // 볼트 → 앞 만들기
export function inCreateQueue(vault, job) {
  const run = (createQueues.get(vault) || Promise.resolve()).then(job);
  createQueues.set(vault, run.catch(() => {}));
  return run;
}

/** 밖에서 끌어 온 파일(File 같은 {name, arrayBuffer()}) 을 folder 에 베끼기, 겹치면 ' 1' … — 만든 경로들 */
export function importFiles(vault, files, folder) {
  return inCreateQueue(vault, () => importNow(vault, files, folder));
}

async function importNow(vault, files, folder) {
  if (folder && !(await vault.exists(folder))) await vault.mkdir(folder);
  const created = [];
  for (const f of files) {
    const dest = await uniquePath(vault, (folder ? folder + "/" : "") + f.name);
    await vault.write(dest, new Uint8Array(await f.arrayBuffer()));
    created.push(dest);
  }
  return created;
}

export class VaultBase {
  async readText(path) { return dec.decode(await this.read(path)); }
  async writeText(path, text, opts) { return this.write(path, enc.encode(text), opts); }
  async exists(path) { return (await this.stat(path)) !== null; }
  // 큰 파일 동기화용 조각 읽기·조각 쓰기. shortcut: 기본은 통째로 읽고 모아 쓴다(메모리·브라우저 볼트), 설치형(vault-tauri.js)만 진짜 조각
  async readRange(path, start, end) { return (await this.read(path)).slice(start, end); }
  /** chunks(비동기 반복자)를 다 받은 뒤에만 path 를 바꾼다 — 중간에 실패하면 원래 파일 그대로.
   *  opts.before: 바꾸기 직전에 부르는 검사, false 면 바꾸지 않고 false 를 돌려준다 */
  async writeChunks(path, chunks, { before, ...opts } = {}) {
    const parts = [];
    for await (const c of chunks) parts.push(toBytes(c).slice()); // 생산자가 버퍼를 다시 쓸 수 있어 받는 즉시 베낀다
    const all = new Uint8Array(parts.reduce((n, c) => n + c.length, 0));
    let at = 0;
    for (const c of parts) { all.set(c, at); at += c.length; }
    if (before && !(await before())) return false;
    await this.write(path, all, opts);
  }
  /** 휴지통(.trash 폴더)으로 옮긴다 — 지우지 않는다 */
  trash(path) {
    // 휴지통 이름 고르기~옮기기 사이에 다른 휴지통 넣기가 같은 이름을 고르지 않게 볼트마다 차례로
    const run = (this._trashing || Promise.resolve()).catch(() => {}).then(async () => {
      const name = path.slice(path.lastIndexOf("/") + 1);
      await this.mkdir(".trash");
      const dest = await uniquePath(this, ".trash/" + name);
      await this.rename(path, dest);
      return dest;
    });
    this._trashing = run;
    return run;
  }
}

export class MemoryVault extends VaultBase {
  constructor(name = "메모리 볼트") {
    super();
    this.name = name;
    this.kind = "memory";
    this.files = new Map(); // 경로 → {data, mtime}
    this.folders = new Set();
    let last = 0;
    // 같은 1ms 안에 두 번 써도 수정 시각이 달라지게(바뀐 파일 찾기에 쓴다)
    this.clock = () => (last = Math.max(Date.now(), last + 1));
  }

  // 부모 중 파일이 있으면 아무것도 바꾸기 전에 거절(IDB 에서 파일 레코드가 폴더로 덮이지 않게)
  _ensureParents(path) {
    const ds = [];
    for (let d = parentOf(path); d; d = parentOf(d)) {
      if (this.files.has(d)) throw new Error("같은 이름의 파일이 있어요: " + d);
      ds.push(d);
    }
    for (const d of ds) this.folders.add(d);
  }

  async list() {
    const out = [];
    for (const f of this.folders) out.push({ path: f, kind: "folder", mtime: 0, size: 0 });
    for (const [p, f] of this.files) out.push({ path: p, kind: "file", mtime: f.mtime, size: f.data.length });
    return out;
  }

  async read(path) {
    const f = this.files.get(normPath(path));
    if (!f) throw new Error("파일이 없어요: " + path);
    return f.data;
  }

  async write(path, data, opts = {}) {
    const p = normPath(path);
    if (!p) throw new Error("파일 이름이 비었어요");
    if (this.folders.has(p)) throw new Error("같은 이름의 폴더가 있어요: " + p);
    this._ensureParents(p);
    this.files.set(p, { data: toBytes(data).slice(), mtime: opts.mtime || this.clock() });
    await this._persist?.(p);
  }

  async mkdir(path) {
    const p = normPath(path);
    if (!p) return;
    this._ensureParents(p + "/x");
    await this._persist?.(p, true);
  }

  async stat(path) {
    const p = normPath(path);
    const f = this.files.get(p);
    if (f) return { kind: "file", mtime: f.mtime, size: f.data.length };
    if (this.folders.has(p)) return { kind: "folder", mtime: 0, size: 0 };
    return null;
  }

  async remove(path) {
    const p = normPath(path);
    const gone = [];
    if (this.files.delete(p)) gone.push(p);
    if (this.folders.has(p)) {
      for (const k of [...this.files.keys()]) if (k.startsWith(p + "/")) { this.files.delete(k); gone.push(k); }
      for (const k of [...this.folders]) if (k === p || k.startsWith(p + "/")) { this.folders.delete(k); gone.push(k); }
    }
    await this._forget?.(gone);
  }

  async rename(from, to) {
    const a = normPath(from), b = normPath(to);
    if (!a || !b) throw new Error("이름이 비었어요");
    if (a === b) return;
    // 검사와 옮기기 사이에 await 를 두지 않는다 — 동시 이름 바꾸기가 같은 목적지를 덮지 않게
    if (this.files.has(b) || this.folders.has(b)) throw new Error("이미 있는 이름이에요: " + b);
    const moved = [];
    if (this.files.has(a)) {
      this._ensureParents(b);
      this.files.set(b, this.files.get(a));
      this.files.delete(a);
      moved.push([a, b]);
    } else if (this.folders.has(a)) {
      if (b.startsWith(a + "/")) throw new Error("폴더를 자기 안으로 옮길 수 없어요");
      this._ensureParents(b + "/x");
      for (const k of [...this.folders]) if (k === a || k.startsWith(a + "/")) { this.folders.delete(k); this.folders.add(b + k.slice(a.length)); moved.push([k, b + k.slice(a.length)]); }
      for (const k of [...this.files.keys()]) if (k.startsWith(a + "/")) { const nk = b + k.slice(a.length); this.files.set(nk, this.files.get(k)); this.files.delete(k); moved.push([k, nk]); }
    } else throw new Error("없는 경로예요: " + a);
    await this._moved?.(moved);
  }
}
