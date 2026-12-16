// 동기화 기기 쪽(종단간 암호화). 서버에는 암호문·경로 id·내용 표식만 보낸다.
// 순서: ① 바뀐 내 파일 올리기(기준 판이 다르면 서버가 409 → 충돌 사본을 새 파일로 남김) ② 서버의 바뀐 것 받기.
import { pathId, contentMac, encryptFile, decryptFile, encryptMeta, decryptMeta, DecryptError, verifyKeys, DESIGNER_CHECK_TEXT,
  BIG_CHUNK, bigCipherSize, bigPlainSize, bigContentMac, encryptBig, decryptBig } from "./vaultcrypto.js";
import { normPath, isTempName, inCreateQueue } from "./vaultfs.js";
import { ymd, hm } from "./datefmt.js";
import { mergeText, mergeJson } from "./merge3.js";

const IGNORED_NAMES = new Set([".DS_Store", "Thumbs.db", "desktop.ini"]);
// 이보다 큰 파일은 통째로 읽지 않는다 — 186MB PDF 를 통째로 읽다 창이 하얗게 멈춤(사용자 2026-10-25).
// 큰 파일을 아는 통로(api.bigFiles)는 조각 형식(vaultcrypto.js 큰 파일 절)으로 조각씩 올리고 받는다. 개인 서버 통로가 그 통로다(/api/upload 조각 올리기·Range 받기).
export const SYNC_MAX_FILE = 20 * 1024 * 1024;
export const isBig = (size) => size > SYNC_MAX_FILE;
const FULL_SCAN_MS = 10 * 60_000; // 감시가 놓친 바뀜(잠자기·알림 빠짐)을 잡는 전체 훑기 주기 — 그사이는 바뀐 경로만 본다
const BIG_CIPHER_MIN = SYNC_MAX_FILE + 29; // 작은 형식 암호문 = 평문 + 29 바이트, 이보다 크면 조각 형식
const UP_PIECE = 4 * 1024 * 1024; // 서버로 큰 파일을 올리는 요청 하나의 크기(설치형 plugin-http 가 본문을 숫자 배열로 넘겨 4MB 로)
const BASE_MAX = 1024 * 1024; // 기준본을 남기는 글 파일 크기 상한(2단계 3방향 병합)
const RETRY_TRIES = 5, RETRY_MAX_WAIT = 30; // 429 다시 보내기 횟수·한 번에 기다릴 최대 초
const MERGEABLE = /\.(md|txt|canvas|json)$/i;
const mergeable = (path, size) => MERGEABLE.test(path) && size <= BASE_MAX;
const utf8 = new TextDecoder("utf-8", { fatal: true });
const enc = new TextEncoder();

/** 병합 대상 확장자이며 UTF-8로 풀리는 판만 글 미리보기를 쓴다. */
export function syncVersionText(path, bytes) {
  if (!MERGEABLE.test(path)) return null;
  try { return utf8.decode(bytes); } catch { return null; }
}

const PHASE = { scan: "훑기", push: "올릴 것 확인", pull: "받기" }; // push 의 수는 확인한 파일 수(안 바뀐 파일은 안 올림) — 실제로 올린 수는 "올림"
const num = (n) => n.toLocaleString("ko-KR");
/** 상태 줄 진행 글(onProgress 값 → '올리기 123/3,699 · 올림 5 · 받음 0 · 큰.pdf 조각 3/12'), 진행 없으면 "" */
export function syncProgressText(p) {
  if (!p) return "";
  const f = p.files;
  const out = f ? [`${PHASE[f.phase] || f.phase} ${num(f.done)}/${num(f.total)}`, `올림 ${num(f.pushed)}`, `받음 ${num(f.pulled)}`] : [];
  if (p.path) out.push(`${p.path.slice(p.path.lastIndexOf("/") + 1)} 조각 ${Math.ceil(p.done / BIG_CHUNK)}/${Math.ceil(p.total / BIG_CHUNK)}`);
  return out.join(" · ");
}

const SKIP_PARTS = new Set([".git", "node_modules", ".ergo"]); // 설치형 목록이 어느 깊이든 빼는 이름(vault-tauri.js SKIP·main.rs VAULT_SKIP) — 안 빼면 설치형이 받은 뒤 '없음'으로 보고 서버에서 지운다
/** 동기화하지 않는 경로: 휴지통·git·node_modules·이 기기 배치(workspace)·이 기기 전용 폴더 */
export function syncIgnored(p) {
  return p.startsWith(".trash/") || p === ".trash" || p.split("/").some((s) => SKIP_PARTS.has(s)) || p === ".odyssey/workspace.json"
    || p.startsWith(".odyssey/local/") || p.startsWith(".odyssey/backup/") || IGNORED_NAMES.has(p.slice(p.lastIndexOf("/") + 1)) || isTempName(p);
}

// ---------- 디자이너 동기화 영역(R0739 4c) ----------
// 디자이너 볼트 하나에 허브(`hub/`)·노트(`note/`)·패드(`pad/`)가 앞머리로 갈려 올라간다. 노트 영역은 선 위 경로·메타 경로에 `note/` 를 붙이고, 받을 때 앞머리가 다른 항목은 조용히 건너뛴다
// (허브·패드 항목이 노트 볼트에 써지지 않게 — 이 거르기가 없으면 메타가 풀리는 모든 항목이 파일로 내려온다).
/** 영역 이름 → 선 위 경로 앞머리(영역 없음 = 옛 노트 동기화 그대로, 앞머리 없음) */
export const areaPrefix = (area) => (area ? area + "/" : "");
/** 영역이 더 빼는 경로. 지금은 없다 — 패드 폴더 밑 제외는 폴더 자리가 설정마다 달라 `padSkip` 인자로 따로 받는다(아래) */
const AREA_IGNORED = {};

/** 패드 폴더(볼트 안) 밑에서 **패드 영역(`pad/docs/`)이 맡는** 경로인가(R0739 4d) — 폴더 기준 상대 경로(`/` 구분).
 *  소유는 **자리·확장자**로 정한다: 계산서(`.odpad`·`.odboard`·`.mdproj`)·그 곁 그림 자산(`<이름>.assets/<sha256 64자>`, 프로젝트 보드는 `<이름>.odboard.assets/<sha256 64자>` — 자리 모양은 같다)·기기 전용 곁 파일(`*.journal`·`*.results.json`)·휴지통(`.trash`).
 *  이름이 윈도에서 못 쓰는 것(예약 이름·`:`·`?`·방향 제어 글자)이거나 너무 길고 깊어도 패드 몫이다 — 패드가 '동기화 안 됨'으로 알리고, 노트가 보통 파일로 올려 윈도에서 쓰기 실패·대체 스트림이 되지 않게 한다(2회차).
 *  점으로 시작하는 조각·빈 조각이 있는 경로는 패드가 안 보므로 맡지 않는다.
 *  Rust `todosync::padarea::owned_by_pad_docs` 와 같은 규칙이다 — 한쪽만 바꾸면 같은 파일을 둘이 올리거나 아무도 안 올린다(두 시험이 같은 표를 본다).
 *  그 밖(csv·그림·메모 등)은 노트가 그대로 올린다. */
