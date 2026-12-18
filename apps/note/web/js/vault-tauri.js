// 설치형(Tauri 2) 볼트: PC 폴더를 Tauri 대화로 골라 plugin-fs 로 읽고 쓴다. 브라우저에서는 아무것도 하지 않는다.
// Tauri 쪽 JS 는 withGlobalTauri 로 들어온 window.__TAURI__(core·fs·dialog)만 쓴다 — 빌드 단계 없음.
// 접근 범위: 대화로 고른 폴더만(plugin-dialog 가 고른 폴더를 fs 범위에 더하고, persisted-scope 가 다시 켤 때 되살림).
import { VaultBase, normPath, parentOf, toBytes, isTempName } from "./vaultfs.js";
import { collectRecovery, restoreRecovery } from "./recovery.js";
import { noteInvoke } from "./host.js"; // 노트 플러그인 명령(plugin:note|…)은 어댑터 한 곳에서 부른다(R0714)

const T = typeof window !== "undefined" ? window.__TAURI__ : undefined;

/** 설치형 앱 안인가(Tauri 전역 API 와 fs·dialog 플러그인이 있을 때만) */
export const tauriAvailable = () => !!(T && T.fs && T.dialog && T.core);

const SKIP = new Set([".git", "node_modules", ".ergo"]);
const OWN_MS = 3000; // 앱이 스스로 쓴 경로의 바뀜 알림은 이 시간 동안 무시
const RENAME_WAIT = [100, 300, 900]; // 바꿔치기가 백신·잠금으로 막히면 이만큼 쉬고 다시(R0468)

function joinWin(root, rel) {
  const sep = root.includes("\\") ? "\\" : "/"; // 윈도 볼트 경로(C:\…, \\서버\…)는 \, 리눅스(/home/…)는 /
  return rel ? root.replace(/[\\/]+$/, "") + sep + rel.split("/").join(sep) : root;
}
function baseName(p) { return String(p).replace(/[\\/]+$/, "").split(/[\\/]/).pop() || String(p); }
const samePath = (a, b) => String(a).replace(/[\\/]+$/, "").toLowerCase() === String(b).replace(/[\\/]+$/, "").toLowerCase();

/** 경로 → 볼트 정보(이미 목록에 있는 폴더면 그 정보) — 껍데기가 정해 준 볼트(R0739)를 대화 없이 열 때 */
export function vaultMetaFor(path, name, known = []) {
  const hit = known.find((v) => v && v.kind === "tauri" && samePath(v.path, path));
  return hit || { id: "v" + Date.now().toString(36), name: name || baseName(path), kind: "tauri", path };
}

/** 폴더 고르기 대화 → 볼트 정보(이미 목록에 있는 폴더면 그 정보). 취소하면 null */
export async function pickTauriFolder(known = [], defaultPath) {
  const path = await T.dialog.open({ directory: true, recursive: true, multiple: false, title: "볼트로 쓸 폴더 고르기", defaultPath });
  if (!path || typeof path !== "string") return null;
  const hit = known.find((v) => v && v.kind === "tauri" && samePath(v.path, path));
  return hit || { id: "v" + Date.now().toString(36), name: baseName(path), kind: "tauri", path };
}

/** 시작 때 마지막 볼트를 조용히 다시 열어도 되는가(R0714 상태 기억) — 브라우저 안 볼트는 늘, PC 폴더 볼트는 설치형에서 그 폴더가 지금 읽힐 때만(있고 접근 범위 안).
 * TauriVault.open 은 못 읽으면 폴더 고르기 창을 띄우므로 시작 때는 먼저 이걸로 가르고, 안 되면 시작 화면에서 사용자가 고르게 한다 */
export async function canResumeVault(meta) {
  if (!meta) return false;
  if (meta.kind === "idb") return true;
  if (meta.kind !== "tauri" || !tauriAvailable() || !meta.path) return false;
  try { await T.fs.stat(meta.path); return true; } catch { return false; }
}

export class TauriVault extends VaultBase {
  constructor(meta) {
    super();
    this.id = meta.id;
    this.kind = "tauri";
    this.meta = meta;
    this.root = meta.path;
    this.name = meta.name || baseName(meta.path);
    this.own = new Map(); // 상대 경로 → 마지막으로 앱이 건드린 시각
    this._writing = new Map(); // 상대 경로 → 진행 중 저장(파일마다 한 번에 하나)
    this._unwatch = null;
  }

