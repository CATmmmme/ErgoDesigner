// 무작위 교차 하네스(구조 정리 1단계, 설계 struct-design.md '하네스 불변식'): 볼트·가짜 서버·kv·타이머의 모든 비동기 일을
// '멈춤 지점'으로 만들고, 시드가 정한 차례로 하나씩 풀어 앱·동기화·바깥(ext) 쓰기를 섞는다. 앱 쪽은 어댑터(interleave.test.mjs)가 맡는다.
// 같은 시드는 같은 순서·같은 결과다(가상 시계·한 번에 하나만 도는 협력 스케줄러). 실패하면 시드와 사건 기록을 낸다.
import { web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";

const { MemoryVault, toBytes } = await import(web("vaultfs.js"));
const { SyncClient } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

// ---------- 난수·가상 시계 ----------
export function mulberry32(seed) {
  let a = seed >>> 0;
  const r = () => { a = (a + 0x6D2B79F5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  r.int = (n) => Math.floor(r() * n);
  r.chance = (p) => r() < p;
  r.pick = (arr) => arr[Math.floor(r() * arr.length)];
  r.weighted = (pairs) => { let x = r() * pairs.reduce((s, [, w]) => s + w, 0); for (const [v, w] of pairs) if ((x -= w) < 0) return v; return pairs[pairs.length - 1][0]; };
  return r;
}
const RealDate = Date;
let virt = 0;
function installClock(start) {
  virt = start;
  globalThis.Date = class extends RealDate { constructor(...a) { if (a.length) super(...a); else super(virt); } static now() { return virt; } };
}
const restoreClock = () => { globalThis.Date = RealDate; };

// WebCrypto 는 스레드 풀에서 끝나므로, 하나라도 진행 중이면 '가라앉음'으로 보지 않는다
let cryptoBusy = 0, activity = 0;
{
  const sub = globalThis.crypto?.subtle;
  if (sub && !sub.__ilWrapped) {
    for (const m of ["encrypt", "decrypt", "digest", "sign", "verify", "importKey", "exportKey", "deriveBits", "deriveKey"]) {
      if (typeof sub[m] !== "function") continue;
      const orig = sub[m].bind(sub);
      sub[m] = (...a) => { cryptoBusy++; activity++; return orig(...a).finally(() => { cryptoBusy--; activity++; }); };
    }
    sub.__ilWrapped = true;
  }
}

// ---------- 스케줄러 ----------
/** 멈춤 지점 stop(label) · 가짜 타이머 · 사건 실행기. free=true 면 멈추지 않고 곧장 지난다(준비·정리 단계) */
export function sched(seed, { maxSteps = 3000 } = {}) {
  const rng = mulberry32(seed * 2654435761 + 12345);
  const pending = [], timers = [], trace = [];
  let timerSeq = 0, now = Date.UTC(2026, 10, 6, 0, 0, 0);
  installClock(now);
  const S = {
    seed, rng, trace, free: false, steps: 0,
    log: (m) => { if (trace.length < 4000) trace.push(m); },
    // key: 같은 key 의 멈춤은 건 순서대로만 풀린다(같은 경로의 읽기 결과는 부른 순서대로 도착한다고 본다)
    stop(label, key = null) {
      activity++;
      if (S.free) return Promise.resolve();
      return new Promise((res) => pending.push({ label, key, res }));
    },
    setTimeout(f, ms = 0) { const id = ++timerSeq; timers.push({ id, due: now + ms, f }); return id; },
    clearTimeout(id) { const i = timers.findIndex((t) => t.id === id); if (i >= 0) timers.splice(i, 1); },
    timersLeft: () => timers.length,
    async fireTimer(t) { const i = timers.indexOf(t); if (i < 0) return; timers.splice(i, 1); now = Math.max(now, t.due); virt = Math.max(virt, now); await t.f(); },
    /** 정리용: 남은 타이머를 기한 순서대로 모두 */
    async fireAll(limit = 50) { for (let n = 0; n < limit && timers.length; n++) await S.fireTimer(timers.reduce((a, b) => (b.due < a.due ? b : a))); },
    pendingLabels: () => pending.map((p) => p.label),
    async settle() {
      let quiet = 0;
      while (quiet < 3) { const a = activity; await new Promise((r) => setImmediate(r)); if (cryptoBusy === 0 && a === activity) quiet++; else quiet = 0; }
    },
    /** events: [{name, ready?(), run()}] 를 순서대로 시작하되 시작 시점과 멈춤 풀기 순서를 난수로 섞는다. 모두 끝나면 예외 목록을 돌려준다 */
    async run(events, { pEvent = 0.3 } = {}) {
      const running = new Set(), errors = [], queue = [...events];
      const spawn = (name, f) => { const p = Promise.resolve().then(f).catch((e) => { errors.push({ name, e }); S.log(`  !! ${name} 예외: ${e && e.message}`); }).finally(() => running.delete(p)); running.add(p); };
      let idleRounds = 0;
      for (;;) {
        await S.settle();
        const head = queue[0];
        const evOk = !!head && (!head.ready || head.ready());
        const nAct = pending.length + (timers.length ? 1 : 0);
        if (!evOk && !nAct) {
          if (!queue.length && !running.size) break;
          if (queue.length && !running.size) { S.log(`  사건 ${head.name} 건너뜀(조건 안 됨)`); queue.shift(); continue; }
          if (++idleRounds > 5) throw new Error("교착: 돌고 있는 일이 있는데 풀 멈춤 지점도 타이머도 없음\n  남은 사건: " + queue.map((e) => e.name).join(", "));
          continue;
        }
        idleRounds = 0;
        if (++S.steps > maxSteps) throw new Error(`걸음 상한 ${maxSteps} 초과`);
        virt += 50;
        if (evOk && (!nAct || rng() < pEvent)) { queue.shift(); S.log(`#${S.steps} 사건 시작: ${head.name}`); spawn(head.name, head.run); continue; }
        const k = rng.int(nAct);
        if (k < pending.length) { const j = pending[k].key ? pending.findIndex((q) => q.key === pending[k].key) : k; const [p] = pending.splice(j, 1); S.log(`#${S.steps} 풀기: ${p.label}`); p.res(); }
        else { const t = timers.reduce((a, b) => (b.due < a.due ? b : a)); S.log(`#${S.steps} 타이머 ${t.id}`); spawn("timer" + t.id, () => S.fireTimer(t)); }
      }
      return errors;
    },
    /** 준비·정리 단계: 멈춤 없이 f 를 끝까지 */
    async freely(f) { const was = S.free; S.free = true; for (const p of pending.splice(0)) p.res(); try { return await f(); } finally { S.free = was; } },
    close: restoreClock,
  };
  return S;
}

// ---------- 볼트 보기(누가 썼는지 기록) ----------
const utf8ok = (b) => { try { new TextDecoder("utf-8", { fatal: true }).decode(b); return true; } catch { return false; } };
const latin = (b) => Buffer.from(b).toString("latin1");
const MARK = /\{(?:IN|EX|RM|AG)\d+\}/g;
const marks = (b) => new Set(latin(b).match(MARK) || []);
const equal = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
export const hasBytes = (datas, want) => { const w = Buffer.from(want); for (const b of datas) if (Buffer.from(b).includes(w)) return true; return false; };

class View extends MemoryVault {
  constructor(base, who, w) {
    super(base.name);
    this.files = base.files; this.folders = base.folders; this.clock = base.clock;
    this.base = base; this.who = who; this.w = w;
    // 설치형 묶음 읽기는 있는 볼트와 없는 볼트(브라우저)를 시드가 가른다
    if (w.bundle && who === "app") this.readTexts = async (paths) => { const r = await Promise.all(paths.map((p) => this.readText(p))); await this._pause(`readTexts ${paths.join(",")}`); return r; };
  }
  rec(op, path, bytes, to) { this.w.log.push({ n: this.w.log.length, who: this.who, op, path, to, bytes: bytes ? bytes.slice() : null }); this.w.sch.log(`  [${this.who}] ${op} ${path}${to ? " → " + to : ""} ${bytes ? JSON.stringify(latin(bytes).match(MARK) || []) : ""}`); }
  async _pause(label, key = null) { if (this.who !== "ext") await this.w.sch.stop(`${this.who}.${label}`, key && `${this.who}.${key}`); }
  async read(path) { const b = await super.read(path); await this._pause(`read ${path} ${JSON.stringify(latin(b).match(MARK) || [])}`, `read:${path}`); return b; }
  // 앱 보기의 stat·list·exists 는 멈추지 않는다 — 바깥 알림이 d.hold 를 세우기 전의 틈은 실제 파일 감시에서도 없는 것으로 본다(ext 사건 조건과 짝)
  async stat(path) { const s = await super.stat(path); if (this.who === "sync") await this._pause(`stat ${path}`); return s; }
  async list() { const l = await super.list(); if (this.who === "sync") await this._pause("list"); return l; }
  async write(path, data, o) {
    const bytes = toBytes(data).slice();
    await this._pause(`write ${path}`);
    this.w.onWrite(this, path, bytes);
    this.rec("write", path, bytes);
    return super.write(path, bytes, o);
  }
  async rename(from, to) {
    await this._pause(`rename ${from}`);
    this.w.onWrite(this, to, null);
    this.rec("rename", from, null, to);
    return super.rename(from, to);
  }
  async remove(path) { await this._pause(`remove ${path}`); this.rec("remove", path); return super.remove(path); }
}

// ---------- 세계(볼트·서버·kv·기록) ----------
let keyCache;
export async function makeWorld(sch, { mode = "sync", bundle = true } = {}) {
  keyCache ??= await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  const { header, keys } = keyCache;
  const drive = new FakeServer();
  const fetch = async (url, init) => {
    if (sch.rng() < 0.5) await sch.stop(`서버 ${init?.method || "GET"} ${String(url).replace(/^https?:\/\/[^/]+/, "").slice(0, 48)}`);
    return drive.fetch(url, init);
  };
  const conf = { server: "http://sync.test", deviceKey: "key-A기기", deviceName: "A기기", auto: false };
  await drive.api("A기기").initVaultHeader(header);
  const w = {
    sch, mode, bundle, keys, drive, fetch,
    log: [], violations: [], excused: new Set(), typed: [], exts: [], remoteMarks: [], kvLog: [], switched: false, newId: "NEW", oldId: "OLD",
    conf,
    A: new MemoryVault("A"), B: new MemoryVault("B"), N: new MemoryVault("N"),
    isBad: () => false, // 어댑터가 정함: 이 경로의 열린 문서가 읽기 전용(bad)인가
    violate: (m) => { w.violations.push(m); sch.log("  !!! 위반: " + m); },
    view: (mem, who) => new View(mem, who, w),
  };
  w.onWrite = (view, path, bytes) => {
    if (view.who === "ext") { const o = view.base.files.get(path); if (o) for (const m of marks(o.data)) w.excused.add(m); return; } // 바깥이 덮어쓴 디스크 글은 앱 책임 밖
    if (view.base === w.N) { w.violate(`3 옛 볼트 쓰기가 새 볼트에 닿음: ${view.who} ${path}`); return; }
    const old = view.base.files.get(path);
    if (!old || !bytes) return;
    if (view.who === "app" && !utf8ok(old.data) && w.isBad(path)) w.violate(`5 읽기 전용(bad) 원본 ${path} 을 앱이 덮음`);
    if (path.includes("(충돌 ")) {
      const before = marks(old.data), after = marks(bytes);
      const lost = [...before].filter((m) => !after.has(m));
      if (lost.length && !equal(old.data, bytes)) w.violate(`6 사본 ${path} 을 덮어 ${lost.join(",")} 가 사라짐(${view.who})`);
    }
  };
  // kv: 앱 저장소 대역. 새 볼트로 바꾼 뒤 새 볼트 키(NEW:*)에 쓰면 옛 볼트의 일이 샌 것
  const store = new Map();
  const leak = (s, k, what) => { if (w.switched && s === "sync" && k.startsWith(w.newId + ":")) w.violate(`3 옛 볼트 일이 새 볼트 kv 키에 ${what}: ${k}`); };
  w.kv = {
    get: async (s, k) => { const v = store.get(s + "/" + k); await sch.stop(`kv.get ${k.replace(/[0-9a-f]{64}/, "<id>")}`); return v === undefined ? null : structuredClone(v); },
    set: async (s, k, v) => { await sch.stop(`kv.set ${k.replace(/[0-9a-f]{64}/, "<id>")}`); store.set(s + "/" + k, structuredClone(v)); w.kvLog.push(`set ${s}/${k}`); leak(s, k, "씀"); },
    del: async (s, k) => { await sch.stop(`kv.del ${k.replace(/[0-9a-f]{64}/, "<id>")}`); store.delete(s + "/" + k); w.kvLog.push(`del ${s}/${k}`); leak(s, k, "지움"); },
  };
  // SyncClient 는 앱이 넘긴 볼트 대신 '동기화' 이름표 보기를 쓴다(앱과 동기화 쓰기를 가르려고)
  w.SyncClient = class extends SyncClient { constructor(o) { super({ ...o, vault: o.vault?.base ? w.view(o.vault.base, "sync") : o.vault }); } };
  w.SyncApi = function () { return drive.api("A기기", fetch); }; // 앱의 new SyncApi(server, key) 대역 — 멈춤 있는 통로
  // 시작 상태: A 의 노트 셋(둘은 열림, y 는 안 엶)
  w.base = (name) => `# ${name}\n\n첫 줄\n둘째 줄\n셋째 줄\n넷째 줄\n다섯째 줄\n`;
  for (const p of ["n1.md", "n2.md", "y.md"]) await w.A.writeText(p, w.base(p));
  // 상대 기기 B: 멈춤 있는 서버 통로, 자기 볼트는 멈춤 없음
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  w.bClient = new SyncClient({ vault: w.B, api: drive.api("B기기", fetch), keys, deviceName: "B기기", baseStore: bases() });
  return w;
}

// ---------- 바깥(ext) 쓰기 ----------
const CP949_HEAD = [0x5b, 0x5b, 0x4f, 0x6c, 0x64, 0x5d, 0x5d, 0x20, 0xc7, 0xd1, 0xb1, 0xdb, 0x0a]; // "[[Old]] 한글\n"
const cp949 = (tag) => new Uint8Array([...CP949_HEAD, ...Buffer.from(`${tag}\n`)]);

// ---------- 사건 ----------
/** app: 어댑터 동사(doc·type·watch·sync·flush·leave·switchVault·noteWrite). 사건 목록은 시드가 정한다 */
export function makeEvents(w, app, { all = false, count = 14 } = {}) {
  const { sch } = w, rng = sch.rng, extVault = w.view(w.A, "ext");
  let k = 0, watchBusy = 0, extBusy = 0;
  const NOTES = ["n1.md", "n2.md"];
  const watching = async (paths) => { watchBusy++; try { await app.watch(paths); } finally { watchBusy--; } };
  // 동기화가 이 경로를 쓰려고 멈춰 있는 동안엔 바깥 쓰기를 넣지 않는다(검사~쓰기 사이는 실제 파일 시스템에서도 못 막는 틈)
  const syncWriting = (p) => sch.pendingLabels().some((l) => l.startsWith("sync.") && l.includes(p));
  const diskText = (p) => new TextDecoder().decode(w.A.files.get(p)?.data ?? new Uint8Array());
  const insert = (t, mark) => { const l = t.split("\n"); l.splice(1 + rng.int(Math.max(1, l.length - 1)), 0, mark); return l.join("\n"); };
  const extReady = (p) => () => !watchBusy && !extBusy && app.quiet() && !syncWriting(p);
  const mk = {
    type: () => { const p = rng.pick(NOTES); return { name: `입력 ${p}`, run: async () => { const d = app.doc(p); if (!d || d.bad) return; const m = `{IN${++k}}`; w.typed.push(m); app.type(p, d.text + "\n" + m); } }; },
    flush: () => { const force = rng.chance(0.4); return { name: `저장 flushAll(force=${force})`, run: () => app.flush(force) }; },
    leave: () => ({ name: "닫기 flushBeforeLeave", run: () => app.leave() }),
    sync: () => ({ name: "동기화 syncNow", run: () => app.sync() }),
    watch: () => { const ps = rng.chance(0.5) ? [rng.pick(NOTES), "y.md"] : [rng.pick(NOTES)]; return { name: `감시 ${ps}`, run: () => watching(ps) }; },
    ext: () => {
      const p = rng.pick(NOTES), kind = rng.weighted([["utf8", 5], ["cp949", 3], ["restore", 2]]), alsoY = w.bundle && rng.chance(0.5), id = ++k;
      return { name: `바깥 ${kind} ${p}${alsoY ? "+y" : ""}`, ready: extReady(p), run: async () => {
        const cur = w.A.files.get(p)?.data;
        let bytes;
        if (kind === "utf8") { if (cur && !utf8ok(cur)) return; bytes = new TextEncoder().encode(insert(diskText(p), `{EX${id}}`)); }
        else if (kind === "cp949") bytes = cp949(`{EX${id}}`);
        else { if (cur && utf8ok(cur)) return; bytes = new TextEncoder().encode(`${w.base(p)}{EX${id}} 복구\n`); }
        await extVault.write(p, bytes);
        w.exts.push({ path: p, bytes, kind, id, at: w.log.length - 1 });
        const paths = [p];
        if (alsoY) {
          const yb = new TextEncoder().encode(insert(diskText("y.md"), `{EX${id + 1000}}`));
          await extVault.write("y.md", yb);
          w.exts.push({ path: "y.md", bytes: yb, kind: "utf8", id: id + 1000, at: w.log.length - 1 });
          paths.push("y.md");
        }
        extBusy++;
        try { await watching(paths); } finally { extBusy--; }
      } };
    },
    remote: () => ({ name: "상대 기기 수정+동기화", run: async () => {
      if (!utf8ok(w.B.files.get("n1.md")?.data ?? new Uint8Array())) return; // B 의 앱도 비 UTF-8 노트는 읽기 전용이라 글로 다시 쓰지 않는다(type 사건의 d.bad 건너뜀과 같게)
      const m = `{RM${++k}}`, t = new TextDecoder().decode(w.B.files.get("n1.md")?.data ?? new Uint8Array());
      w.remoteMarks.push(m);
      await w.B.writeText("n1.md", insert(t, m));
      const r = await w.bClient.sync().catch((e) => sch.log("  B 동기화 실패: " + e.message));
      if (r) sch.log(`  B 동기화: 올림 ${r.pushed} 받음 ${r.pulled} 합침 ${r.merged} 충돌 ${r.conflicts.map((c) => c.savedAs)} 미룸 ${r.deferred}`);
    } }),
    // 아래 둘은 알려진 결함(R49 볼트 전환·R50 writeNote 보류 우회) 쪽을 건드린다 — all 일 때만
    switch: () => ({ name: "볼트 전환", run: () => app.switchVault() }),
    write: () => { const p = rng.pick(NOTES), id = ++k; return { name: `writeNote ${p}`, run: async () => { const d = app.doc(p); if (!d) return; const m = `{AG${id}}`; w.typed.push(m); if ((await app.noteWrite(p, d.text + "\n" + m + "\n")) === false) w.typed.splice(w.typed.indexOf(m), 1); } }; }, // writeNote 는 지금 글에 덧붙여 쓴다(통째 교체는 입력 손실이 설계상 맞아 불변식 1 과 섞임)
  };
  const table = [["type", 20], ["flush", 6], ["leave", 3], ["sync", 10], ["watch", 10], ["ext", 14], ["remote", 8]];
  if (all) table.push(["switch", 3], ["write", 4]);
  const events = [];
  for (let i = 0; i < count; i++) events.push(mk[rng.weighted(table)]());
  events.push(mk.sync()); // 끝에 동기화 한 번은 꼭
  return events;
}

// ---------- 불변식 ----------
/** 정리가 끝난 뒤 부른다. 돌려주는 문자열 목록이 비어야 통과(번호는 설계의 불변식 7개) */
export function checkInvariants(w, app) {
  const v = [...w.violations];
  const datas = () => [...w.A.files].map(([, f]) => f.data);
  // 1 입력 손실 0
  for (const m of w.typed) if (!w.excused.has(m) && !datas().some((b) => latin(b).includes(m))) v.push(`1 입력 ${m} 이 볼트 어디에도 없음`);
  // 2 바깥 판 손실 0 — 바깥 쓰기 뒤 그 경로의 다음 쓰기가 앱·동기화인데 바깥 판이 어디에도 없음
  for (const e of w.exts) {
    const next = w.log.slice(e.at + 1).find((r) => (r.path === e.path || r.to === e.path) && ["write", "rename", "remove"].includes(r.op));
    if (!next || next.who === "ext" || w.excused.has(`{EX${e.id}}`)) continue;
    const ok = e.kind === "cp949" ? hasBytes(datas(), e.bytes) : datas().some((b) => latin(b).includes(`{EX${e.id}}`));
    if (!ok) v.push(`2 바깥 판 {EX${e.id}}(${e.kind} ${e.path}) 이 ${next.who} 의 ${next.op} 로 대체된 뒤 볼트 어디에도 없음`);
  }
  // 4 충돌 사본에 U+FFFD 없음
  for (const [p, f] of w.A.files) if (p.includes("(충돌 ") && Buffer.from(f.data).includes(Buffer.from([0xef, 0xbf, 0xbd]))) v.push(`4 충돌 사본 ${p} 에 U+FFFD(EF BF BD)`);
  // 상대 기기 수정은 마지막 동기화 뒤 A·B 어디엔가
  {
    for (const m of w.remoteMarks) {
      if (w.excused.has(m)) continue; // A 에서 바깥이 덮어쓴 글에 들어 있던 판
      const inA = datas().some((b) => latin(b).includes(m)), inB = [...w.B.files.values()].some((f) => latin(f.data).includes(m));
      if (!inA && !inB) v.push(`2 상대 기기 수정 ${m} 이 A·B 어디에도 없음`);
    }
  }
  // 7 정리 뒤 상태
  const idle = app.idle();
  if (idle.syncing) v.push("7 정리 뒤에도 동기화 표시가 남음(S.syncing)");
  if (idle.holds) v.push(`7 정리 뒤에도 저장 보류 ${idle.holds}건`);
  if (idle.stray) v.push(`7 정리 뒤에도 깨끗한 문서의 저장 타이머 ${idle.stray}건`);
  return v;
}
