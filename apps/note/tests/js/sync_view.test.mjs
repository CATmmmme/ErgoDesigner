// 합성 볼트와 가짜 서버로만 동기화 화면의 자료 계약을 확인한다.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const M = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const app = (await readFile(new URL(web("app.js")), "utf8")).replace(/\r\n/g, "\n");
const appFunction = (name) => {
  const start = app.search(new RegExp(`(?:async )?function ${name}\\(`));
  assert.ok(start >= 0, name);
  return app.slice(start, app.indexOf("\n}", start) + 2);
};
const appParts = (names, scope) => new Function(...Object.keys(scope), names.map(appFunction).join("\n") + `\nreturn { ${names.join(",")} };`)(...Object.values(scope));
async function pair() {
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("화면 시험 암호", FAST);
  await api("A").initVaultHeader(header);
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const client = (vault) => new M.SyncClient({ vault, api: api(vault.name), keys, deviceName: vault.name });
  return { A, B, ca: client(A), cb: client(B), drive, keys };
}

test("golden 두 기기: 받은 판의 올린 기기 이름을 기록, 저장 상태에는 기록 없음", async () => {
  const { B, ca, cb } = await pair();
  await B.writeText("노트.md", "로그에 들어가면 안 되는 내용"); await cb.sync(); await ca.sync();
  assert.deepEqual(ca.log.map(({ action, path, device }) => ({ action, path, device })), [{ action: "받음", path: "노트.md", device: "B" }]);
  assert.ok(!JSON.stringify(ca.log).includes("로그에 들어가면"));
  assert.ok(!JSON.stringify(ca.state).includes('"log"'));
});

test("edge 기록: 501번째에서 첫 줄 버림, 빈 보고는 줄 추가 없음", () => {
  const log = [];
  for (let i = 0; i < 501; i++) M.appendSyncLog(log, { pushed: [`${i}.md`] }, i);
  assert.equal(log.length, 500); assert.equal(log[0].path, "1.md"); assert.equal(log.at(-1).path, "500.md");
  M.appendSyncLog(log, {}, 502); assert.equal(log.length, 500);
});

test("regression 기록: 작업 전체와 오류를 내용 없이 기록", async () => {
  const log = [];
  M.appendSyncLog(log, { pushed: ["a"], pulled: ["b"], removed: ["c"], deletedRemote: ["d"], merged: ["e"], conflicts: [{ path: "f", savedAs: "f 사본" }], lastModified: ["g"], skipped: ["h"], deferred: ["i"], undecryptable: ["암호문id"] }, 123);
  assert.deepEqual(log.map((r) => r.action), ["올림", "받음", "지움", "원격 지움", "합침", "충돌 사본", "마지막 수정 우선", "건너뜀", "미룸", "오류"]);
  assert.equal(log.at(-1).path, "");
  const { ca } = await pair(); ca.api.getVaultHeader = async () => { throw new Error("비밀 오류 본문"); };
  await assert.rejects(() => ca.sync());
  assert.deepEqual(ca.log.map(({ action, path }) => ({ action, path })), [{ action: "오류", path: "" }]);
  assert.ok(!JSON.stringify(ca.log).includes("비밀 오류"));
});

test("golden 처음 연결: 양쪽에 파일이 있으면 물음, 승인 뒤 한 번만", async () => {
  const { A, B, ca, cb } = await pair();
  await A.writeText("A.md", "A"); await B.writeText("B.md", "B"); await cb.sync();
  let asked = 0;
  assert.equal(await ca.confirmConnection(() => { asked++; return true; }), true);
  assert.equal(await ca.confirmConnection(() => { asked++; return true; }), true);
  assert.equal(asked, 1);
});

