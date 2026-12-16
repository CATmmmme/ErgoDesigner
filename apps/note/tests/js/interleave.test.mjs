// 무작위 교차 시험(구조 정리 1단계): 앱 어댑터 하나 + interleave.mjs 의 사건·불변식.
// 어댑터는 지금 app.js 원문을 high4 처럼 잘라 쓴다. 구조를 바꾼 뒤에는 이 파일의 buildApp 만 바꾸면 같은 시드·사건·불변식으로 견준다.
// 환경변수: SEEDS=시드 수(기본 200) · SEED=한 시드만 재현 · ALL=1 알려진 결함(R49 볼트 전환·R50 writeNote)까지 사건에 넣음 · APP_REV=git 리비전(그 시점 app.js 로 돌려 옛 결함을 찾는지 봄) · QUIET=1 실패 상세는 앞 3건만 · TAIL=n 사건 기록 끝 n줄(기본 90) · FILES=1 끝 상태 파일 내용도 출력
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { web, srcFn, srcCut } from "./harness.mjs";
import { sched, mulberry32, makeWorld, makeEvents, checkInvariants } from "./interleave.mjs";
import { attachSession, sessionShims } from "./appsession.mjs";

globalThis.document ??= { addEventListener() {} };
globalThis.window ??= { addEventListener() {} };
const REPO = new URL("../../", import.meta.url);
const APP_REV = process.env.APP_REV || "";
const app = (APP_REV ? execFileSync("git", ["show", `${APP_REV}:web/js/app.js`], { cwd: REPO, encoding: "utf8", maxBuffer: 1 << 28 }) : readFileSync(new URL(web("app.js")), "utf8")).replace(/\r\n/g, "\n");
const { VaultIndex } = await import(web("vaultindex.js"));
const { singleFlight } = await import(web("singleflight.js"));
const { basename, dirname, noteName, extname } = await import(web("links.js"));
const { SyncError, conflictName, copyNamed, isBig } = await import(web("sync.js"));
const { WrongPasswordError } = await import(web("vaultcrypto.js"));
const { mergeText } = await import(web("merge3.js"));
const { decodeText } = await import(web("fileview.js"));

// ---------- 어댑터: app.js 원문 조각 ----------
const cut = (from, to) => srcCut(app, from, to);
const fn = (name) => srcFn(app, name);
const LEGACY = app.includes("const pendingSave = new Map();"); // APP_REV 가 세션(docdisk.js) 이전 리비전이면 옛 모양으로
const SRC = [
  LEGACY ? cut("const pendingSave = new Map();", "async function flushBeforeLeave") : cut("// ---------- 저장 ----------", "async function flushBeforeLeave"), fn("flushBeforeLeave"), fn("reloadDoc"),
  cut("const WATCH_MAX = 200;", "// ---------- 틀:"),
  cut("const tauriInvoke =", "async function restoreSync"), fn("startSync"), fn("pullHook"), fn("syncNow"),
  fn("loadDoc"), fn("writeNote"),
].join("\n");
const RET = "onDocChange, flushAll, flushBeforeLeave, reloadDoc, refreshWatched, startSync, syncNow, writeNote" + (LEGACY ? ", pendingSave" : "");
const SESSION_SRC = LEGACY ? null : cut("const liveIndex = ", "function onDocChange");

/** 잘라 낸 조각을 가짜 환경에서 돌린다. 모르는 이름을 부르면 어떤 이름인지 알려 주며 실패한다(high4 load 와 같은 꼴) */
function load(src, ret, S, extra) {
  const toasts = [];
  const base = {
    S, toasts, toast: (m) => toasts.push(m), paneDocSync() {}, paneMarkDirty() {}, updateStatus() {}, renderTabs() {}, renderSide() {}, renderRight() {}, renderFiles() {}, renderSync() {},
    refreshDbViews() {}, refreshEmbedsOf() {}, scheduleAutoSync() {}, afterNoteSaved() {}, addSnapshot: async () => {}, debounce: (f) => f, HOME_PATH: ".odyssey/home.md",
    isSpecial: (p) => !p || p.startsWith("::"), isNote: (p) => extname(p) === "md", isCanvas: (p) => extname(p) === "canvas", basename, dirname, noteName,
    singleFlight, flushWorkspace: async () => true, indexGen: () => { const vault = S.vault, index = S.index; return () => S.vault === vault && S.index === index; }, showTab: async () => {},
    mergeText, conflictName, copyNamed, isBig, decodeText, ...(LEGACY ? {} : sessionShims(S)), ...extra,
  };
  if (!LEGACY) attachSession(S, SESSION_SRC, base); // S.v: app.js 의 newSession 원문이 만든 볼트 세션
  const scope = new Proxy(base, {
    has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)),
    get: (t, k) => { if (k === Symbol.unscopables) return undefined; if (k in t) return t[k]; throw new Error("시험 환경에 없는 이름: " + String(k)); },
  });
  return new Function("c", `with(c){${src};return {${ret}}}`)(scope);
}

