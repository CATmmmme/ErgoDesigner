// 진짜 서버 실행 파일(ergo-note-server)을 상대로 한 디자이너 노트 영역 종단 시험의 node 쪽 도우미(R0739 4c).
// 허브 core `tests/todosync_e2e.rs` 의 `designer_note_*` 시험이 서버를 띄우고 Rust 엔진(허브 영역)을 돌리며, 이 파일을 단계(phase)별로 불러 노트 쪽을 돌린다.
// 사용: node designer_e2e.mjs <단계> <인자 JSON 파일>   → 표준출력 한 줄 JSON. 어긋나면 assert 로 끝나(종료 코드 ≠ 0) Rust 시험이 그 글을 보여 준다.
// 단계: client(노트 SyncClient `area:"note"`, 접속 정보는 sync_link 값) · agent(agent_sync `--area note` enroll/sync) · old(옛 노트 볼트 거절·옮기기/되돌리기)
// 시험용 서버·임시 폴더만 쓴다 — 진짜 서버(8790/8792/8793)·진짜 볼트·진짜 노트 자료는 건드리지 않는다.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import crypto from "node:crypto";
import { execFile } from "node:child_process";
import { fileURLToPath } from "node:url";
import { SyncApi, SyncClient } from "../../web/js/sync.js";
import { DiskVault } from "../../scripts/vault_disk.mjs";
import * as C from "../../web/js/vaultcrypto.js";
import * as D from "../../web/js/designer_sync.js";
import { enroll, syncOnce } from "../../scripts/agent_sync.mjs";

const FAST_PW = "시험용 볼트 암호 가나다 1234";
const dec = new TextDecoder();
const sha = (b) => crypto.createHash("sha256").update(b).digest("hex");
const readJson = (f) => fs.readFile(f, "utf8").then(JSON.parse, () => null);

/** 파일 기준본(암호문) 저장소 — agent_sync 의 diskBase 와 같은 모양 */
function baseStore(dir) {
  const f = (id) => path.join(dir, id);
  return {
    get: (id) => fs.readFile(f(id)).then((b) => new Uint8Array(b), () => null),
    put: async (id, bytes) => { await fs.mkdir(dir, { recursive: true }); await fs.writeFile(f(id), bytes); },
    del: (id) => fs.rm(f(id), { force: true }),
  };
}

/** 볼트 폴더의 (경로 → 내용 해시) — `.ergo` 같은 숨김은 DiskVault.list 가 뺀다 */
async function snapshot(vault) {
  const out = {};
  for (const f of (await vault.list()).filter((x) => x.kind === "file")) out[f.path] = sha(await vault.read(f.path));
  return out;
}

/** 서버에 있는 항목의 선 위 경로(풀어 본 메타)와 지움 여부 */
async function inventory(api, keys) {
  const entries = (await api.call("GET", "/api/changes", { query: { since: 0 } })).json.entries;
  const out = [];
  for (const e of entries) {
    let p = null;
    try { p = (await C.decryptMeta(keys, e.id, e.meta)).path; } catch { /* 풀 수 없는 항목은 경로 없음 */ }
    out.push({ path: p, deleted: !!e.deleted, idOk: p ? e.id === (await C.pathId(keys, p)) : null });
  }
  return { cursor: (await api.call("GET", "/api/changes", { query: { since: 0 } })).json.cursor ?? null, entries: out };
}

/** agent_sync 상태 폴더의 열쇠 파일로 CryptoKey 둘(서버 항목 경로 해독용) */
async function agentKeys(home) {
  const raw = await fs.readFile(path.join(home, "key"));
  return D.keysFromLink({ keys: C.b64encode(new Uint8Array(raw)) });
}