  /** 폴더가 있고 읽을 수 있는지 본다. 범위가 사라졌으면(예: 범위 기록을 지움) 같은 폴더를 다시 고르게 한다 */
  async open() {
    try { await T.fs.stat(this.root); } catch {
      const again = await pickTauriFolder([this.meta], this.root);
      if (!again || !samePath(again.path, this.root)) throw new Error("볼트 폴더를 열지 못했어요: " + this.root);
      await T.fs.stat(this.root);
    }
    return this;
  }

  _abs(path) { return joinWin(this.root, normPath(path)); }
  _mark(...paths) { const t = Date.now(); for (const p of paths) { this.own.set(normPath(p), t); } }
  /** Rust 묶음 명령(vault_list·vault_read_texts)이 있으면 그것으로 — 옛 판이거나 실패하면 null(아래 옛 방식) */
  async _fast(cmd, args) {
    if (this._noFast || !T.core || !T.core.invoke) return null;
    try { return await noteInvoke(cmd, { root: this.root, ...args }, T); }
    catch (e) {
      if (/not found|unknown command|command .* not/i.test(String(e && (e.message || e)))) this._noFast = true;
      return null;
    }
  }

  async list() {
    const fast = await this._fast("vault_list");
    return (Array.isArray(fast) ? fast : await this._listSlow()).filter((f) => !isTempName(f.path));
  }

  /** 끊긴 저장의 임시(.odtmp) 중 같은 폴더 대상 파일과 바이트가 똑같은 것만 지운다 —
   *  다르면 최신 편집본의 유일한 사본일 수 있어 둔다(R0470, 사용자 2026-10-26). 임시 이름은 대상 이름 앞 80자 */
  async dropSameTemps() {
    const fast = await this._fast("vault_list");
    const files = (Array.isArray(fast) ? fast : await this._listSlow()).filter((f) => f.kind === "file");
    const own = (p) => p.slice(p.lastIndexOf("/") + 1);
    for (const t of files.filter((f) => isTempName(f.path))) {
      if (t.path.split("/").some((s) => [".trash", ".git", "node_modules", ".ergo"].includes(s)) || t.path.startsWith(".odyssey/local/")) continue;
      const dir = parentOf(t.path), stem = own(t.path).slice(1).replace(/\.[0-9a-f-]{36}\.odtmp$/, "");
      const same = files.filter((f) => !isTempName(f.path) && parentOf(f.path) === dir && f.size === t.size && own(f.path).slice(0, 80) === stem && !this._writing.has(f.path));
      if (!same.length) continue;
      const a = await this.read(t.path);
      for (const f of same) {
        const b = await this.read(f.path);
        if (a.length === b.length && a.every((x, i) => x === b[i])) { await T.fs.remove(this._abs(t.path)); break; }
      }
    }
  }

  /** 목록에서는 숨긴 임시본을 원래 목록으로 찾는다. 웹 볼트에는 이 기능이 없다. */
  async recoveryCandidates() {
    const fast = await this._fast("vault_list");
    return collectRecovery(this, Array.isArray(fast) ? fast : await this._listSlow());
  }

  /** 일반 저장과 같은 대기줄: 비교 뒤 저장된 글을 덮어쓰지 않게 대기줄 안에서 다시 검사한다. */
  recoverTemp(candidate, snapshot) {
    return this._queueWrite(snapshot.targetPath, () => restoreRecovery(this, candidate, snapshot, (p, b) => this._writeAtomic(p, b)));
  }

  /** 노트 여러 개 본문을 한 번에(설치형만). 묶음으로 못 읽은 것은 하나씩 읽고, 그래도 못 읽으면 그 자리는 null */
  async readTexts(paths) {
    const out = new Array(paths.length).fill(null);
    const CHUNK = 2000; // 한 번에 이만큼(Rust 쪽이 여러 갈래로 나눠 읽음)
    for (let i = 0; i < paths.length; i += CHUNK) {
      const part = paths.slice(i, i + CHUNK);
      const got = await this._fast("vault_read_texts", { paths: part });
      for (let k = 0; k < part.length; k++) {
        const s = Array.isArray(got) ? got[k] : null;
        if (typeof s === "string") out[i + k] = s;
        else { try { out[i + k] = await this.readText(part[k]); } catch { /* 건너뜀 */ } }
      }
    }
    return out;
  }

  async _listSlow() {
    const out = [];
    const walk = async (rel) => {
      const entries = await T.fs.readDir(joinWin(this.root, rel));
      const files = [];
      for (const e of entries) {
        if (SKIP.has(e.name) || e.isSymlink) continue;
        const p = rel ? rel + "/" + e.name : e.name;
        if (e.isDirectory) { out.push({ path: p, kind: "folder", mtime: 0, size: 0 }); await walk(p); }
        else if (e.isFile) files.push(p);
      }
      // 확인 못 한 파일도 목록에 남긴다(mtime -1 — 지운 것으로 보지 않게)
      const stats = await Promise.all(files.map((p) => this.stat(p).catch(() => ({ kind: "file", mtime: -1, size: 0 }))));
      files.forEach((p, i) => { if (stats[i]) out.push({ path: p, ...stats[i] }); });
    };
    await walk("");
    return out;
  }

