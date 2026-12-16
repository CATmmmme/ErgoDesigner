// 화면 없는 동기화 도구(agent_sync.mjs)의 디스크 볼트. MemoryVault·TauriVault 와 같은 어댑터 약속(vaultfs.js)을 node:fs 로 맞춘다.
// 경로는 서버에서 받아 푼 메타에서 오므로 믿지 않는다: 볼트 뿌리 밖으로 나가는 경로와 뿌리 밖을 가리키는 링크를 거치는 일은 모두 거절한다.
import fs from "node:fs/promises";
import path from "node:path";
import { randomUUID } from "node:crypto";
import { VaultBase, normPath, parentOf, toBytes, isTempName } from "../web/js/vaultfs.js";

const SKIP = new Set([".git", "node_modules", ".ergo"]); // vault-tauri.js 와 같은 목록 빼기
const u8 = (b) => new Uint8Array(b.buffer, b.byteOffset, b.length);
const inside = (root, p) => p === root || p.startsWith(root + path.sep);
// 임시 이름의 대상 부분: 리눅스 이름 한도는 255바이트라 글자 수가 아니라 바이트로 자른다(한글 80자 = 240바이트면 넘침)
const clip = (name) => { let out = "", n = 0; for (const c of name) { n += Buffer.byteLength(c); if (n > 100) break; out += c; } return out; };

export class DiskVault extends VaultBase {
  constructor(root, name) {
    super();
    this.kind = "disk";
    this.root = path.resolve(root);
    this.name = name || path.basename(this.root);
  }

  /** 상대 경로 → 절대 경로. 거절: 빈 NUL·절대 경로·`..`·뿌리 밖을 가리키는(또는 끊긴) 링크를 지나는 경로.
   *  shortcut: 검사와 쓰기 사이에 링크를 바꿔치는 경쟁은 막지 않는다 — 그럴 수 있는 사람은 이미 평문 폴더에 쓸 수 있다 */
  async _abs(p) {
    const raw = String(p);
    if (raw.includes("\0")) throw new Error("볼트 밖 경로는 쓸 수 없어요: NUL 글자");
    if (/^[\\/]/.test(raw)) throw new Error("볼트 밖 경로는 쓸 수 없어요: 절대 경로");
    const rel = normPath(raw);
    const parts = rel ? rel.split("/") : [];
    this._real ||= await fs.realpath(this.root);
    let cur = this.root;
    for (const seg of parts) {
      cur = path.join(cur, seg);
      let st;
      try { st = await fs.lstat(cur); } catch (e) { if (e.code === "ENOENT" || e.code === "ENOTDIR") break; throw e; }
      if (!st.isSymbolicLink()) continue;
      let real;
      try { real = await fs.realpath(cur); } catch { throw new Error("볼트 밖 경로는 쓸 수 없어요(끊긴 링크): " + rel); }
      if (!inside(this._real, real)) throw new Error("볼트 밖을 가리키는 링크는 지나지 않아요: " + rel);
    }
    return { rel, abs: parts.length ? path.join(this.root, ...parts) : this.root };
  }

  async list() {
    const out = [];
    const walk = async (rel, abs) => {
      const files = [];
      for (const e of await fs.readdir(abs, { withFileTypes: true })) {
        if (SKIP.has(e.name) || e.isSymbolicLink()) continue; // 볼트 안 링크도 따라가지 않는다
        const p = rel ? rel + "/" + e.name : e.name;
        if (e.isDirectory()) { out.push({ path: p, kind: "folder", mtime: 0, size: 0 }); await walk(p, path.join(abs, e.name)); }
        else if (e.isFile() && !isTempName(p)) files.push([p, e.name]);
      }
      const stats = await Promise.all(files.map(([, n]) => fs.stat(path.join(abs, n)).catch((er) => { if (er.code === "ENOENT") return null; throw er; })));
      files.forEach(([p], i) => { if (stats[i]) out.push({ path: p, kind: "file", mtime: Math.round(stats[i].mtimeMs), size: stats[i].size }); });
    };
    await walk("", this.root);
    return out;
  }

  async read(p) { return u8(await fs.readFile((await this._abs(p)).abs)); }

  /** 파일의 [start, end) 만 읽는다 — 큰 파일을 통째로 들지 않는다 */
  async readRange(p, start, end) {
    const fh = await fs.open((await this._abs(p)).abs, "r");
    try {
      const buf = new Uint8Array(end - start);
      let got = 0;
      while (got < buf.length) {
        const { bytesRead } = await fh.read(buf, got, buf.length - got, start + got);
        if (!bytesRead) break;
        got += bytesRead;
      }
      return got === buf.length ? buf : buf.slice(0, got);
    } finally { await fh.close(); }
  }