/** 노트 탭이 하는 대로: sync_link 값 → 꺼낼 수 없는 열쇠 → area:"note" SyncClient. 같은 접속은 상태 파일로 이어 간다 */
async function phaseClient(a) {
  const link = a.link;
  assert.equal(link.linked, true, "접속 정보가 연결돼 있어야 해요");
  const keys = await D.keysFromLink(link);
  assert.equal(link.keys, "", "열쇠 글자는 접속 정보에서 지워진다");
  assert.equal(keys.encKey.extractable, false);
  assert.equal(keys.macKey.extractable, false);
  const root = path.resolve(a.vault);
  await fs.mkdir(root, { recursive: true });
  const vault = new DiskVault(root);
  for (const [p, text] of a.writes || []) { await vault.writeText(p, text); }
  for (const p of a.removes || []) { await vault.remove(p); }
  const stateFile = path.join(a.stateDir, "state.json");
  await fs.mkdir(a.stateDir, { recursive: true });
  const state = (await readJson(stateFile)) || undefined;
  const api = new SyncApi(link.server, link.device_key);
  const client = new SyncClient({ vault, api, keys, deviceName: link.device_name || "노트", state, area: "note",
    padSkip: link.pad_skip ?? null, // 앱이 designerConf → startSync 로 넘기는 것과 같다(R0739 4d)
    saveState: (s) => fs.writeFile(stateFile, JSON.stringify(s)), baseStore: baseStore(path.join(a.stateDir, "base-designer")) });
  const r = await client.sync();
  await fs.writeFile(stateFile, JSON.stringify(client.state));
  const out = { pulled: r.pulled.length, pushed: r.pushed.length, pushedPaths: r.pushed.slice().sort(), removed: r.removed.length, skipped: r.skipped.length, conflicts: r.conflicts.length,
    undecryptable: r.undecryptable.length, deletedRemote: r.deletedRemote.length, files: Object.keys(await snapshot(vault)).sort(), inventory: await inventory(api, keys) };
  if (a.history) {
    const h = await client.history(a.history);
    out.history = h.versions.length;
    const oldest = h.versions.reduce((x, y) => (x.version < y.version ? x : y));
    out.oldestText = dec.decode(await client.fetchVersion(a.history, oldest.version));
  }
  if (a.deleted) {
    const del = await client.deletedFiles();
    out.deleted = del.map((d) => d.path);
    if (a.restore) {
      await client.restoreDeleted(a.restore);
      out.restoredText = await vault.readText(a.restore);
    }
  }
  return out;
}