  async read(path) { return T.fs.readFile(this._abs(path)); } // plugin-fs 가 이미 Uint8Array 를 돌려줌 — 또 감싸면 파일 크기만큼 복사

  /** 파일의 [start, end) 만 읽는다(PDF 범위 읽기·복구 비교용 — 통째로 IPC 로 받으면 186MB 에서 창이 하얗게 멈춤) */
  async readRange(path, start, end) {
    const fh = await T.fs.open(this._abs(path), { read: true });
    try {
      await fh.seek(start, 0); // 0 = SeekMode.Start
      const buf = new Uint8Array(end - start);
      let got = 0;
      while (got < buf.length) {
        const n = await fh.read(buf.subarray(got));
        if (!n) break;
        got += n;
      }
      return got === buf.length ? buf : buf.slice(0, got);
    } finally { await fh.close(); }
  }

  async write(path, data) {
    const p = normPath(path);
    if (!p) throw new Error("파일 이름이 비었어요");
    return this._queueWrite(p, async () => {
      const st = await this.stat(p);
      if (st && st.kind === "folder") throw new Error("같은 이름의 폴더가 있어요: " + p);
      if (parentOf(p)) await this.mkdir(parentOf(p));
      return this._writeAtomic(p, toBytes(data));
    });
  }

  async _queueWrite(p, action) {
    // Windows·macOS 볼륨은 대소문자만 다른 경로가 같은 파일 — 그런 저장도 차례로(대소문자 구분 볼륨에선 덜 겹칠 뿐)
    const same = [...this._writing].filter(([q]) => q.toLowerCase() === p.toLowerCase()).map(([, r]) => r.catch(() => {}));
    const run = Promise.all(same).then(action);
    this._writing.set(p, run);
    try { return await run; } finally { if (this._writing.get(p) === run) this._writing.delete(p); }
  }

  /** 같은 폴더 임시 파일(UUID, 새로 만들기만)에 다 쓰고 닫은 뒤 바꿔치기(MoveFileEx REPLACE_EXISTING) — 도중에 끊겨도 원본은 그대로.
   *  바꿔치기가 잠금으로 막히면 몇 번 더 해 보고, 끝내 안 되면 임시를 지우고 실패를 던진다(원본·편집 중 글 그대로, 부른 쪽이 알림).
   *  바꿔치기 전에 임시를 디스크까지 내려 쓴다(Rust vault_sync_file) — 전원이 끊겨도 새 판이 0 으로 찬 채 남지 않게.
   *  내려 쓰기에 실패하면 저장 실패로 다룬다(원본 그대로). 그 명령이 없는 옛 Rust 판만 건너뜀 */
  async _writeAtomic(p, bytes) {
    const dir = parentOf(p), name = p.slice(dir ? dir.length + 1 : 0);
    const tmp = (dir ? dir + "/" : "") + `.${Array.from(name).slice(0, 80).join("")}.${crypto.randomUUID()}.odtmp`;
    this._mark(p, tmp);
    try {
      await T.fs.writeFile(this._abs(tmp), bytes, { createNew: true });
      if (T.core && T.core.invoke && !this._noSync) {
        try { await noteInvoke("vault_sync_file", { root: this.root, path: tmp }, T); }
        catch (e) { if (/not found|unknown command|command .* not/i.test(String(e && (e.message || e)))) this._noSync = true; else throw e; }
      }
      for (let i = 0; ; i++) {
        try { await T.fs.rename(this._abs(tmp), this._abs(p)); break; }
        catch (e) { if (i >= RENAME_WAIT.length) throw e; await new Promise((r) => setTimeout(r, RENAME_WAIT[i])); }
      }
    } catch (e) {
      try { await T.fs.remove(this._abs(tmp)); } catch { /* 임시 파일 없음 */ }
      throw e;
    }
    this._mark(p, tmp);
  }

  async mkdir(path) {
    const p = normPath(path);
    if (!p) return;
    this._mark(p);
    await T.fs.mkdir(this._abs(p), { recursive: true });
  }

  /** 기본 앱으로 열기(reveal=false)·탐색기에서 보기(true) — Rust vault_open_path 가 볼트 안·실행 파일 막음을 다시 본다 */
  openExternal(path, reveal = false) { return noteInvoke("vault_open_path", { root: this.root, path: normPath(path), reveal: !!reveal }, T); }