/** 어댑터: 세계(w)를 받아 앱 동사 묶음을 돌려준다. 구조를 바꾼 뒤에는 이 함수 안만 고친다 */
async function buildApp(w) {
  const { sch } = w;
  const S = { vault: w.view(w.A, "app"), meta: { id: w.oldId }, index: new VaultIndex(), docs: new Map(), ws: { tabs: [], active: 0, side: "files", wide: {} }, view: null, sync: null, settings: { hiddenPages: [] } };
  const toasts = [];
  let refreshing = 0; // 도는 파일 목록 다시 읽기 수(감시·동기화 뒤 목록) — 바깥 쓰기 사건은 이게 0 일 때만
  const e = load(SRC, RET, S, {
    singleFlight: (f) => { const g = singleFlight(f); return () => { refreshing++; return g().finally(() => { refreshing--; }); }; },
    setTimeout: sch.setTimeout, clearTimeout: sch.clearTimeout, setInterval: () => 0, clearInterval() {},
    kvGet: w.kv.get, kvSet: w.kv.set, kvDel: w.kv.del, SyncApi: w.SyncApi, SyncClient: w.SyncClient, SyncError, WrongPasswordError,
    dialog: async () => false, h: (tag, attrs) => attrs, icon() {}, confirmDanger: async () => true, showSide() {},
    ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }),
    toast: (m, kind) => { toasts.push(m); sch.log("  (알림) " + m); },
  });
  const files = await w.A.list();
  S.index.setFiles(files);
  for (const f of files) if (f.kind === "file") { const t = await w.A.readText(f.path); S.index.setNote(f.path, t); if (f.path.startsWith("n")) S.docs.set(f.path, { text: t, saved: t, dirty: false }); }
  S.ws.tabs = [{ path: "n1.md" }, { path: "n2.md" }];
  // 볼트 전환은 openVault 의 실제 전환 문장들(app.js: S.vault = vault; S.meta = meta; …)을 그대로 돌린다(high4 R14 와 같은 꼴)
  const sw = load("function sw(vault, meta){" + cut("S.vault = vault; S.meta = meta;", "if (fresh) await vault.writeText") + "}", "sw", S, {
    VaultIndex, forgetTypes() {}, forgetCovers() {}, forgetEmbeds() {}, liveIndex: { cancel() {} }, forgetDbRows() {}, HTML_SCRIPTS: { clear() {} }, TS: {}, emptySel: () => ({}),
  }).sw;
  w.isBad = (p) => !!S.docs.get(p)?.bad;
  // 준비: 멈춤 없이 동기화를 켜고 처음 판을 맞춘다(A 가 올리고 B 가 받는다)
  await sch.freely(async () => {
    await e.startSync(w.conf, w.keys);
    await S.syncing?.done;
    await w.bClient.sync();
  });
  const V = {
    S, e, toasts,
    doc: (p) => S.docs.get(p),
    quiet: () => refreshing === 0,
    type: (p, t) => e.onDocChange(p, t),
    watch: (paths) => e.refreshWatched(paths),
    sync: () => e.syncNow(true),
    flush: (force) => e.flushAll({ force }),
    leave: () => e.flushBeforeLeave(),
    async switchVault() { // openVault: 닫기 저장(flushBeforeLeave) 뒤 볼트·메타·색인 교체
      if (w.switched || !(await e.flushBeforeLeave())) return;
      sw(w.view(w.N, "app"), { id: w.newId });
      w.switched = true;
    },
    noteWrite: (p, t) => e.writeNote(p, t).then(() => true, (err) => { if (!err.message.includes("UTF-8 아님")) throw err; return false; }), // 블록·DB 칸 고치기가 쓰는 길(writeNote) — 읽기 전용 비 UTF-8 노트가 오류로 거부되면 정상 결과(글은 부른 쪽에 남으니 false)
    /** 정리: 멈춤 없이 타이머·다시 읽기·저장을 되풀이해 가라앉힌다 */
    async settleAll() {
      await sch.freely(async () => {
        for (let i = 0; i < 4; i++) {
          await sch.fireAll();
          for (const p of [...S.docs.keys()]) await e.reloadDoc(p);
          await e.flushAll({ force: false });
        }
        await e.flushAll({ force: true });
        if (S.sync) {
          for (let i = 0; i < 2; i++) { await e.syncNow(true); await w.bClient.sync(); await sch.fireAll(); await e.flushAll({ force: true }); }
        }
        await sch.fireAll();
        for (const p of [...S.docs.keys()]) await e.reloadDoc(p);
        await e.flushAll({ force: true });
        await sch.fireAll();
      });
    },
    idle: () => ({
      syncing: !!S.syncing,
      holds: [...S.docs.values()].filter((d) => d.hold).length,
      stray: [...(LEGACY ? e.pendingSave : S.v.idle().pendingSave).keys()].filter((p) => !S.docs.get(p)?.dirty).length,
    }),
  };
  return V;
}