const PAD_MAX_REL = 1000, PAD_MAX_SEG = 255, PAD_MAX_DEPTH = 16;
const PAD_BAD_CHARS = /[\u0000-\u001f\u007f-\u009f<>:"\/\\|?*\u200b-\u200d\u2060\ufeff\u202a-\u202e\u2066-\u2069]/;
const PAD_DEVICE = /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|CLOCK\$|(COM|LPT)[1-9\u00b9\u00b2\u00b3])$/;
const utf8Len = (t) => new TextEncoder().encode(t).length;
const padSegOk = (s) => {
  if (!s || utf8Len(s) > PAD_MAX_SEG || /^[. ]/.test(s) || /[. ]$/.test(s) || PAD_BAD_CHARS.test(s)) return false;
  const stem = s.split(".")[0].replace(/\s+$/, "").replace(/[a-z]/g, (c) => c.toUpperCase()); // Rust to_ascii_uppercase — 영문만 올린다
  return !PAD_DEVICE.test(stem);
};
const hasExt = (n, e) => { const i = n.lastIndexOf("."); return i > 0 && n.slice(i + 1).toLowerCase() === e; };
/** 패드 영역이 올리는 계산서 확장자 — 계산서 `.odpad`·프로젝트 보드 `.odboard`·옛 `.mdproj`(Rust `padarea::DOC_EXTS`) */
const padDocName = (n) => hasExt(n, "odpad") || hasExt(n, "odboard") || hasExt(n, "mdproj");
const padAsset = (segs) => segs.length >= 2 && /^[0-9a-f]{64}$/.test(segs[segs.length - 1]) && segs[segs.length - 2].length > ".assets".length && hasExt(segs[segs.length - 2], "assets");
/** 패드 영역(`pad/docs/`)이 올리는 계산서·자산 경로 — Rust `padarea::rel_ok(Kind::Docs, …)` */
export function padDocsOk(rel) {
  if (utf8Len(rel) > PAD_MAX_REL || rel.includes("\\")) return false;
  const segs = rel.split("/");
  if (segs.length > PAD_MAX_DEPTH + 1 || !segs.every(padSegOk)) return false;
  const last = segs[segs.length - 1];
  return padDocName(last) || padAsset(segs);
}
export function padOwned(rel) {
  const segs = rel.split("/");
  const last = segs[segs.length - 1];
  const lower = last.toLowerCase();
  if (segs.includes(".trash") || lower.endsWith(".odpad.journal") || lower.endsWith(".odboard.journal") || lower.endsWith(".mdproj.journal") || lower.endsWith(".results.json")) return true;
  if (segs.some((s) => s === "" || s.startsWith("."))) return false;
  return padDocName(last) || padAsset(segs);
}

/** `syncIgnored` + 영역이 더 빼는 경로 + (노트 영역이고 `padSkip` 이 있으면) 패드 폴더 밑 패드 영역 몫.
 *  `padSkip`: 패드 폴더의 볼트 기준 경로(`""` = 볼트 뿌리, null/undefined = 없음 — 패드 스위치 끔·폴더가 볼트 밖이면 옛 4c 처럼 패드 문서도 노트가 올린다) */
export const syncIgnoredIn = (area, p, padSkip = null) => {
  if (syncIgnored(p) || !!(area && AREA_IGNORED[area]?.(p))) return true;
  if (area !== "note" || padSkip == null) return false;
  if (padSkip === "") return padOwned(p);
  return p.startsWith(padSkip + "/") && padOwned(p.slice(padSkip.length + 1));
};

const FILE_TYPES = {
  image: /\.(bmp|png|jpg|jpeg|gif|svg|webp|avif)$/i,
  audio: /\.(mp3|wav|m4a|3gp|flac|ogg|oga|opus)$/i,
  video: /\.(mp4|webm|ogv|mov|mkv)$/i,
  pdf: /\.pdf$/i,
};
/** 기기별 선택 동기화. 노트와 구성 파일은 종류 체크에서 빼되 폴더 제외는 적용한다. */
export function syncExcluded(path, filter) {
  const p = path.normalize("NFC");
  if ((filter?.folders || []).some((f) => {
    const folder = normPath(f).normalize("NFC").replace(/\/+$/, "");
    return folder && (p === folder || p.startsWith(folder + "/"));
  })) return true;
  if (p.startsWith(".odyssey/") || MERGEABLE.test(p)) return false;
  const type = Object.keys(FILE_TYPES).find((t) => FILE_TYPES[t].test(p)) || "other";
  return filter?.types?.[type] === false;
}

export const autoSyncEnabled = (conf) => !!conf && conf.auto !== false;

/** 이번 실행의 일만 메모리에 남긴다. 파일 내용·예외 본문·인증 정보는 받지 않는다. */
export function appendSyncLog(log, report, time, failed = false) {
  const actions = { pushed: "올림", pulled: "받음", removed: "지움", deletedRemote: "원격 지움", merged: "합침", conflicts: "충돌 사본", lastModified: "마지막 수정 우선", skipped: "건너뜀", deferred: "미룸", undecryptable: "오류" };
  for (const [key, action] of Object.entries(actions)) for (const item of report[key] || []) {
    const path = key === "undecryptable" ? "" : typeof item === "string" ? item : item.path;
    log.push({ time, action, path, device: key === "pulled" ? report.devices?.[path] || "" : "" });
  }
  if (failed) log.push({ time, action: "오류", path: "", device: "" });
  if (log.length > 500) log.splice(0, log.length - 500);
  return log;
}

const CONFLICT_RE = / \(충돌 [^()/]* \d{4}-\d{2}-\d{2} \d{2}-\d{2}( \d+)?\)(\.[^./]*)?$/;

/** 나무 줄 동기화 표시: "push" 올릴 것 · "conflict" 충돌 사본 · "skip" 건너뜀(20MB 넘음, 큰 파일을 모르는 통로) · "ok" 맞음 · null 대상 아님.
 * f = 색인 {mtime, size}, rec = SyncClient.state.files[path] — 다음 동기화가 올릴지를 mtime·크기로만 본다(내용을 읽지 않음) */
export function fileSyncMark(path, f, rec, bigFiles, area = null, padSkip = null) {
  if (!f || syncIgnoredIn(area, path, padSkip)) return null;
  if (CONFLICT_RE.test(path)) return "conflict";
  if (isBig(f.size) && !bigFiles) return "skip";
  return rec && rec.mtime === f.mtime && rec.size === f.size ? "ok" : "push";
}