  /** 같은 폴더 임시 파일에 다 쓰고 내려 쓴 뒤 바꿔치기 — 중간에 끊겨도 원본은 그대로. fill(fh) 가 내용을 쓰고, false 를 돌려주면 바꾸지 않는다 */
  async _replace(p, opts, fill) {
    const { rel, abs } = await this._abs(p);
    if (!rel) throw new Error("파일 이름이 비었어요");
    const old = await fs.lstat(abs).catch((e) => { if (e.code === "ENOENT" || e.code === "ENOTDIR") return null; throw e; });
    if (old?.isDirectory()) throw new Error("같은 이름의 폴더가 있어요: " + rel);
    const dir = parentOf(rel);
    if (dir) await this.mkdir(dir).catch((e) => { throw e.code === "EEXIST" || e.code === "ENOTDIR" ? new Error("같은 이름의 파일이 있어요: " + dir) : e; });
    const tmp = path.join(path.dirname(abs), `.${clip(path.basename(abs))}.${randomUUID()}.odtmp`);
    try {
      const fh = await fs.open(tmp, "wx");
      let keep;
      try {
        keep = (await fill(fh)) !== false;
        if (keep) await fh.sync();
      } finally { await fh.close(); }
      if (!keep) { await fs.rm(tmp, { force: true }); return false; }
      if (old?.isFile()) await fs.chmod(tmp, old.mode & 0o777); // 바꿔치기가 파일 권한(예: 600)을 풀지 않게
      if (opts.mtime) { const t = opts.mtime / 1000; await fs.utimes(tmp, t, t); }
      await fs.rename(tmp, abs);
    } catch (e) {
      await fs.rm(tmp, { force: true });
      throw e;
    }
  }

  async write(p, data, opts = {}) {
    const bytes = toBytes(data);
    await this._replace(p, opts, (fh) => fh.writeFile(bytes));
  }

  async writeChunks(p, chunks, { before, ...opts } = {}) {
    return this._replace(p, opts, async (fh) => {
      for await (const c of chunks) await fh.writeFile(toBytes(c)); // 받는 즉시 쓴다(생산자가 버퍼를 다시 씀). write 는 일부만 쓰고도 성공할 수 있어 끝까지 쓰는 writeFile
      return !before || !!(await before());
    });
  }

  async mkdir(p) {
    const { rel, abs } = await this._abs(p);
    if (rel) await fs.mkdir(abs, { recursive: true });
  }

  async stat(p) {
    const { rel, abs } = await this._abs(p);
    if (!rel) return { kind: "folder", mtime: 0, size: 0 };
    let s;
    try { s = await fs.stat(abs); } catch (e) { if (e.code === "ENOENT" || e.code === "ENOTDIR") return null; throw e; } // 권한·입출력 오류를 '없음'으로 바꾸면 동기화가 원격까지 지운다
    if (s.isDirectory()) return { kind: "folder", mtime: 0, size: 0 };
    return s.isFile() ? { kind: "file", mtime: Math.round(s.mtimeMs), size: s.size } : null;
  }

  async remove(p) {
    const { rel, abs } = await this._abs(p);
    if (!rel) throw new Error("볼트 자체는 지울 수 없어요");
    await fs.rm(abs, { recursive: true, force: true });
  }

  rename(from, to) {
    // 목적지 검사~옮기기 사이에 다른 이름 바꾸기가 끼면 fs.rename 이 그 파일을 덮는다 — 볼트마다 차례로
    const run = (this._renaming || Promise.resolve()).catch(() => {}).then(() => this._renameNow(from, to));
    this._renaming = run;
    return run;
  }

  async _renameNow(from, to) {
    const a = await this._abs(from), b = await this._abs(to);
    if (!a.rel || !b.rel) throw new Error("이름이 비었어요");
    if (a.rel === b.rel) return;
    if (await fs.lstat(b.abs).then(() => true, () => false)) throw new Error("이미 있는 이름이에요: " + b.rel);
    const st = await fs.lstat(a.abs).catch(() => null);
    if (!st) throw new Error("없는 경로예요: " + a.rel);
    if (st.isDirectory() && b.rel.startsWith(a.rel + "/")) throw new Error("폴더를 자기 안으로 옮길 수 없어요");
    if (parentOf(b.rel)) await this.mkdir(parentOf(b.rel));
    await fs.rename(a.abs, b.abs);
  }
}