/** agent_sync --area note — 암호는 askPassword 함수로 넣는다(함수 enroll 의 시험용 길) */
async function phaseAgent(a) {
  if (a.action === "enroll") {
    const r = await enroll({ server: a.server, name: a.name, home: a.home, vault: a.vault, area: "note", askPassword: async () => a.password || FAST_PW, log: () => {} });
    return { registered: r.registered, area: r.area };
  }
  if (a.action === "sync") {
    const vault = new DiskVault(path.resolve(a.vault));
    for (const [p, text] of a.writes || []) await vault.writeText(p, text);
    for (const p of a.removes || []) await vault.remove(p);
    const r = await syncOnce({ home: a.home, area: "note" });
    return { pulled: r.pulled, pushed: r.pushed, conflicts: r.conflicts, skipped: r.skipped, undecryptable: r.undecryptable, files: Object.keys(await snapshot(vault)).sort() };
  }
  if (a.action === "enroll-expect-other-app") {
    await assert.rejects(() => enroll({ server: a.server, name: a.name, home: a.home, vault: a.vault, area: "note", askPassword: async () => a.password || FAST_PW, log: () => {} }),
      (e) => e instanceof C.OtherAppError && /다른 앱/.test(e.message));
    await assert.rejects(() => fs.stat(path.join(a.home, "key")), "열쇠 파일을 만들지 않는다");
    await assert.rejects(() => fs.stat(path.join(a.home, "conf.json")), "거절됐으면 등록 설정(conf.json)도 남기지 않는다");
    await assert.rejects(() => fs.stat(a.vault), "볼트 폴더도 만들지 않는다");
    if (a.deviceKey) assert.equal((await new SyncApi(a.server, a.deviceKey).devices()).devices.length, a.expectDevices, "서버에 이 도구의 기기 등록이 남지 않는다(방금 등록한 기기는 도로 지운다)");
    return { rejected: true };
  }
  if (a.action === "enroll-fails-late") {
    // 열쇠를 쓰는 단계에서 실패(볼트 폴더 자리가 파일) — conf.json·열쇠를 남기지 않고 방금 등록한 기기도 서버에서 도로 지운다
    const before = (await new SyncApi(a.server, a.deviceKey).devices()).devices.length;
    await fs.mkdir(path.dirname(a.vault), { recursive: true });
    await fs.writeFile(path.dirname(a.vault) + "-blocker", "파일");
    const blocked = path.join(path.dirname(a.vault) + "-blocker", "v");
    await assert.rejects(() => enroll({ server: a.server, name: a.name, home: a.home, vault: blocked, area: "note", askPassword: async () => a.password || FAST_PW, log: () => {} }));
    await assert.rejects(() => fs.stat(path.join(a.home, "conf.json")), "늦게 실패해도 conf.json 은 남지 않는다");
    await assert.rejects(() => fs.stat(path.join(a.home, "key")));
    assert.equal((await new SyncApi(a.server, a.deviceKey).devices()).devices.length, before, "방금 등록한 기기를 도로 지운다");
    // 열쇠 쓰기 단계 실패(열쇠 자리가 폴더) — 같은 결과
    const home2 = a.home + "-2";
    await fs.mkdir(path.join(home2, "key"), { recursive: true });
    await assert.rejects(() => enroll({ server: a.server, name: a.name, home: home2, vault: path.join(a.home, "v2"), area: "note", askPassword: async () => a.password || FAST_PW, log: () => {} }));
    await assert.rejects(() => fs.stat(path.join(home2, "conf.json")), "열쇠 쓰기에 실패해도 conf.json 은 남지 않는다");
    assert.equal((await new SyncApi(a.server, a.deviceKey).devices()).devices.length, before, "열쇠 단계 실패도 기기를 도로 지운다");
    return { rejected: true };
  }
  if (a.action === "mass") {
    // agent_sync --area note: 큰 볼트가 비어 보이면 멈추고, --confirm-deletes 를 붙이면 한 번만 지운다(명령줄 그대로)
    const cli = (...args) => new Promise((res) => execFile(process.execPath, [path.join(path.dirname(fileURLToPath(import.meta.url)), "../../scripts/agent_sync.mjs"), ...args], (err, out, errOut) => res({ code: err ? err.code : 0, out, errOut })));
    const vault = new DiskVault(path.resolve(a.vault));
    for (let i = 0; i < 24; i++) await vault.writeText(`m${String(i).padStart(2, "0")}.md`, "글 " + i);
    const first = await syncOnce({ home: a.home, area: "note" });
    assert.equal(first.pushed, 24);
    for (let i = 0; i < 20; i++) await vault.remove(`m${String(i).padStart(2, "0")}.md`);
    const stop = await cli("sync", "--home", a.home, "--area", "note");
    assert.equal(stop.code, 1, stop.out + stop.errOut);
    assert.match(stop.errOut, /--confirm-deletes/, "명령줄 안내 글(단추가 아니라 옵션)");
    assert.doesNotMatch(stop.errOut, /\[지운 것이 맞아요/, "앱의 단추 이야기는 하지 않는다");
    const inv = await inventory(new SyncApi(a.server, a.deviceKey), await agentKeys(a.home));
    assert.equal(inv.entries.filter((e) => !e.deleted).length, 24, "멈춘 동안 서버는 그대로");
    const ok = await cli("sync", "--home", a.home, "--area", "note", "--confirm-deletes");
    assert.equal(ok.code, 0, ok.out + ok.errOut);
    const inv2 = await inventory(new SyncApi(a.server, a.deviceKey), await agentKeys(a.home));
    assert.equal(inv2.entries.filter((e) => !e.deleted).length, 4);
    const again = await cli("sync", "--home", a.home, "--area", "note");
    assert.equal(again.code, 0, "확인은 한 번만 — 다음 맞춤은 다시 지킨다(지울 것이 더 없으니 통과)");
    return { ok: true };
  }
  if (a.action === "enroll-needs-vault") {
    // 디자이너 영역 등록은 볼트 폴더를 꼭 받는다 — 옛 노트 기본 폴더(~/ergo-vault/note)를 같이 쓰지 않게. 서버에는 묻지도 않는다
    await assert.rejects(() => enroll({ server: a.server, name: a.name, home: a.home, area: "note", askPassword: async () => FAST_PW, log: () => {} }), /--vault/);
    await assert.rejects(() => fs.stat(path.join(a.home, "conf.json")));
    const cli = await new Promise((res) => execFile(process.execPath, [path.join(path.dirname(fileURLToPath(import.meta.url)), "../../scripts/agent_sync.mjs"), "enroll", "--server", a.server, "--name", a.name, "--home", a.home, "--area", "note"], (err, out, errOut) => res({ code: err ? err.code : 0, errOut })));
    assert.equal(cli.code, 2, "명령줄도 사용법 오류로 끝난다: " + cli.errOut);
    assert.match(cli.errOut, /--vault/);
    return { rejected: true };
  }
  throw new Error("모르는 agent 동작: " + a.action);
}

/** IndexedDB 대신 파일에 쓰는 kv — 옛 노트 설정(`sync` 저장소의 `<볼트>:conf`)을 흉내 */
function fileKv(dir) {
  const f = (st, k) => path.join(dir, encodeURIComponent(st + "__" + k) + ".json");
  return {
    get: async (st, k) => readJson(f(st, k)),
    set: async (st, k, v) => { await fs.mkdir(dir, { recursive: true }); await fs.writeFile(f(st, k), JSON.stringify(v)); },
  };
}

/** 옛 노트(단독판)가 하는 일: 설정이 서버 등록(syncReady)일 때만 area 없는 SyncClient 로 맞춘다. 앱의 restoreSync 문이 `if (!syncReady(conf)) return;` */
async function oldStandaloneRun({ kv, V, keys, vault, state }) {
  const conf = await kv.get("sync", V.key("conf"));
  if (!D.syncReady(conf)) return { ran: false };
  const api = new SyncApi(conf.server, conf.deviceKey);
  const client = new SyncClient({ vault, api, keys, deviceName: conf.deviceName || "옛 노트", state: state.s, saveState: async (s) => { state.s = JSON.parse(JSON.stringify(s)); } });
  const r = await client.sync();
  state.s = JSON.parse(JSON.stringify(client.state));
  return { ran: true, pushed: r.pushed.length, pulled: r.pulled.length };
}

async function pairWith(server) {
  const code = (await (await fetch(server + "/api/pair-code", { method: "POST" })).json()).code;
  return SyncApi.pair(server, code, "옛 노트 시험 기기");
}

/** 옛 노트 볼트(옛 확인문) 서버를 만든다(서버는 Rust 시험이 띄운 새 서버) */
async function phaseOldSetup(a) {
  const dev = await pairWith(a.server);
  const { header } = await C.createVaultHeader(FAST_PW, { name: "scrypt", N: 16, r: 1, p: 1 });
  await new SyncApi(a.server, dev.device_key).initVaultHeader(header);
  return { deviceKey: dev.device_key, deviceId: dev.device_id };
}

/** 옛 노트 볼트 서버 위에서: 디자이너 영역(JS·agent)은 거절 · 옮기기 전 옛 동기화 · 옮긴 뒤 안 돎·볼트 바이트 같음 · 되돌리면 다시 돎 */
async function phaseOld(a) {
  const dir = path.resolve(a.dir);
  const vault = new DiskVault(path.join(dir, "vault"));
  await fs.mkdir(path.join(dir, "vault"), { recursive: true });
  const header = await new SyncApi(a.server, a.deviceKey).getVaultHeader();
  const raw = crypto.scryptSync(Buffer.from(FAST_PW.normalize("NFKC")), Buffer.from(C.b64decode(header.salt)), 64, { N: 16, r: 1, p: 1 });
  const keys = await D.keysFromLink({ keys: C.b64encode(new Uint8Array(raw)) });

  // 1) 디자이너 영역(노트)은 옛 노트 볼트를 '다른 앱' 으로 거절하고 서버에 아무것도 올리지 않는다
  await vault.writeText("옛 노트.md", "옛 서버에 있던 글");
  const noteOnOld = new SyncClient({ vault, api: new SyncApi(a.server, a.deviceKey), keys, deviceName: "디자이너 노트", area: "note" });
  await assert.rejects(() => noteOnOld.sync(), (e) => e instanceof C.OtherAppError && /ErgoNote/.test(e.message));
  const api = new SyncApi(a.server, a.deviceKey);
  assert.equal((await inventory(api, keys)).entries.length, 0, "거절된 영역은 옛 서버에 아무것도 올리지 않는다");
  // agent_sync --area note 도 거절하고 열쇠를 만들지 않는다
  await phaseAgent({ action: "enroll-expect-other-app", server: a.server, name: "에이전트", home: path.join(dir, "agent-home"), vault: path.join(dir, "agent-vault"), deviceKey: a.deviceKey, expectDevices: 1 });
  await phaseAgent({ action: "enroll-needs-vault", server: a.server, name: "에이전트", home: path.join(dir, "agent-home-novault") });

  // 2) 옮기기 전: 옛 단독판이 옛 서버로 올린다
  const kv = fileKv(path.join(dir, "kv"));
  const V = { key: (n) => "vault1:" + n };
  const conf = { server: a.server, deviceKey: a.deviceKey, deviceId: a.deviceId, deviceName: "옛 PC", auto: true, filter: { folders: [], types: {} }, conflict: "merge" };
  await kv.set("sync", V.key("conf"), conf);
  const state = { s: undefined };
  const r1 = await oldStandaloneRun({ kv, V, keys, vault, state });
  assert.equal(r1.ran, true);
  assert.equal(r1.pushed, 1, "옮기기 전에는 옛 서버로 올린다");
  const n1 = (await inventory(api, keys)).entries.length;
  assert.equal(n1, 1);

  // 3) 옮기기: 볼트 바이트 같음 · 옛 설정은 지우지 않고 deviceKey 만 movedToDesigner 로
  const snap0 = await snapshot(vault);
  assert.equal(await D.moveToDesigner(kv, V, 1), true);
  assert.deepEqual(await snapshot(vault), snap0, "옮긴 뒤에도 볼트 바이트가 같다");
  const moved = await kv.get("sync", V.key("conf"));
  assert.equal(moved.deviceKey, undefined);
  assert.equal(moved.movedToDesigner.deviceKey, a.deviceKey);
  assert.equal(moved.server, a.server, "옛 설정의 나머지 칸은 그대로");

  // 4) 옮긴 뒤: 같은 PC 의 옛 단독판은 옛 서버로 올리지 않는다(볼트를 고쳐도 서버 항목 수·커서 그대로)
  const cursorBefore = (await inventory(api, keys)).cursor;
  await vault.writeText("옮긴 뒤 고친 글.md", "옛 단독판이 올리면 안 되는 글");
  const r2 = await oldStandaloneRun({ kv, V, keys, vault, state });
  assert.equal(r2.ran, false, "옛 단독판은 동기화 안 함으로 본다");
  const after = await inventory(api, keys);
  assert.equal(after.entries.length, n1, "옛 서버 항목 수 그대로");
  assert.equal(after.cursor, cursorBefore, "옛 서버 커서 그대로");

  // 5) 되돌리기: 옛 동기화가 다시 돈다
  const snap1 = await snapshot(vault);
  assert.equal(await D.moveBackFromDesigner(kv, V), true);
  assert.deepEqual(await snapshot(vault), snap1);
  assert.deepEqual(await kv.get("sync", V.key("conf")), conf, "되돌리면 옛 설정 그대로");
  const r3 = await oldStandaloneRun({ kv, V, keys, vault, state });
  assert.equal(r3.ran, true);
  assert.equal(r3.pushed, 1, "되돌린 뒤 옛 동기화가 다시 올린다");
  assert.equal((await inventory(api, keys)).entries.length, n1 + 1);
  return { ok: true, n1, afterMove: after.entries.length, afterRestore: n1 + 1 };
}

const PHASES = { client: phaseClient, agent: phaseAgent, "old-setup": phaseOldSetup, old: phaseOld };
const [phase, argFile] = process.argv.slice(2);
if (!PHASES[phase]) { console.error("단계: " + Object.keys(PHASES).join(" · ")); process.exit(2); }
const args = JSON.parse(await fs.readFile(argFile, "utf8"));
try {
  const out = await PHASES[phase](args);
  console.log(JSON.stringify(out));
} catch (e) {
  console.error(String((e && e.stack) || e));
  process.exit(1);
}