/** `폴더/이름 (충돌 기기명 YYYY-MM-DD HH-MM).md` — 이미 있으면 뒤에 2, 3… */
export function conflictName(path, device, when, exists) {
  const slash = path.lastIndexOf("/");
  const folder = slash >= 0 ? path.slice(0, slash + 1) : "";
  const base = path.slice(slash + 1);
  const dot = base.lastIndexOf(".");
  const stem = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot) : "";
  const dev = Array.from(String(device || "기기").replace(/[<>:"|?*\\/()[\]#^\u0000-\u001f]/g, "").trim()).slice(0, 32).join("") || "기기";
  const stamp = `${ymd(when)} ${hm(when, "-")}`;
  for (let n = 1; ; n++) {
    const cand = `${folder}${stem} (충돌 ${dev} ${stamp}${n > 1 ? " " + n : ""})${ext}`;
    if (!exists(cand)) return cand;
  }
}

const reservedCopies = new Map(); // 저장소 식별 → 이름을 받아 쓰는 중인 사본 경로(앱·동기화 공용). 같은 저장소를 가리키는 다른 볼트 객체도 한 집합
export const vaultKey = (v) => `${v.kind}:${typeof v.root === "string" ? v.root : v.id ?? v.name}`;
/** 충돌 사본 이름 할당기 — 앱(reloadDoc)과 동기화가 같이 쓴다. 볼트별 예약 집합 + 쓰기 직전 exists 로 같은 이름을 둘이 덮지 않게 하고, write(경로) 가 끝나면 예약을 푼다. taken(경로): 호출 쪽이 아는 이미 쓴 이름 */
export async function copyNamed(vault, path, device, when, taken, write) {
  const key = vaultKey(vault);
  let held = reservedCopies.get(key);
  if (!held) reservedCopies.set(key, held = new Set());
  const seen = new Set();
  for (;;) {
    const cpath = conflictName(path, device, when, (p) => held.has(p) || seen.has(p) || taken(p));
    held.add(cpath); // 이름 고르기와 예약 사이에 await 가 없다
    try {
      if (await vault.exists(cpath)) { seen.add(cpath); continue; }
      await write(cpath);
      return cpath;
    } finally { held.delete(cpath); }
  }
}

export class SyncError extends Error {
  constructor(msg, status) { super(msg); this.status = status; }
}

/** 볼트가 비어 보일 만큼 한꺼번에 사라져 서버 지움을 멈췄다(디자이너 노트 영역 — 허브 엔진 규칙과 작은 볼트·옮김 처리가 다르다, 연동.md §23). `confirmMassDelete()` 로 한 번만 풀린다.
 * 메시지는 사라진 상황만 말한다 — 푸는 법(앱의 단추 · 명령줄 `--confirm-deletes`)은 부르는 쪽이 덧붙인다 */
export class MassDeleteError extends SyncError {
  constructor(message) { super(message); this.massDelete = true; }
}
/** 알던 파일이 이만큼 이상이어야 '전부 사라짐' 검사를 한다(허브 `MASS_DELETE_MIN`) */
export const MASS_DELETE_MIN = 3;
/** 알던 파일이 이만큼 이상(큰 볼트)이면 절반 넘게 사라질 때, 그보다 작으면 전부 사라질 때만 멈춘다 — 작은 볼트의 평범한 지우기·옮기기를 막지 않게 */
export const MASS_SMALL = 20;

export class SyncApi {
  constructor(base, deviceKey, fetchImpl = globalThis.fetch.bind(globalThis)) {
    this.base = String(base).replace(/\/+$/, "");
    this.key = deviceKey;
    this.fetch = fetchImpl;
    this.bigFiles = true; // SyncClient: 큰 파일을 조각 형식으로 주고받는다. X-Big 을 안 보내는 옛 앱에는 서버가 큰 항목을 감춘다(sync_server.py)
  }

  async call(method, path, { query = {}, body, headers = {}, raw = false, ok = [200] } = {}) {
    if (method === "PUT" && path === "/api/file" && body?.pieces) return this._putBig(query, body, headers, ok);
    const qs = new URLSearchParams(query).toString();
    const h = { ...headers };
    if (this.key) h["X-Device-Key"] = this.key;
    if (this.bigFiles) h["X-Big"] = "1";
    let res;
    for (let tries = 0; ; tries++) {
      try {
        res = await this.fetch(this.base + path + (qs ? "?" + qs : ""), { method, headers: h, body, cache: "no-store" });
      } catch (e) {
        throw new SyncError("동기화 서버에 닿지 못했어요. 서버가 켜져 있는지, 주소가 맞는지 봐 주세요.", 0);
      }
      // 속도 제한(429 + Retry-After 초)만 기다렸다 다시 보낸다. Retry-After 없는 429(등록 잠금 15분)는 그대로 오류
      const wait = res.status === 429 ? Number(res.headers.get("Retry-After") ?? NaN) : NaN;
      if (!(wait >= 0 && wait <= RETRY_MAX_WAIT) || tries >= RETRY_TRIES) break;
      await new Promise((r) => setTimeout(r, wait * 1000));
    }
    if (!ok.includes(res.status)) {
      let msg = `서버 오류(${res.status})`;
      try { msg = (await res.json()).error || msg; } catch { /* 글 없음 */ }
      throw new SyncError(msg, res.status);
    }
    if (raw) return { status: res.status, bytes: new Uint8Array(await res.arrayBuffer()), headers: res.headers };
    return { status: res.status, json: await res.json() };
  }

  static async pair(base, code, name, fetchImpl) {
    const api = new SyncApi(base, null, fetchImpl);
    const r = await api.call("POST", "/api/pair", { body: JSON.stringify({ code, name }), headers: { "Content-Type": "application/json" } });
    return r.json;
  }

  async getVaultHeader() {
    try { return (await this.call("GET", "/api/vault")).json; } catch (e) { if (e.status === 404) return null; throw e; }
  }
  async initVaultHeader(header) {
    return (await this.call("POST", "/api/vault", { body: JSON.stringify(header), headers: { "Content-Type": "application/json" } })).json;
  }
  /** 큰 파일 올리기(body = {size, pieces()}): 시작 → 조각(4MB) 이어 보내기 → 끝내기. 결과는 작은 파일 PUT 과 같은 꼴 {status, json}.
   * 서버는 끝내기 전까지 이 판을 보이지 않고, 끊기면 임시 파일을 버린다. shortcut: 끊기면 처음부터(다음 동기화 때) — 이어 올리기는 끊김이 잦으면 */
  async _putBig(query, body, headers, okCodes) {
    const check = (r) => { if (!okCodes.includes(r.status)) throw new SyncError(`서버 오류(${r.status})`, r.status); return r; };
    const start = await this.call("POST", "/api/upload", { query, ok: [200, 409],
      headers: { "X-Meta": headers["X-Meta"], "X-Hmac": headers["X-Hmac"], "X-Size": String(body.size) } });
    if (start.json.status !== "upload") return check(start); // same · conflict
    const { upload } = start.json;
    try {
      const piece = new Uint8Array(UP_PIECE);
      let fill = 0, offset = 0;
      const send = async (n) => {
        const r = await this.call("PUT", "/api/upload", { query: { upload, offset }, body: n === UP_PIECE ? piece : piece.slice(0, n), headers: { "Content-Type": "application/octet-stream" } });
        offset = r.json.offset;
        fill = 0;
      };
      for await (const c of body.pieces()) {
        for (let at = 0; at < c.length;) {
          if (fill === UP_PIECE) await send(fill);
          const n = Math.min(UP_PIECE - fill, c.length - at);
          piece.set(c.subarray(at, at + n), fill);
          fill += n; at += n;
        }
      }
      if (fill) await send(fill);
      if (offset !== body.size) throw new SyncError("올릴 크기가 맞지 않아요", 500);
    } catch (e) {
      await this.call("DELETE", "/api/upload", { query: { upload } }).catch(() => {}); // 못 지워도 서버가 오래된 임시 파일을 정리한다
      throw e;
    }
    return check(await this.call("POST", "/api/upload/finish", { query: { upload }, ok: [200, 409] }));
  }

  /** 큰 파일 받기: 지금 머리 판 하나에 고정하고 [start, end) 바이트를 범위로 읽는다— SyncClient._pullBig 이 쓰는 계약 */
  async openFile(id) {
    const e = (await this.call("GET", "/api/entry", { query: { id } }).catch((x) => { throw x.status === 404 ? new SyncError("파일이 없습니다", 404) : x; })).json.entry;
    if (e.deleted) throw new SyncError("파일이 없습니다", 404);
    const read = async (start, end) => {
      const r = await this.call("GET", "/api/file", { query: { id, version: e.version }, headers: { Range: `bytes=${start}-${end - 1}` }, raw: true, ok: [200, 206] });
      if (r.bytes.length !== end - start) throw new SyncError("서버가 조각을 다 주지 않았어요", 500);
      return r.bytes;
    };
    return { size: e.size, version: e.version, hmac: e.hmac, meta: e.meta || null, read };
  }

  async devices() { return (await this.call("GET", "/api/devices")).json; }
  /** 지운 파일 목록 [{id, meta, time, version}] — version 은 되살릴 마지막 내용 판(없으면 서버가 목록에서 뺌) */
  async deletedFiles() { return (await this.call("GET", "/api/deleted")).json.files; }
  async revokeDevice(id) { return (await this.call("DELETE", "/api/devices", { query: { id } })).json; }
}

export class SyncClient {
  /**
   * vault: 볼트 어댑터, api: SyncApi, keys: {encKey, macKey}, deviceName: 충돌 이름에 쓰는 기기 이름
   * state: {cursor, files:{경로:{id, version, hmac, mtime, size}}} — 부르는 쪽이 저장한다(saveState)
   */
  /** baseStore: {get(id), put(id, bytes), del(id)} — 마지막으로 맞춘 글 파일 내용(기준본)을 볼트 밖에 암호문으로 둔다. 없거나 비어도 지금 동작(충돌 사본) */
  constructor({ vault, api, keys, header = null, deviceName, state, saveState, now = () => new Date(), onProgress = null, baseStore = null, filter = null, conflict = "merge", auto = true, log = [], area = null, padSkip = null }) {
    this.padSkip = padSkip; // 패드 폴더의 볼트 기준 경로(디자이너 `sync_link` 의 `pad_skip`) — 그 밑 계산서 파일은 패드 영역이 맡아 이 클라이언트가 올리지 않는다(R0739 4d). 연결 정보가 바뀌면 부르는 쪽이 갱신한다
    this.area = area; // 디자이너 동기화 영역("note" — 선 위 경로 앞머리·볼트 확인문이 디자이너 것). null = 옛 노트 동기화 그대로
    this.prefix = areaPrefix(area);
    this.checkText = area ? DESIGNER_CHECK_TEXT : undefined;
    this.log = log; // state·saveState에는 넣지 않는 이번 앱 실행의 목록
    this.filter = filter;
    this.conflict = conflict;
    this.auto = auto;
    this.header = header;
    this.baseStore = baseStore;
    this.vault = vault;
    this.api = api;
    this.keys = keys;
    this.deviceName = deviceName;
    // bigAware: 큰 파일을 아는 판이 만든 상태 표시. 없으면(옛 판 앱이 만든 상태) 첫 동기화가 커서를 0 으로 되돌려 한 번 전체를 훑는다 — 옛 판 앱에는 서버가 큰 항목을 감추고 커서만 앞서 보냈다
    this.state = state || { cursor: 0, files: {}, bigAware: true };
    // 프로토타입 없는 객체: 'constructor'·'__proto__' 같은 파일 이름이 상속 속성을 기록으로 읽지 않게
    this.state.files = Object.assign(Object.create(null), this.state.files);
    this.saveState = saveState || (async () => {});
    this.now = now;
    // 진행: {files:{phase:'scan'|'push'|'pull', done, total, pushed, pulled}} + 큰 파일 조각 중이면 {path, done, total}(바이트). 끝나면 null.
    // 파일마다 불리므로 화면은 부르는 쪽이 묶어서 그린다(app.js).
    this.onProgress = onProgress;
    this.onPull = null; // 앱 훅(_land 설명) — 부르는 쪽이 동기화 동안만 건다
    this._files = null;
    this._big = null;
    this.running = false;
  }

  /** 이 영역에서 동기화하지 않는 경로 */
  _ign(p) { return syncIgnoredIn(this.area, p, this.padSkip); }
  /** 로컬 경로 → 선 위 경로(파일 id·메타 경로의 바탕) */
  _wire(p) { return this.prefix + p; }
  /** 선 위 경로 → 로컬 경로. 이 영역 앞머리가 아니면 null(다른 영역의 항목 — 조용히 건너뜀) */
  _unwire(p) { return this.prefix ? (p.startsWith(this.prefix) ? p.slice(this.prefix.length) : null) : p; }

  /** 내용 표식: 큰 파일은 조각씩 읽어 조각 형식 표식 */
  _mac(path, size) {
    if (!isBig(size)) return this.vault.read(path).then((b) => contentMac(this.keys, b));
    return bigContentMac(this.keys, size, (a, b) => this.vault.readRange(path, a, b), (done) => this._progress(path, done, size));
  }

  _progress(path, done, total) { this._big = done < total ? { path, done, total } : null; this._emit(); }
  _step(phase, done, total) { this._files = { ...this._files, phase, done, total }; this._emit(); }
  _emit() { if (this.onProgress && (this._big || this._files)) this.onProgress({ ...this._big, files: this._files && { ...this._files } }); }

  _bigBody(path, id, local) {
    const size = local.size;
    return { size: bigCipherSize(size), pieces: () => encryptBig(this.keys, id, size, (a, b) => this.vault.readRange(path, a, b), local.hmac, (d) => this._progress(path, d, size)) };
  }

  async _copyBig(from, to, size) {
    const vault = this.vault;
    await vault.writeChunks(to, (async function* () {
      for (let at = 0; at < size; at += BIG_CHUNK) yield await vault.readRange(from, at, Math.min(size, at + BIG_CHUNK));
    })());
  }

  async _scan(skipped) {
    const out = new Map();
    const list = await this.vault.list();
    let i = 0;
    for (const f of list) {
      this._step("scan", ++i, list.length);
      if (f.kind !== "file" || this._ign(f.path) || syncExcluded(f.path, this.filter)) continue;
      if (isBig(f.size) && !this.api.bigFiles) { skipped.push(f.path); continue; }
      const st = this.state.files[f.path];
      if (st && st.mtime === f.mtime && st.size === f.size && st.hmac) out.set(f.path, { hmac: st.hmac, mtime: f.mtime, size: f.size });
      else out.set(f.path, { hmac: await this._mac(f.path, f.size), mtime: f.mtime, size: f.size });
    }
    return out;
  }

  /** 바뀐 경로(볼트 takeTouched)만 디스크에서 보고 나머지는 기록 그대로 — 결과 {scan, paths(올릴 것 확인 대상)}.
   *  폴더가 바뀌었으면(옮겨 옴 등) 안을 모르므로 null → 전체 훑기 */
  async _scanSome(touched, skipped) {
    const out = new Map();
    for (const [p, r] of Object.entries(this.state.files)) out.set(p, { hmac: r.hmac, mtime: r.mtime, size: r.size });
    const paths = new Set();
    for (const t of touched) { paths.add(t); for (const p of out.keys()) if (p.startsWith(t + "/")) paths.add(p); }
    for (const p of this._skipped || []) if (!paths.has(p)) skipped.push(p);
    let i = 0;
    for (const p of paths) {
      this._step("scan", ++i, paths.size);
      if (this._ign(p) || syncExcluded(p, this.filter)) { paths.delete(p); continue; }
      const st = await this.vault.stat(p);
      if (st && st.kind !== "file") return null;
      const rec = this.state.files[p];
      if (!st || (isBig(st.size) && !this.api.bigFiles)) { out.delete(p); if (st) skipped.push(p); continue; }
      if (rec && rec.mtime === st.mtime && rec.size === st.size && rec.hmac) continue;
      out.set(p, { hmac: await this._mac(p, st.size), mtime: st.mtime, size: st.size });
    }
    return { scan: out, paths };
  }

  async _localMac(path) {
    const st = await this.vault.stat(path);
    if (!st || st.kind !== "file") return null;
    const rec = this.state.files[path];
    if (rec && rec.mtime === st.mtime && rec.size === st.size) return rec.hmac;
    return this._mac(path, st.size);
  }

  /** seen: hmac 을 잰 때의 {mtime, size} — 지금 파일이 그와 다르면(전송 중 편집) mtime·size -1 로 남겨 다음 훑기가 다시 잰다 */
  async _record(path, id, version, hmac, seen, verify) {
    const st = await this.vault.stat(path);
    let same = st && (!seen || (st.mtime === seen.mtime && st.size === seen.size));
    // verify: 받아 쓴 판의 내용 표식 — 쓴 직후 다른 쓰기(앱 강제 저장)가 끼었으면 그 stat 을 받은 판 표식에 붙이지 않는다(-1 → 다음 훑기가 다시 재서 편집을 올린다)
    if (same && verify && st.kind === "file" && (await this._mac(path, st.size)) !== verify) same = false;
    this.state.files[path] = { id, version, hmac, mtime: same ? st.mtime : st ? -1 : 0, size: same ? st.size : st ? -1 : 0 };
    if (this.state.restored) delete this.state.restored[path];
    this._dirty = true;
  }
  _forget(path) { delete this.state.files[path]; this._dirty = true; }
  /** 지운 파일을 되살린 뒤 안 고친 파일은 되살린 시각이 아니라 그 판의 원래 수정 시각으로 본다(restoreDeleted) */
  _editTime(path, local) {
    const r = this.state.restored?.[path];
    return r && r.at === local.mtime && r.size === local.size ? r.mtime : local.mtime;
  }
  /** 파일 하나를 맞출 때마다 상태 저장 — 도중에 꺼져도 맞춘 파일의 기록이 남아 다음 번에 충돌 사본·지운 파일 되살리기가 없게.
   *  안 바뀐 파일은 저장하지 않으므로 부담은 주고받은 파일 수만큼(그 파일의 네트워크 왕복보다 작음) */
  async _saveDirty() { if (this._dirty) { await this.saveState(this.state); this._dirty = false; } }

  /** 기준본 남기기(글 파일만, 암호문). 실패해도 동기화는 이어 간다 — 기준본이 없으면 지금 동작일 뿐 */
  async _saveBase(path, id, plain) {
    if (!this.baseStore) return;
    try {
      if (plain && mergeable(path, plain.length)) await this.baseStore.put(id, await encryptFile(this.keys, id, plain));
      else await this.baseStore.del(id);
    } catch { /* 기준본 없음 = 지금 동작 */ }
  }

  /** 기준본 읽기: 기록의 내용 표식과 맞을 때만(낡은 기준본으로 합치지 않게) */
  async _loadBase(rec) {
    if (!this.baseStore || !rec) return null;
    try {
      const blob = await this.baseStore.get(rec.id);
      if (!blob) return null;
      const plain = await decryptFile(this.keys, rec.id, blob);
      return (await contentMac(this.keys, plain)) === rec.hmac ? plain : null;
    } catch { return null; }
  }

  /** 충돌(409)에서 3방향 병합을 먼저 해 본다. 합쳤으면 그 판을 서버 판 위에 다시 올리고 true, 못 합치면 false(충돌 사본으로) */
  async _tryMerge(path, rec, bytes, current, report, scan) {
    if (this.conflict === "copy" || !bytes || current.deleted || !mergeable(path, bytes.length)) return false;
    const base = await this._loadBase(rec);
    if (!base && !/\.(json|canvas)$/i.test(path)) return false;
    const r = await this.api.call("GET", "/api/file", { query: { id: current.id }, raw: true });
    let theirs, merged;
    try {
      theirs = await decryptFile(this.keys, current.id, r.bytes);
      merged = base ? mergeText(path, utf8.decode(base), utf8.decode(bytes), utf8.decode(theirs), true)
        : mergeJson("{}", utf8.decode(bytes), utf8.decode(theirs), true);
    } catch { return false; } // 풀리지 않거나 글이 아님
    const hmac = await contentMac(this.keys, theirs);
    if (merged === null || merged === undefined || (r.headers.get("X-Hmac") && r.headers.get("X-Hmac") !== hmac)) return false;
    const out = enc.encode(merged);
    // GET 사이 로컬이 또 바뀌었으면 덮지 않고 미룬다(기록은 그대로라 다음 번에 다시 합친다)
    if (!(await this._land(path, out, undefined, await contentMac(this.keys, bytes)))) { report.deferred.push(path); return true; }
    // 기록은 서버 판(기준)으로 — 표식이 내 파일과 달라 아래 올리기에서 합친 판이 그 위에 올라간다. mtime -1 은 훑기 지름길 막기
    const version = Number(r.headers.get("X-Version")) || current.version;
    this.state.files[path] = { id: current.id, version, hmac, mtime: -1, size: -1 };
    await this._saveBase(path, current.id, theirs);
    const st = await this.vault.stat(path);
    const local = { hmac: await contentMac(this.keys, out), mtime: st ? st.mtime : 0, size: out.length };
    scan.set(path, local);
    report.merged.push(path);
    await this._push(path, this.state.files[path], local, report, scan);
    return true;
  }

  /** 자동 병합 뒤 남은 충돌은 수정 시각으로 판단한다. 동률·시각 없음은 사본으로 보존한다. */
  async _resolveConflict(path, rec, bytes, local, current, report, scan) {
    if (this.conflict === "copy" || current.deleted) return false;
    if (await this._tryMerge(path, rec, bytes, current, report, scan)) return true;
    let remoteTime;
    try { remoteTime = (await decryptMeta(this.keys, current.id, current.meta)).mtime; } catch { return false; }
    const localTime = this._editTime(path, local);
    if (!Number.isFinite(localTime) || !Number.isFinite(remoteTime) || localTime <= 0 || remoteTime <= 0 || localTime === remoteTime) return false;
    if ((await this._curMac(path)) !== local.hmac) { report.deferred.push(path); return true; }
    const completed = report.pulled.length + report.pushed.length;
    if (localTime < remoteTime) {
      await this._pullOne(path, current, report, local.hmac, true);
    } else {
      // 원격 판을 부모로 새 판을 만든다. 진 원격 판은 서버 판 이력에 남는다.
      const next = { id: current.id, version: current.version, hmac: current.hmac, mtime: -1, size: -1 };
      this.state.files[path] = next;
      await this._push(path, next, local, report, scan);
    }
    if (report.pulled.length + report.pushed.length > completed) report.lastModified?.push(path);
    return true;
  }

  /** 받은 이름을 이 기기의 이름으로(검토 A4): 같은 id 를 다른 정규화(NFC/NFD)로 기록했거나 아직 안 올린 같은 모양 파일이 있으면 그 이름.
   *  옛 판에서 이미 둘로 갈린 id(id 가 다름)는 그대로 둘 — 합치면 어느 쪽 내용을 버릴지 정해야 해서 */
  _localName(path, id, names) {
    if (this.state.files[path] || names.scan.has(path)) return path;
    for (const p of names.get(path.normalize("NFC")) || []) {
      const rec = this.state.files[p];
      if (rec ? rec.id === id : names.scan.has(p)) return p;
    }
    return path;
  }

  /** 받기 시작 때 한 번: NFC 이름 → 이 기기 이름들(기록·훑기), ASCII 만인 이름은 갈릴 일이 없어 뺀다 */
  _nfcNames(scan) {
    const m = new Map();
    for (const p of new Set([...Object.keys(this.state.files), ...scan.keys()])) {
      if (!/[^\x00-\x7f]/.test(p)) continue;
      const k = p.normalize("NFC");
      m.set(k, [...(m.get(k) || []), p]);
    }
    m.scan = scan;
    return m;
  }

  /** 기준 판: 기록해 둔 순번 */
  _base(id, rec) { return { id, base: rec ? rec.version : 0 }; }

  /** 충돌 사본 이름을 공용 할당기로 받아 write(경로) 로 쓴다 */
  _copyName(path, scan, write) {
    return copyNamed(this.vault, path, this.deviceName, this.now(), (p) => scan.has(p) || !!this.state.files[p], write);
  }

  /** 받은(합친) 바이트를 이 기기 파일로 쓴다. localMac 이 있으면 쓰기 직전에 로컬이 그대로인지 보고 바뀌었으면 false(미룸).
   *  앱 훅 onPull(경로, 바이트, {write, check, del, big}) 가 이 경로를 맡으면(열린 노트) 앱 경로 큐 안에서 메모리 병합·쓰기를 한다: true 맡아 씀 · "defer" 그사이 바뀜 · false 맡지 않음(여기서 씀).
   *  write() 가 false 면 쓰기 직전 검사에서 로컬이 바뀐 것(미룸). del: 지우기(휴지통)를 같은 줄 안에서 */
  async _land(path, bytes, mtime, localMac, del = false, preserve = false) {
    const check = async () => localMac === undefined || (await this._curMac(path)) === localMac;
    const write = async () => {
      if (!(await check())) return false;
      if (del || preserve) await this.vault.trash(path);
      if (!del) await this.vault.write(path, bytes, mtime === undefined ? undefined : { mtime });
      return true;
    };
    if (this.onPull) {
      const r = await this.onPull(path, bytes, { write, check, del });
      if (r === "defer") return false;
      if (r) return true;
    }
    if (!(await check())) return false;
    return write();
  }

  async _push(path, rec, local, report, scan) {
    const id = rec ? rec.id : await pathId(this.keys, this._wire(path));
    const big = isBig(local.size);
    let bytes, hmac, blob, seen = local;
    if (big) { hmac = local.hmac; blob = this._bigBody(path, id, local); } // 표식은 훑기 때 조각씩 잰 값, 올리며 다시 재어 다르면 멈춤
    else {
      seen = await this.vault.stat(path); // 읽기 직전 상태 — 올린 바이트의 mtime·size
      bytes = await this.vault.read(path);
      hmac = await contentMac(this.keys, bytes);
      blob = await encryptFile(this.keys, id, bytes);
    }
    const meta = await encryptMeta(this.keys, id, { path: this._wire(path), mtime: this._editTime(path, local), device: Array.from(this.deviceName || "").slice(0, 64).join("") });
    const r = await this.api.call("PUT", "/api/file", {
      query: this._base(id, rec), body: blob,
      headers: { "Content-Type": "application/octet-stream", "X-Meta": meta, "X-Hmac": hmac }, ok: [200, 409],
    });
    if (r.status === 200) {
      await this._record(path, id, r.json.entry.version, hmac, seen);
      await this._saveBase(path, id, bytes);
      if (r.json.status === "ok") { report.pushed.push(path); this._files.pushed++; this._emit(); }
      return;
    }
    // 기기별 병합·수정 시각 우선 판단. 사본 모드·동률·시각 없음은 기존 이름 규칙으로 두 판을 남긴다.
    if (await this._resolveConflict(path, rec, bytes, { ...seen, hmac }, r.json.current, report, scan)) return;
    const cpath = await this._copyName(path, scan, (c) => (big ? this._copyBig(path, c, local.size) : this.vault.write(c, bytes)));
    scan.set(cpath, { hmac, mtime: 0, size: big ? local.size : bytes.length });
    await this._push(cpath, null, scan.get(cpath), report, scan);
    await this._pullOne(path, r.json.current, report, hmac); // 올린 뒤 로컬이 또 바뀌었으면 덮지 않는다
    report.conflicts.push({ path, savedAs: cpath });
  }

  /** localMac: 받기 판단 때의 로컬 표식(없으면 null) — 주면 쓰기 직전에 다시 재어 그사이 로컬이 바뀌었으면 덮지 않고 미룬다 */
  async _pullOne(path, entry, report, localMac, preserve = false) {
    if (entry.deleted) {
      if (await this.vault.exists(path)) {
        if (!(await this._land(path, null, undefined, localMac, true))) { report.deferred.push(path); return; } // 그사이 로컬이 바뀌었으면(강제 저장 등) 지우지 않는다
        report.removed.push(path);
      }
      this._forget(path);
      await this._saveBase(path, entry.id, null);
      return;
    }
    if (this.api.bigFiles && entry.size > BIG_CIPHER_MIN) return this._pullBig(path, entry, report, localMac, preserve);
    const r = await this.api.call("GET", "/api/file", { query: { id: entry.id }, raw: true });
    if (preserve && Number(r.headers.get("X-Version")) !== entry.version) { report.deferred.push(path); return; }
    let plain;
    try { plain = await decryptFile(this.keys, entry.id, r.bytes); }
    catch (err) { report.undecryptable.push(entry.id); return; } // 덮어쓰지 않는다
    const hmac = await contentMac(this.keys, plain);
    const expect = r.headers.get("X-Hmac");
    if (expect && expect !== hmac) { report.undecryptable.push(entry.id); return; }
    const meta = await this._readMeta(entry.id, r.headers.get("X-Meta") || entry.meta);
    const mtime = meta.mtime;
    if (!(await this._land(path, plain, mtime, localMac, false, preserve))) { report.deferred.push(path); return; }
    await this._record(path, entry.id, Number(r.headers.get("X-Version")) || entry.version, hmac, undefined, this.onPull ? hmac : undefined);
    await this._saveBase(path, entry.id, plain);
    report.pulled.push(path);
    if (report.devices) report.devices[path] = typeof meta.device === "string" ? meta.device : "";
    if (this._files) { this._files.pulled++; this._emit(); }
  }

  /** 지금 로컬 파일의 내용 표식(파일이 없거나 폴더면 null) */
  async _curMac(path) {
    const st = await this.vault.stat(path);
    return st && st.kind === "file" ? this._mac(path, st.size) : null;
  }

  /** 큰 파일 받기: 머리 판 하나에 고정해 조각씩 받아 풀고, 표식까지 맞은 뒤에만 파일을 바꾼다. localMac 은 _pullOne 과 같음(바꾸기 직전에 검사) */
  async _pullBig(path, entry, report, localMac, preserve = false) {
    const f = await this.api.openFile(entry.id);
    if (preserve && f.version !== entry.version) { report.deferred.push(path); return; }
    const meta = await this._readMeta(entry.id, f.meta || entry.meta);
    const mtime = meta.mtime;
    const total = bigPlainSize(f.size);
    const check = async () => localMac === undefined || (await this._curMac(path)) === localMac;
    const chunks = () => decryptBig(this.keys, entry.id, f.size, f.read, f.hmac, (d) => this._progress(path, d, total));
    try {
      const before = async () => { if (!(await check())) return false; if (preserve) await this.vault.trash(path); return true; };
      const write = async () => (await this.vault.writeChunks(path, chunks(), { mtime, before })) !== false;
      let landed = false;
      if (this.onPull) {
        // 열린 큰 노트: 메모리에 모아 합치지 않는다 — 조각씩 디스크에 쓰는 일만 앱 경로 큐 안에서 하고, 앱은 두 판을 충돌 사본으로 모두 남긴다(write() 가 false 면 쓰기 직전 검사에서 미룸)
        const r = await this.onPull(path, null, { check, write, big: true });
        if (r === "defer") { report.deferred.push(path); return; }
        landed = !!r;
      }
      if (!landed && !(await write())) {
        report.deferred.push(path);
        return;
      }
    } catch (err) {
      this._progress(path, 1, 1);
      if (err instanceof DecryptError) { report.undecryptable.push(entry.id); return; } // 덮어쓰지 않는다
      throw err;
    }
    await this._record(path, entry.id, f.version || entry.version, f.hmac, undefined, this.onPull ? f.hmac : undefined);
    report.pulled.push(path);
    if (report.devices) report.devices[path] = typeof meta.device === "string" ? meta.device : "";
    if (this._files) { this._files.pulled++; this._emit(); }
  }

  /** 한 번 맞추기. 결과: {pushed, pulled, removed, deletedRemote, conflicts, merged(합친 글 파일), deferred} */
  async sync({ pullOnly = false } = {}) {
    if (this.running) throw new SyncError("이미 동기화하고 있어요.");
    this.running = true;
    const report = { pushed: [], pulled: [], removed: [], deletedRemote: [], conflicts: [], merged: [], deferred: [], undecryptable: [], skipped: [], lastModified: [], devices: Object.create(null) };
    let failed = false;
    this._files = { phase: "scan", done: 0, total: 0, pushed: 0, pulled: 0 };
    this._big = null;
    try {
      const filterKey = JSON.stringify(this.filter || null);
      const oldKey = this.state.filterKey ?? "null";
      if (oldKey !== filterKey) { this.state.cursor = 0; this._fullAt = 0; }
      if (!this.state.bigAware) this.state.cursor = 0; // 이미 가진 판(rec.version >= e.version)은 아래 받기가 건너뛴다
      // 틀린 키로 올려 서버를 더럽히지 않게 먼저 확인한다
      const header = this.header || await this.api.getVaultHeader();
      if (!header) throw new SyncError("서버에 볼트 암호가 아직 정해지지 않았어요.");
      await verifyKeys(this.keys, header, this.checkText);
      const touched = Date.now() - (this._fullAt || 0) < FULL_SCAN_MS ? this.vault.takeTouched?.() : null;
      if (!touched) this.vault.takeTouched?.(); // 전체 훑기 — 그 전에 쌓인 바뀐 경로는 버린다
      const some = touched && await this._scanSome(touched, report.skipped);
      if (!some) { report.skipped.length = 0; this._fullAt = Date.now(); }
      const scan = some ? some.scan : await this._scan(report.skipped);
      this._skipped = [...report.skipped];
      const big = new Set(report.skipped); // 커진 파일을 지운 것으로 보고 서버 판을 지우지 않게 아예 건드리지 않는다
      if (oldKey !== filterKey) {
        // 제외하는 동안 지운 로컬 사본이 제외를 풀 때 원격 삭제로 올라가지 않게, 풀린 경로 가운데 로컬에 없는 것만 기록을 잊어 다시 받는다
        // (로컬에 남은 것은 기록을 둬야 그사이 원격 변경을 충돌 없이 받는다). 훑기가 실패하면 filterKey 를 안 바꿔 다음 번에 다시 한다
        const old = JSON.parse(oldKey);
        for (const p of Object.keys(this.state.files)) if (!scan.has(p) && !big.has(p) && syncExcluded(p, old) && !syncExcluded(p, this.filter)) this._forget(p);
        this.state.filterKey = filterKey;
      }
      // ① 올리기·지우기 — 바뀐 경로만 볼 때는 그 경로만
      const paths = some ? some.paths : new Set([...scan.keys(), ...Object.keys(this.state.files)]);
      if (!pullOnly && this.area) this._checkMassDelete(scan, paths, big); // 디자이너 영역은 볼트가 통째로 비어 보이면 서버 지움을 멈춘다(영역마다, 설계 §5.3)
      let k = 0;
      for (const path of pullOnly ? [] : [...paths].sort()) {
        this._step("push", ++k, paths.size);
        if (big.has(path) || this._ign(path) || syncExcluded(path, this.filter)) continue; // 옛 판이 뺀 경로에 남긴 기록으로 원격을 지우지 않게
        await this._saveDirty();
        const rec = this.state.files[path];
        const local = scan.get(path);
        if (!local && !rec) continue;
        if (local && rec && local.hmac === rec.hmac) { rec.mtime = local.mtime; rec.size = local.size; continue; }
        if (!local) {
          const meta = await encryptMeta(this.keys, rec.id, { path: this._wire(path), mtime: this.now().getTime(), device: Array.from(this.deviceName || "").slice(0, 64).join("") });
          const r = await this.api.call("DELETE", "/api/file", { query: this._base(rec.id, rec), headers: { "X-Meta": meta }, ok: [200, 409] });
          if (r.status === 200) { this._forget(path); report.deletedRemote.push(path); await this._saveBase(path, rec.id, null); }
          else await this._pullOne(path, r.json.current, report); // 다른 기기가 고친 판이 있어 되살린다
          continue;
        }
        await this._push(path, rec, local, report, scan);
      }
      // ② 받기
      const ch = (await this.api.call("GET", "/api/changes", { query: { since: this.state.cursor || 0 } })).json;
      let m = 0;
      const names = this._nfcNames(scan);
      // 지움을 먼저: 대소문자만 바꾼 이름(note.md → Note.md)이 대소문자 무시 볼트에서 새 이름을 받은 뒤 옛 이름 지움으로 같은 파일을 휴지통에 넣지 않게(검토 A3)
      ch.entries.sort((x, y) => Number(!!y.deleted) - Number(!!x.deleted));
      for (const e of ch.entries) {
        this._step("pull", ++m, ch.entries.length);
        await this._saveDirty();
        let path;
        let wirePath;
        try {
          wirePath = normPath((await decryptMeta(this.keys, e.id, e.meta)).path);
          if (wirePath.includes("\0")) throw new Error("경로에 쓸 수 없는 글자(NUL)가 있어요");
          path = this._unwire(wirePath);
        }
        catch (err) { report.undecryptable.push(e.id); continue; } // 망가진 항목은 건너뛰고 알린다
        if (path === null) continue; // 다른 영역(허브·패드)의 항목 — 내 몫이 아니라 알리지도 않고 건너뛴다
        // 디자이너 영역은 파일 id 가 선 위 경로의 pathId 여야 한다 — 어긋난 항목(서버·다른 기기가 임의 id 에 경로를 심은 것)은 허브 엔진처럼 건너뛴다. 옛 노트 동기화는 옛 판에서 갈린 id 를 그대로 받는다
        if (this.area && e.id !== await pathId(this.keys, wirePath)) { report.undecryptable.push(e.id); continue; }
        if (!path || this._ign(path) || syncExcluded(path, this.filter) || big.has(path)) continue;
        path = this._localName(path, e.id, names);
        const rec = this.state.files[path];
        if (rec && rec.version >= e.version) continue;
        const lh = await this._localMac(path);
        if ((lh || null) !== (rec ? rec.hmac : null)) {
          // 목록에 이 이름 그대로 있을 때만 '이미 같음'(대소문자 무시 볼트는 다른 대소문자 이름도 열려 같아 보임 — 기록하면 다음 번에 지움으로 감)
          if (!e.deleted && lh === e.hmac && scan.has(path)) { await this._record(path, e.id, e.version, lh); continue; }
          if (pullOnly && lh && !e.deleted) {
            // 이전 전 받기: 내 수정은 로컬 충돌 사본으로 남기고 원격 최신 판을 받는다. 원격 쓰기는 하지 않는다.
            const st = await this.vault.stat(path);
            const cpath = await this._copyName(path, scan, (c) => (isBig(st.size) ? this._copyBig(path, c, st.size) : this.vault.read(path).then((b) => this.vault.write(c, b))));
            scan.set(cpath, { hmac: lh, mtime: 0, size: st.size });
            await this._pullOne(path, e, report);
            report.conflicts.push({ path, savedAs: cpath });
            continue;
          }
          report.deferred.push(path); // 동기화 중에 고친 파일 — 다음 번에 올린다
          continue;
        }
        await this._pullOne(path, e, report, lh || null);
      }
      this.state.cursor = ch.cursor;
      this.state.bigAware = true; // 끝까지 맞춘 뒤에만 — 실패하면 다음 번에도 0 부터
      return report;
    } catch (e) {
      failed = true;
      this._fullAt = 0; // 가져간 바뀐 경로를 다 못 맞췄을 수 있다 → 다음 번은 전체 훑기
      throw e;
    } finally {
      try { await this.saveState(this.state); }
      catch (e) { failed = true; this._fullAt = 0; throw e; }
      finally {
        appendSyncLog(this.log, report, this.now().getTime(), failed);
        this._massOk = false;
        this.running = false;
        this._files = this._big = null;
        this.onProgress?.(null);
      }
    }
  }

  /** 볼트가 비어 보이면(드라이브가 끊김·폴더가 통째로 사라짐) 서버에서 지우기 전에 멈춘다.
   * 알던 파일(`known`) 가운데 이번에 사라진 것(`gone`)이 — `MASS_SMALL` 개 미만 볼트는 전부, 그 이상 볼트는 절반 넘게 — 이고 `known >= MASS_DELETE_MIN` 일 때.
   * 같은 맞춤에서 새로 나타난 경로와 내용(hmac)이 같은 것은 이름 바꾸기·옮기기로 보고 사라진 것에서 뺀다(내용 해시 한 개당 한 번씩만 짝지음) */
  _checkMassDelete(scan, paths, big) {
    if (this._massOk) return;
    let known = 0;
    const goneRecs = [];
    for (const p of Object.keys(this.state.files)) {
      if (big.has(p) || this._ign(p) || syncExcluded(p, this.filter)) continue;
      known++;
      if (paths.has(p) && !scan.has(p)) goneRecs.push(this.state.files[p]);
    }
    if (known < MASS_DELETE_MIN || !goneRecs.length) return;
    const fresh = new Map(); // 기록이 없던 새 경로의 내용 해시 → 개수
    for (const [p, f] of scan) if (!this.state.files[p] && f.hmac) fresh.set(f.hmac, (fresh.get(f.hmac) || 0) + 1);
    let gone = 0;
    for (const r of goneRecs) {
      const n = r.hmac ? fresh.get(r.hmac) : 0;
      if (n) fresh.set(r.hmac, n - 1); else gone++;
    }
    const stop = known < MASS_SMALL ? gone === known : gone * 2 > known;
    if (stop) throw new MassDeleteError(`이 PC 에서 노트 ${known}개 중 ${gone}개가 한꺼번에 사라졌어요(볼트 폴더가 비어 보여요). 볼트 폴더에 잠시 닿지 못하는 것일 수 있어요 — 닿게 한 뒤 다시 맞추면 저절로 이어져요. 정말 지운 것이면 서버에서 지우고 다른 기기에서도 지워져요.`);
  }

  /** 사용자가 "지운 것이 맞아요" 를 눌렀을 때: 다음 한 번의 맞춤만 '한꺼번에 사라짐' 멈춤을 건너뛴다(그 뒤에는 다시 지킨다) */
  confirmMassDelete() { this._massOk = true; }

  async _readMeta(id, meta) {
    try { return await decryptMeta(this.keys, id, meta); } catch { return {}; }
  }

  logError() { appendSyncLog(this.log, {}, this.now().getTime(), true); }

  /** 첫 연결 전 읽기만 한다. 취소하면 상태·파일·원격을 전혀 바꾸지 않는다. */
  async confirmConnection(confirm) {
    if (this.connectionConfirmed || Object.keys(this.state.files).length) return true;
    const local = (await this.vault.list()).filter((f) => f.kind === "file" && !this._ign(f.path));
    if (!local.length) return true;
    let remote = (await this.api.call("GET", "/api/changes", { query: { since: 0 } })).json.entries;
    if (this.area) { // 디자이너 영역: 내 앞머리(`note/`) 항목만 '원격 있음' 으로 센다 — 허브·패드 항목뿐인 서버에 묻지 않는다
      const mine = [];
      for (const e of remote) { try { if (this._unwire(normPath((await decryptMeta(this.keys, e.id, e.meta)).path)) !== null) mine.push(e); } catch { /* 풀 수 없는 항목은 세지 않는다 */ } }
      remote = mine;
    }
    if (!remote.length) return true;
    // 앱이 만든 환영 노트뿐인 새 볼트는 묻지 않는다. 원격의 환영 노트가 내용이 다르면(다른 기기에서 고쳐 씀) 덮일 수 있으니 묻는다
    if (local.every((f) => f.path === "환영해요.md")) {
      const id = await pathId(this.keys, this._wire("환영해요.md"));
      const e = remote.find((e) => e.id === id && !e.deleted);
      if (!e || e.hmac === await this._curMac("환영해요.md")) return true;
    }
    this.connectionConfirmed = !!(await confirm());
    return this.connectionConfirmed;
  }

  async history(path) {
    const id = this.state.files[path]?.id || await pathId(this.keys, this._wire(path));
    const versions = (await this.api.call("GET", "/api/history", { query: { id } })).json.versions;
    return { id, versions: await Promise.all(versions.map(async (v) => {
      let device = v.device || ""; // 메타가 없는 옛 판은 서버가 적은 등록 이름
      try { const meta = await decryptMeta(this.keys, id, v.meta); if (typeof meta.device === "string") device = meta.device; } catch { /* 옛 판에는 메타가 없을 수 있음 */ }
      return { ...v, device, restorable: v.size <= BIG_CIPHER_MIN || !!v.hmac };
    })) };
  }

  /** 묘비 머리와 그 사슬의 마지막 내용 판. 지원하지 않는 통로는 null. */
  async deletedFiles() {
    if (!this.api.deletedFiles) return null;
    const out = [];
    for (const item of await this.api.deletedFiles()) {
      const meta = await this._readMeta(item.id, item.meta);
      const path = this._unwire(normPath(meta.path || ""));
      if (!path || this._ign(path) || syncExcluded(path, this.filter)) continue;
      out.push({ path, time: item.time, device: typeof meta.device === "string" ? meta.device : "", version: item.version });
    }
    return out.sort((a, b) => b.time - a.time);
  }

  async restoreDeleted(path) {
    if (await this.vault.exists(path)) throw new SyncError("같은 경로에 파일이 있어 되살리지 않았어요.");
    const item = (await this.deletedFiles())?.find((f) => f.path === path);
    if (!item?.version) throw new SyncError("되살릴 판이 남아 있지 않아요.");
    const h = await this.history(path);
    const version = h.versions.find((v) => v.version === item.version);
    const meta = await this._readMeta(h.id, version?.meta);
    const bytes = await this.fetchVersion(path, item.version);
    await restoreVersionBytes(this.vault, path, bytes, { missingOnly: true, mtime: Number.isFinite(meta.mtime) ? meta.mtime : undefined });
    // 설치 앱 볼트(TauriVault.write)는 mtime 을 못 맞춘다 — 원래 수정 시각을 상태에 적어 올리기·충돌 판정이 쓰게 한다(_editTime)
    const st = await this.vault.stat(path);
    if (st && Number.isFinite(meta.mtime) && st.mtime !== meta.mtime) (this.state.restored ||= {})[path] = { mtime: meta.mtime, at: st.mtime, size: st.size };
    this._forget(path);
    await this._saveDirty(); // 다음 동기화 전에 앱이 꺼져도 잊은 기록·원래 수정 시각이 남게
  }

  async fetchVersion(path, version) {
    const id = this.state.files[path]?.id || await pathId(this.keys, this._wire(path));
    const r = await this.api.call("GET", "/api/file", { query: { id, version }, raw: true });
    if (this.api.bigFiles && r.bytes.length > BIG_CIPHER_MIN) {
      const h = await this.history(path);
      const v = h.versions.find((v) => v.version === version);
      if (!v?.hmac) throw new SyncError("큰 파일은 아직 되살릴 수 없어요.");
      const size = bigPlainSize(r.bytes.length);
      if (size <= 0) throw new DecryptError("암호문 모양이 맞지 않아요.");
      // 판 보기의 바이트 반환 계약은 유지하되, 복호화·인증은 큰 파일 받기와 같은 조각 풀기를 쓴다.
      const bytes = new Uint8Array(size);
      let at = 0;
      for await (const chunk of decryptBig(this.keys, id, r.bytes.length, async (a, b) => r.bytes.subarray(a, b), v?.hmac)) {
        bytes.set(chunk, at); at += chunk.length;
      }
      return bytes;
    }
    return decryptFile(this.keys, id, r.bytes);
  }
}

/** 만들기 대기열 안에서 다시 확인한다. 판 되돌리기는 앞 파일을 휴지통에 보존한다. */
export function restoreVersionBytes(vault, path, bytes, { missingOnly = false, mtime } = {}) {
  return inCreateQueue(vault, async () => {
    if (await vault.exists(path)) {
      if (missingOnly) throw new SyncError("같은 경로에 파일이 있어 되살리지 않았어요.");
      const st = await vault.stat(path);
      if (st.kind !== "file") throw new SyncError("같은 경로에 폴더가 있어 되돌리지 않았어요.");
      await vault.trash(path);
    }
    await vault.write(path, bytes, mtime === undefined ? undefined : { mtime });
  });
}