test("regression 처음 연결: 취소는 로컬·원격·상태를 그대로 둠", async () => {
  const { A, B, ca, cb, drive } = await pair();
  await A.writeText("같음.md", "로컬"); await B.writeText("같음.md", "원격"); await cb.sync();
  const before = structuredClone([...drive.files]);
  const state = JSON.stringify(ca.state), at = drive.requests.length;
  assert.equal(await ca.confirmConnection(() => false), false);
  assert.equal(await A.readText("같음.md"), "로컬"); assert.equal(await B.readText("같음.md"), "원격");
  assert.deepEqual([...drive.files], before); assert.equal(JSON.stringify(ca.state), state);
  assert.ok(drive.requests.slice(at).every((r) => r.method === "GET"));
  assert.equal(ca.running, false);
});

test("edge 처음 연결: 한쪽이 비었거나 이미 맞춘 기기는 안 물음", async () => {
  const { A, B, ca, cb } = await pair();
  const no = () => assert.fail("묻지 않아야 함");
  await A.writeText("A.md", "A"); assert.equal(await ca.confirmConnection(no), true); // 원격이 빔
  await ca.sync(); assert.equal(await cb.confirmConnection(no), true); // 로컬이 빔
  await cb.sync(); await B.writeText("B.md", "B");
  cb.api.call = () => assert.fail("이미 맞췄으면 원격 확인도 없음");
  assert.equal(await cb.confirmConnection(no), true);
});

test("golden 글 아닌 판: 바이트 그대로 쓰고 앞 파일은 .trash에 그대로 보존", async () => {
  const { A, B, ca, cb } = await pair();
  const old = new Uint8Array([137, 80, 0, 255, 192, 128]), current = new Uint8Array([0, 129, 254, 1]);
  await B.write("폴더/그림.png", old); await cb.sync(); const h = await cb.history("폴더/그림.png");
  await A.write("폴더/그림.png", current);
  const bytes = await ca.fetchVersion("폴더/그림.png", h.versions[0].version);
  assert.equal(M.syncVersionText("폴더/그림.png", bytes), null);
  await M.restoreVersionBytes(A, "폴더/그림.png", bytes);
  assert.deepEqual(await A.read("폴더/그림.png"), old);
  assert.deepEqual(await A.read(".trash/그림.png"), current);
});

test("edge 글 판 분류: 알려진 확장자만 미리보기, 잘못된 UTF-8은 바이트 복원", () => {
  for (const path of ["a.md", "a.txt", "a.canvas", "a.json"]) assert.equal(M.syncVersionText(path, new TextEncoder().encode("글")), "글");
  for (const path of ["a.svg", "a.csv", "a.png"]) assert.equal(M.syncVersionText(path, new TextEncoder().encode("글")), null);
  assert.equal(M.syncVersionText("a.md", new Uint8Array([255])), null);
});

test("regression 복원: 받는 사이 같은 경로에 생긴 파일과 폴더는 보존", async () => {
  const v = new MemoryVault("경계"); await v.writeText("새.png", "새 파일");
  await assert.rejects(() => M.restoreVersionBytes(v, "새.png", new Uint8Array([1]), { missingOnly: true }), /같은 경로/);
  assert.equal(await v.readText("새.png"), "새 파일");
  await v.mkdir("폴더.png"); await assert.rejects(() => M.restoreVersionBytes(v, "폴더.png", new Uint8Array([1])), /폴더/);
  assert.equal((await v.stat("폴더.png")).kind, "folder");
});

test("regression 앱 첫 연결 취소: 실제 시작 흐름이 클라이언트·자동 타이머를 끄고 파일·설정 불변", async () => {
  const { A, B, cb, ca, keys, drive } = await pair();
  await A.writeText("같음.md", "로컬"); await B.writeText("같음.md", "원격"); await cb.sync();
  const V = { id: "A", vault: A, key: (k) => "A:" + k, closed: false };
  const S = { v: V, vault: A, docs: new Map(), ws: { side: "sync" } };
  let stopped = 0, asked = 0, writes = 0;
  const before = structuredClone([...drive.files]);
  const e = appParts(["startSync", "syncNow"], { S, SyncClient: M.SyncClient, SyncError: M.SyncError, WrongPasswordError: C.WrongPasswordError,
    SyncApi: function () { return ca.api; }, kvGet: async () => null, kvSet: async () => { writes++; }, syncStateKey: () => "A:state",
    clearInterval: () => { stopped++; }, setInterval: () => 1, updateStatus() {}, renderSync() {}, renderFiles() {},
    dialog: async (d) => { asked++; assert.deepEqual(d.buttons.map((b) => b.label), ["취소", "합치기"]); return false; }, h: (_t, a) => a,
    flushAll: () => assert.fail("취소 앞에는 저장도 안 함"), toast() {},
  });
  await e.startSync({ auto: true, deviceName: "A", server: "http://sync.test", deviceKey: "k" }, keys);
  const running = S.syncing; assert.ok(running); await running.done;
  assert.equal(asked, 1); assert.equal(S.sync, null); assert.equal(S.syncing, null); assert.ok(stopped >= 2);
  assert.equal(writes, 0); assert.deepEqual([...drive.files], before); assert.equal(await A.readText("같음.md"), "로컬");
});