  /** 큰 소리·영상·PDF 주소 — asset 프로토콜이라 재생기가 필요한 부분만 Range 로 읽는다(통째로 메모리에 안 올림) */
  async mediaUrl(path) { return T.core.convertFileSrc(await noteInvoke("vault_media_path", { root: this.root, path: normPath(path) }, T)); }

  /** .html 그려 보기 주소(R0690) — Rust `ergohtml` 처리기가 이 볼트 안 파일만 읽어 전용 CSP 머리와 함께 내린다. scripts: 인라인 스크립트 허용판 */
  async htmlUrl(path, { scripts = false } = {}) {
    this._htmlToken ||= await noteInvoke("html_view_token", { root: this.root }, T);
    const origin = T.core.convertFileSrc("x", "ergohtml").slice(0, -2); // 윈도 http://ergohtml.localhost, 그 밖 ergohtml://localhost
    return `${origin}/${this._htmlToken}/${normPath(path).split("/").map(encodeURIComponent).join("/")}?d=1${scripts ? "&s=1" : ""}`;
  }

  async stat(path) {
    const p = normPath(path);
    if (!p) return { kind: "folder", mtime: 0, size: 0 };
    try {
      const s = await T.fs.stat(this._abs(p));
      if (s.isDirectory) return { kind: "folder", mtime: 0, size: 0 };
      return { kind: "file", mtime: s.mtime ? new Date(s.mtime).getTime() : 0, size: s.size || 0 };
    } catch (e) {
      // 없을 때만 null — 권한·입출력 오류를 '없음'으로 바꾸면 지운 것으로 잘못 본다
      if (await T.fs.exists(this._abs(p)).then((x) => !x, () => false)) return null;
      throw e;
    }
  }

  async remove(path) {
    const p = normPath(path);
    if (!p) throw new Error("볼트 자체는 지울 수 없어요");
    this._mark(p);
    await T.fs.remove(this._abs(p), { recursive: true });
  }

  rename(from, to) {
    // 목적지 검사~옮기기 사이에 다른 이름 바꾸기가 끼면 plugin-fs rename 이 그 파일을 덮는다 — 볼트마다 차례로
    const run = (this._renaming || Promise.resolve()).catch(() => {}).then(() => this._renameNow(from, to));
    this._renaming = run;
    return run;
  }

  async _renameNow(from, to) {
    const a = normPath(from), b = normPath(to);
    if (!a || !b) throw new Error("이름이 비었어요");
    if (a === b) return;
    if (await this.exists(b)) throw new Error("이미 있는 이름이에요: " + b);
    const st = await this.stat(a);
    if (!st) throw new Error("없는 경로예요: " + a);
    if (st.kind === "folder" && b.startsWith(a + "/")) throw new Error("폴더를 자기 안으로 옮길 수 없어요");
    if (parentOf(b)) await this.mkdir(parentOf(b));
    this._mark(a, b);
    await T.fs.rename(this._abs(a), this._abs(b));
  }

  /** 바깥에서 볼트 파일이 바뀌면 onChange(바뀐 상대 경로들) 를 부른다(앱이 방금 쓴 경로는 뺌, 경로 없는 알림은 []). 끄는 함수를 돌려준다 */
  async watch(onChange) {
    await this.unwatch();
    const rootN = this.root.replace(/[\\/]+$/, "").replace(/\\/g, "/").toLowerCase();
    const rel = (abs) => {
      const s = String(abs).replace(/\\/g, "/");
      return s.toLowerCase().startsWith(rootN + "/") ? s.slice(rootN.length + 1) : null;
    };
    const fromOutside = (r) => {
      if (r === null || r.split("/").some((s) => SKIP.has(s))) return false;
      const now = Date.now();
      for (const [p, t] of this.own) {
        if (now - t > OWN_MS) { this.own.delete(p); continue; }
        if (r === p || r.startsWith(p + "/") || p.startsWith(r + "/")) return false;
      }
      return true;
    };
    this._unwatch = await T.fs.watch(this.root, (ev) => {
      const paths = (ev && ev.paths) || [];
      if (!paths.length) { onChange([]); return; } // 감시 버퍼 넘침(notify Rescan)은 경로 없이 온다 → 전체 다시 읽기
      const out = paths.map(rel).filter(fromOutside);
      if (out.length) onChange(out);
    }, { recursive: true, delayMs: 600 });
    return () => this.unwatch();
  }

  async unwatch() {
    const u = this._unwatch;
    this._unwatch = null;
    if (u) try { await u(); } catch { /* 이미 꺼짐 */ }
  }
}