// ---------- 시드 하나 ----------
async function runSeed(seed, { all }) {
  const sch = sched(seed);
  try {
    const pre = mulberry32(seed * 7919 + 1);
    const mode = "sync", bundle = pre.chance(0.6);
    const w = await makeWorld(sch, { mode, bundle });
    const a = await buildApp(w);
    const events = makeEvents(w, a, { all });
    sch.log(`시드 ${seed} 모드 ${mode} 묶음읽기 ${bundle} 사건 ${events.length}`);
    const errors = await sch.run(events);
    await a.settleAll();
    const v = checkInvariants(w, a);
    if (process.env.FILES) for (const [p, f] of w.B.files) if (!p.startsWith(".odyssey")) sch.log(`  B파일 ${p}: ${JSON.stringify(Buffer.from(f.data).toString("latin1")).slice(0, 300)}`);
    if (process.env.FILES) for (const [p, f] of w.A.files) if (!p.startsWith(".odyssey")) sch.log(`  파일 ${p}: ${JSON.stringify(Buffer.from(f.data).toString("latin1")).slice(0, 300)}`);
    for (const { name, e } of errors) if (/시험 환경에 없는 이름|걸음 상한|교착/.test(String(e && e.message))) v.push(`H 시험 장치 오류 ${name}: ${e.message}`);
    return { seed, mode, bundle, violations: v, trace: sch.trace, steps: sch.steps, errors: errors.map((x) => `${x.name}: ${x.e && x.e.message}`) };
  } catch (e) {
    return { seed, violations: ["H 하네스 예외: " + (e && e.stack || e)], trace: sch.trace, steps: sch.steps, errors: [] };
  } finally { sch.close(); }
}

const only = process.env.SEED ? Number(process.env.SEED) : null;
const N = Number(process.env.SEEDS || 200), all = process.env.ALL === "1";
const seeds = only !== null ? [only] : Array.from({ length: N }, (_, i) => i + 1);
const fails = []; let steps = 0; const t0 = Date.now();
for (const s of seeds) {
  const r = await runSeed(s, { all });
  steps += r.steps;
  if (r.violations.length) {
    fails.push(r);
    if (!process.env.QUIET || fails.length <= 3) {
      console.log(`FAIL 시드 ${r.seed}(${r.mode ?? "?"}, 묶음 ${r.bundle}) — 재현: SEED=${r.seed}${all ? " ALL=1" : ""}${APP_REV ? " APP_REV=" + APP_REV : ""} node tests/js/interleave.test.mjs`);
      for (const v of r.violations) console.log("  위반 " + v);
      if (only !== null || fails.length <= 2) console.log(r.trace.slice(-(Number(process.env.TAIL) || 90)).map((l) => "    " + l).join("\n"));
    }
  } else if (only !== null) console.log(r.trace.join("\n"));
}
const real = Date.now() - t0;
console.log(`시드 ${seeds.length}개 · 걸음 ${steps} · ${(real / 1000).toFixed(1)}초${APP_REV ? " · APP_REV=" + APP_REV : ""}${all ? " · ALL" : ""} · 실패 시드 ${fails.map((f) => f.seed).join(",") || "없음"}`);
console.log(`PASS ${seeds.length - fails.length} FAIL ${fails.length}`);
process.exitCode = fails.length ? 1 : 0;