test("golden 앱 서버 판 기록: 그림 복원 단추는 글 미리보기 없이 바이트·휴지통 흐름 사용", async () => {
  const { A, B, ca, cb } = await pair();
  const old = new Uint8Array([137, 80, 255, 0]), current = new Uint8Array([193, 128, 0]);
  await B.write("그림.png", old); await cb.sync(); await A.write("그림.png", current);
  const buttons = [], V = { vault: A, closed: false, run: (_p, fn) => fn() };
  const S = { v: V, sync: ca, docs: new Map() };
  let dialogs = 0;
  const e = appParts(["serverHistoryDialog"], { S, SyncError: M.SyncError, syncVersionText: M.syncVersionText, restoreVersionBytes: M.restoreVersionBytes,
    h: (tag, attrs, ...children) => { const n = { tag, ...attrs, children, append() {} }; if (tag === "button") buttons.push(n); return n; },
    dialog: async () => { dialogs++; }, fmtTime: String, fmtBytes: String, basename: (p) => p,
    restoreText: () => assert.fail("그림은 글 미리보기 금지"), flushAll: async () => {}, refreshFiles: async () => {}, reloadDoc: async () => {}, refreshEmbedsOf() {}, scheduleAutoSync() {},
    toast: (msg, kind) => { assert.notEqual(kind, "err", msg); },
  });
  await e.serverHistoryDialog("그림.png"); assert.equal(buttons[0].children[0], "되돌리기");
  await buttons[0].on.click(); assert.equal(dialogs, 1);
  assert.deepEqual(await A.read("그림.png"), old); assert.deepEqual(await A.read(".trash/그림.png"), current);
});

test("regression F5 처음 연결: 루트 환영 노트만 제외하고 사용자 파일은 확인", async () => {
  const { A, B, ca, cb } = await pair();
  await B.writeText("일.md", "원격 글"); await cb.sync();
  await A.writeText("환영해요.md", "# 환영해요");
  let asked = 0;
  const confirm = () => { asked++; return false; };
  assert.equal(await ca.confirmConnection(confirm), true); assert.equal(asked, 0);
  await A.writeText("내 노트.md", "사용자 글");
  assert.equal(await ca.confirmConnection(confirm), false); assert.equal(asked, 1);
  await A.trash("내 노트.md"); await A.writeText("폴더/환영해요.md", "사용자 글");
  assert.equal(await ca.confirmConnection(confirm), false); assert.equal(asked, 2);
});

test("regression N1 처음 연결: 원격 환영 노트가 고쳐 쓴 글이면 환영 노트뿐인 새 볼트도 묻고, 같으면 안 물음", async () => {
  const { A, B, ca, cb } = await pair();
  await B.writeText("환영해요.md", "# 환영해요"); await cb.sync();
  await A.writeText("환영해요.md", "# 환영해요");
  let asked = 0;
  const confirm = () => { asked++; return false; };
  assert.equal(await ca.confirmConnection(confirm), true); assert.equal(asked, 0);
  await B.writeText("환영해요.md", "고쳐 쓴 내 글"); await cb.sync();
  assert.equal(await ca.confirmConnection(confirm), false); assert.equal(asked, 1);
});

await run();
