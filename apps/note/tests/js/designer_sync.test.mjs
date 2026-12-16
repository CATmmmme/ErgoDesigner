// 디자이너 안 노트 동기화(R0739 4c) — 가짜 서버·합성 볼트만. 진짜 서버 실행 파일로 Rust 엔진·agent_sync 와 한 볼트를 맞추는 종단 시험은 허브 core `todosync_e2e.rs`(designer_note_*)가 이 폴더의 designer_e2e.mjs 를 불러 돈다.
// 보는 것: ① `area: "note"` 가 선 위 경로·메타에 `note/` 를 붙이고 다른 영역(hub/·pad/) 항목은 조용히 건너뜀 ② 볼트 확인문(옛 노트·허브 볼트는 '다른 앱' 으로 거절) ③ 패드 스위치가 꺼 있거나 패드 폴더가 볼트 밖이면 패드 문서도 노트가 올리고, 볼트 안 패드 폴더 밑 계산서 파일(`pad_skip`)은 패드 영역이 맡아 안 올림(4d) ④ 열쇠는 꺼낼 수 없는 CryptoKey
// ⑤ 옮기기·되돌리기(볼트 바이트 같음·옛 단독판 준비 판정) ⑥ app.js 의 applyDesignerLink 배선(실제 함수 본문을 가짜 S·가짜 껍데기로).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient, fileSyncMark, syncIgnoredIn, areaPrefix, padOwned, padDocsOk } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));
const D = await import(web("designer_sync.js"));

const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const dec = new TextDecoder();

/** 디자이너 확인문의 볼트 하나와 그 위에 영역별 클라이언트를 만든다 */
async function setup() {
  const server = new FakeServer();
  const first = server.api("첫 기기");
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", FAST, undefined, C.DESIGNER_CHECK_TEXT);
  await first.initVaultHeader(header);
  const client = (area, name, vault = new MemoryVault()) => ({ vault, c: new SyncClient({ vault, api: server.api(name), keys, deviceName: name, area }) });
  return { server, header, keys, client };
}
const files = async (v) => (await v.list()).filter((f) => f.kind === "file" && !f.path.startsWith(".")).map((f) => f.path).sort();
const metaPaths = async (server, keys) => {
  const out = [];
  for (const [id, e] of server.files) out.push((JSON.parse(dec.decode(await C.decryptBytes(keys, Uint8Array.from(atob(e.meta), (ch) => ch.charCodeAt(0)), id + "|meta")))).path);
  return out.sort();
};

test("노트 영역: 선 위 경로와 메타 경로에 note/ 가 붙고 id 는 그 경로의 pathId 다", async () => {
  const { server, keys, client } = await setup();
  const A = client("note", "A");
  await A.vault.writeText("할 일/메모.md", "내용");
  const r = await A.c.sync();
  assert.deepEqual(r.pushed, ["할 일/메모.md"]);
  assert.deepEqual(await metaPaths(server, keys), ["note/할 일/메모.md"]);
  assert.ok(server.files.has(await C.pathId(keys, "note/할 일/메모.md")), "id = HMAC(note/…)");
  assert.ok(!server.files.has(await C.pathId(keys, "할 일/메모.md")), "앞머리 없는 옛 id 는 만들지 않는다");
  assert.equal(areaPrefix("note"), "note/");
  assert.equal(areaPrefix(null), "");
});

test("두 노트 기기가 맞추고 지움·고침도 간다(앞머리는 받을 때 떼어 로컬 경로가 그대로)", async () => {
  const { client } = await setup();
  const A = client("note", "A"), B = client("note", "B");
  await A.vault.writeText("a/b.md", "첫 글");
  await A.c.sync(); await B.c.sync();
  assert.deepEqual(await files(B.vault), ["a/b.md"]);
  assert.equal(await B.vault.readText("a/b.md"), "첫 글");
  await A.vault.writeText("a/b.md", "고친 글"); await A.c.sync(); await B.c.sync();
  assert.equal(await B.vault.readText("a/b.md"), "고친 글");
  await A.vault.remove("a/b.md"); await A.c.sync(); await B.c.sync();
  assert.deepEqual(await files(B.vault), []);
});

test("다른 영역(hub/·pad/) 항목은 노트 볼트에 쓰이지 않고 알림·지움·변경도 없다 — 서로의 영역을 쓰지 않는다", async () => {
  const { server, keys, client } = await setup();
  const hub = client("hub", "허브 엔진 대역"), pad = client("pad", "패드 대역"), note = client("note", "노트");
  await hub.vault.writeText("data/todo/tasks/t1.json", "{\"id\":\"t1\"}");
  await pad.vault.writeText("docs/계산서.odpad", "x");
  await note.vault.writeText("노트.md", "노트 글");
  for (const x of [hub, pad, note]) await x.c.sync();
  const before = await metaPaths(server, keys);
  assert.deepEqual(before, ["hub/data/todo/tasks/t1.json", "note/노트.md", "pad/docs/계산서.odpad"]);
  const r = await note.c.sync();
  assert.deepEqual(await files(note.vault), ["노트.md"], "허브·패드 파일이 노트 볼트에 안 써진다");
  assert.deepEqual([r.pulled, r.removed, r.deletedRemote, r.undecryptable, r.conflicts, r.deferred], [[], [], [], [], [], []]);
  // 노트 쪽에서 지워도 다른 영역 항목은 서버에 그대로
  await note.vault.remove("노트.md"); await note.c.sync();
  const versions = [...server.files.values()].filter((e) => !e.deleted).length;
  assert.equal(versions, 2, "허브·패드 항목 둘만 산다");
  // 반대로 허브·패드 쪽 클라이언트도 노트 항목을 쓰지 않는다
  await hub.c.sync(); assert.deepEqual(await files(hub.vault), ["data/todo/tasks/t1.json"]);
});

test("볼트 확인문: 노트 영역은 옛 노트·옛 허브 볼트를 '다른 앱' 으로 거절하고 옛 노트(영역 없음)는 디자이너 볼트를 암호 틀림으로 본다", async () => {
  // 옛 노트 볼트
  const old = new FakeServer();
  const o = await C.createVaultHeader("합성 볼트 암호", FAST);
  await old.api("옛").initVaultHeader(o.header);
  const noteOnOld = new SyncClient({ vault: new MemoryVault(), api: old.api("옛"), keys: o.keys, deviceName: "옛", area: "note" });
  await assert.rejects(() => noteOnOld.sync(), (e) => e instanceof C.OtherAppError && /ErgoNote/.test(e.message) && !(e instanceof C.WrongPasswordError));
  assert.equal(old.files.size, 0, "옛 서버에 아무것도 안 올렸다");
  // 옛 허브 볼트(확인문만 흉내)
  const hub = new FakeServer();
  const h = await C.createVaultHeader("합성 볼트 암호", FAST, undefined, "ergohub-todo-vault-check-v1");
  await hub.api("허브").initVaultHeader(h.header);
  await assert.rejects(() => C.openVaultHeader("합성 볼트 암호", h.header, undefined, C.DESIGNER_CHECK_TEXT), (e) => e instanceof C.OtherAppError && /ErgoHub/.test(e.message));
  // 모르는 확인문은 암호 틀림
  const u = await C.createVaultHeader("합성 볼트 암호", FAST, undefined, "someone-elses-check");
  await assert.rejects(() => C.openVaultHeader("합성 볼트 암호", u.header, undefined, C.DESIGNER_CHECK_TEXT), C.WrongPasswordError);
  // 디자이너 볼트 + 옛 노트 판(영역 없음, 기본 확인문) → 옛 그대로 '암호 틀림'
  const d = await C.createVaultHeader("합성 볼트 암호", FAST, undefined, C.DESIGNER_CHECK_TEXT);
  await assert.rejects(() => C.verifyKeys(d.keys, d.header), C.WrongPasswordError);
  await assert.rejects(() => C.openVaultHeader("합성 볼트 암호", d.header), C.WrongPasswordError);
  // 맞는 쌍은 열린다
  await C.verifyKeys(d.keys, d.header, C.DESIGNER_CHECK_TEXT);
  await C.openVaultHeader("합성 볼트 암호", d.header, undefined, C.DESIGNER_CHECK_TEXT);
  await C.verifyKeys(o.keys, o.header);
});

test("패드 영역을 안 쓰면(pad_skip 없음 — 패드 스위치 끔·패드 폴더가 볼트 밖) 한 볼트 패드/ 안의 패드 문서도 옛 노트 동기화처럼 그대로 올린다(4c 와 같다)", async () => {
  const { server, keys, client } = await setup();
  const A = client("note", "A");
  await A.vault.writeText("패드/계산서.odpad", "x");
  await A.vault.writeText("패드/계산서.odpad.journal", "j");
  await A.vault.writeText("패드/계산서.odpad.results.json", "{}");
  await A.vault.writeText("패드/프로젝트.mdproj", "x");
  await A.vault.writeText("패드/계산서.odpad.assets/그림.png", "x");
  await A.vault.writeText("패드/메모.md", "패드 폴더 안 노트 글");
  const r = await A.c.sync();
  assert.deepEqual(r.pushed.sort(), ["패드/계산서.odpad", "패드/계산서.odpad.assets/그림.png", "패드/계산서.odpad.journal", "패드/계산서.odpad.results.json", "패드/메모.md", "패드/프로젝트.mdproj"].sort());
  assert.equal((await metaPaths(server, keys)).length, 6);
  for (const p of ["패드/계산서.odpad", "패드/계산서.odpad.assets/그림.png", "패드/프로젝트.mdproj"]) assert.equal(syncIgnoredIn("note", p), false, p);
  assert.equal(syncIgnoredIn("note", "패드/계산서.odpad", null), false);
  assert.equal(fileSyncMark("패드/계산서.odpad", { size: 1, mtime: 1 }, null, true, "note"), "push");
});

const H64 = "a".repeat(64);
const cases = JSON.parse(readFileSync(new URL("./pad_owned_cases.json", import.meta.url), "utf8"));
const fill = (p) => p.replace("{H64}", H64).replace("{G64}", "G".repeat(64));
test("padOwned: 패드 영역이 실제로 올리는 것(계산서·곁 그림 자산)과 기기 전용 곁 파일·휴지통만 참 — Rust owned_by_pad_docs 와 같은 표(pad_owned_cases.json)", () => {
  for (const p of cases.owned) assert.equal(padOwned(fill(p)), true, p);
  for (const p of cases.not_owned) assert.equal(padOwned(fill(p)), false, p);
});

test("padOwned(4d 결함 찾기 2회차): 소유는 자리·확장자 — 길이·깊이·이름이 한도를 넘어 패드가 못 올리는 계산서도 패드 몫이라(패드가 '동기화 안 됨'으로 알림) 노트가 보통 파일로 올리지 않는다", () => {
  const long = "가".repeat(55);
  assert.equal(padOwned(`${long}/${long}/프로젝트/축 계산.odpad`), true, "긴 한글 경로");
  assert.equal(padOwned(`${"가".repeat(85)}.odpad`), true, "조각 255바이트 초과도 패드 몫");
  assert.equal(padOwned(`${Array(5).fill("a".repeat(200)).join("/")}.odpad`), true, "경로 합 1000바이트 초과도 패드 몫");
  assert.equal(padOwned(`${Array(17).fill("a").join("/")}/f.odpad`), true, "폴더 17단도 패드 몫");
  assert.equal(padOwned("a/CON.mdproj"), true, "윈도 예약 이름도 패드 몫(노트가 올리면 윈도에서 쓸 수 없다)");
  assert.equal(padOwned("a/.숨김/f.odpad"), false, "점으로 시작하는 폴더는 패드가 안 본다");
  assert.equal(padOwned("a/그림.png"), false);
});

test("pad_skip: 볼트 안 패드 폴더 밑 계산서·자산·저널은 노트가 올리지 않고, 그 밖(메모·csv·다른 폴더의 같은 확장자)은 올린다", async () => {
  const { server, keys, client } = await setup();
  const A = client("note", "A");
  A.c.padSkip = "패드";
  await A.vault.writeText("패드/계산서.odpad", "x");
  await A.vault.writeText("패드/하위/기둥.mdproj", "x");
  await A.vault.writeText("패드/계산서.odpad.journal", "j");
  await A.vault.writeText("패드/계산서.results.json", "{}");
  await A.vault.writeText(`패드/계산서.assets/${H64}`, "img");
  await A.vault.writeText("패드/.trash/옛.odpad", "t");
  await A.vault.writeText("패드/메모.md", "패드 폴더 안 노트 글");
  await A.vault.writeText("패드/표.csv", "a,b");
  await A.vault.writeText("패드/계산서.assets/그림.png", "x");
  await A.vault.writeText("패드2/계산서.odpad", "다른 폴더 — 이름만 앞이 같다");
  await A.vault.writeText("노트/계산서.odpad", "볼트의 다른 폴더");
  const r = await A.c.sync();
  assert.deepEqual(r.pushed.sort(), ["노트/계산서.odpad", "패드/메모.md", "패드/표.csv", "패드/계산서.assets/그림.png", "패드2/계산서.odpad"].sort());
  assert.equal((await metaPaths(server, keys)).length, 5);
  assert.equal(syncIgnoredIn("note", "패드/계산서.odpad", "패드"), true);
  assert.equal(syncIgnoredIn("hub", "패드/계산서.odpad", "패드"), false, "노트 영역만 쓴다");
  assert.equal(syncIgnoredIn("note", "패드2/계산서.odpad", "패드"), false);
  assert.equal(fileSyncMark("패드/계산서.odpad", { size: 1, mtime: 1 }, null, true, "note", "패드"), null, "패드 영역 몫은 노트 나무에 동기화 표시를 안 단다");
  assert.equal(fileSyncMark("패드/메모.md", { size: 1, mtime: 1 }, null, true, "note", "패드"), "push");
});

test("pad_skip 이 빈 글자면 패드 폴더가 볼트 뿌리다 — 뿌리의 계산서도 건너뛴다(null 과 다르다)", async () => {
  const { client } = await setup();
  const A = client("note", "A");
  A.c.padSkip = "";
  await A.vault.writeText("보.odpad", "x");
  await A.vault.writeText("보.assets/" + H64, "i");
  await A.vault.writeText("하위/기둥.mdproj", "x");
  await A.vault.writeText("메모.md", "m");
  const r = await A.c.sync();
  assert.deepEqual(r.pushed, ["메모.md"]);
});

test("pad_skip: 프로젝트 보드(.odboard)·그 저널·곁 그림도 패드 영역 몫이라 노트가 올리지 않는다(보드 설계 7.2)", async () => {
  const { client } = await setup();
  const A = client("note", "A");
  A.c.padSkip = "패드";
  await A.vault.writeText("패드/프로젝트.odboard", "{}");
  await A.vault.writeText("패드/프로젝트.odboard.journal", "j");
  await A.vault.writeText("패드/하위/둘째.ODBOARD", "{}");
  await A.vault.writeText(`패드/프로젝트.assets/${H64}`, "img");
  await A.vault.writeText("패드/메모.md", "패드 폴더 안 노트 글");
  await A.vault.writeText("노트/프로젝트.odboard", "볼트의 다른 폴더");
  const r = await A.c.sync();
  assert.deepEqual(r.pushed.sort(), ["노트/프로젝트.odboard", "패드/메모.md"].sort());
  assert.equal(padDocsOk("프로젝트.odboard"), true);
  assert.equal(padDocsOk("프로젝트.odboard.journal"), false, "저널은 기기 전용 — 패드 영역도 올리지 않는다");
});

test("pad_skip 으로 건너뛰는 경로의 옛 기록(4c 때 올린 note/패드/…)은 서버에서 지워지지 않는다 — 패드 스위치를 켜는 것만으로 파일이 사라지지 않는다", async () => {
  const { server, keys, client } = await setup();
  const A = client("note", "A");
  await A.vault.writeText("패드/계산서.odpad", "x");
  await A.vault.writeText("패드/메모.md", "m");
  await A.c.sync();
  assert.equal((await metaPaths(server, keys)).length, 2);
  A.c.padSkip = "패드"; // 4d: 패드 스위치를 켰다
  const r = await A.c.sync();
  assert.deepEqual([r.pushed, r.deleted ?? []].flat(), []);
  assert.equal((await metaPaths(server, keys)).length, 2, "옛 note/패드/계산서.odpad 는 그대로 남는다");
  assert.equal(await A.vault.readText("패드/계산서.odpad"), "x", "이 PC 파일도 그대로");
  A.c.padSkip = null; // 다시 끈다 — 옛 4c 처럼 돌아간다
  const r2 = await A.c.sync();
  assert.deepEqual([r2.pushed, r2.pulled].flat(), []);
});

test("판 기록·판 내려받기도 note/ 를 붙여 찾고 앞머리를 떼어 보여 준다", async () => {
  const { client } = await setup();
  const A = client("note", "A");
  await A.vault.writeText("지울 글.md", "v1"); await A.c.sync();
  await A.vault.writeText("지울 글.md", "v2"); await A.c.sync();
  const h = await A.c.history("지울 글.md");
  assert.equal(h.versions.length, 2);
  const oldest = h.versions.reduce((a, b) => (a.version < b.version ? a : b));
  assert.equal(dec.decode(await A.c.fetchVersion("지울 글.md", oldest.version)), "v1");
  // 지운 파일 목록·되살리기(/api/deleted)는 가짜 서버에 없어 진짜 서버 종단 시험(designer_e2e.mjs)에서 본다.
});

test("접속 정보의 열쇠: 꺼낼 수 없는 CryptoKey 둘, link.keys 는 비워지고, 64바이트가 아니면 거절", async () => {
  const raw = crypto.getRandomValues(new Uint8Array(64));
  const link = { keys: C.b64encode(raw) };
  const k = await D.keysFromLink(link);
  assert.equal(link.keys, "", "접속 정보 객체에서 열쇠 글자가 사라진다");
  assert.equal(k.encKey.extractable, false);
  assert.equal(k.macKey.extractable, false);
  await assert.rejects(() => crypto.subtle.exportKey("raw", k.encKey));
  // 같은 64바이트로 옛 방식(deriveKeys 와 같은 가져오기)과 같은 열쇠 — 한 볼트를 같이 푼다
  const same = { encKey: await crypto.subtle.importKey("raw", raw.slice(0, 32), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]), macKey: await crypto.subtle.importKey("raw", raw.slice(32), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]) };
  assert.equal(await C.pathId(k, "note/a.md"), await C.pathId(same, "note/a.md"));
  await assert.rejects(() => D.keysFromLink({ keys: C.b64encode(new Uint8Array(32)) }), /열쇠 모양/);
});

test("fetchLink: 껍데기 답을 {link}·{link:null, reason}·{error} 로 가른다", async () => {
  const call = (r) => ({ __ergo: { invoke: async (c, a) => { assert.equal(c, "sync_link"); assert.deepEqual(Object.keys(a).sort(), ["area", "vault"]); assert.equal(a.area, "note"); if (r instanceof Error) throw r; return r; } } });
  const full = { linked: true, area: "note", server: "http://127.0.0.1:1", device_id: "d", device_key: "k", device_name: "집", keys: "AA==", auto: true };
  assert.deepEqual((await D.fetchLink(call(full), "/v")).link, full);
  assert.deepEqual(await D.fetchLink(call({ linked: false, reason: "area_off" }), "/v"), { link: null, reason: "area_off" });
  assert.deepEqual(await D.fetchLink(call({ linked: false, reason: "other_vault" }), "/v"), { link: null, reason: "other_vault" });
  assert.match((await D.fetchLink(call(new Error("열쇠 파일이 망가졌어요")), "/v")).error, /망가졌어요/);
  assert.ok((await D.fetchLink(call({ linked: true }), "/v")).error, "서버·키 없는 연결 답은 믿지 않는다");
  assert.ok((await D.fetchLink(call(null), "/v")).error);
});

/** IndexedDB kv 대역 */
function kvFake(entries = {}) {
  const m = new Map(Object.entries(entries).map(([k, v]) => [k, structuredClone(v)]));
  const writes = [];
  return { m, writes, get: async (st, k) => structuredClone(m.get(st + "/" + k) ?? null), set: async (st, k, v) => { writes.push(st + "/" + k); m.set(st + "/" + k, structuredClone(v)); } };
}
const V = { key: (n) => "V:" + n };

test("옮기기·되돌리기: deviceKey 가 movedToDesigner 로 갔다 오고 나머지 칸·볼트 파일 바이트는 그대로, 옛 판은 준비 안 된 것으로 본다", async () => {
  const vault = new MemoryVault();
  await vault.writeText("노트.md", "본문");
  await vault.writeText("그림.bin", "bin");
  const snap = async () => JSON.stringify(await Promise.all((await vault.list()).filter((f) => f.kind === "file").map(async (f) => [f.path, [...await vault.read(f.path)]])));
  const before = await snap();
  const conf = { server: "https://옛서버.example", deviceKey: "옛-기기-키", deviceId: "d1", deviceName: "집 PC", auto: true, filter: { folders: ["큰 폴더"], types: { pdf: false } }, conflict: "copy" };
  const kv = kvFake({ "sync/V:conf": conf, "sync/V:state": { cursor: 7, files: { "노트.md": { id: "x" } } }, "keys/V": { enc: 1 } });
  assert.equal(D.syncReady(conf), true);
  assert.equal(await D.moveToDesigner(kv, V, 1234), true);
  const moved = kv.m.get("sync/V:conf");
  assert.equal(moved.deviceKey, undefined);
  assert.deepEqual(moved.movedToDesigner, { deviceKey: "옛-기기-키", at: 1234 });
  const { movedToDesigner: _m, ...movedRest } = moved, { deviceKey: _d, ...confRest } = conf;
  assert.deepEqual(movedRest, confRest, "다른 칸 그대로");
  assert.equal(D.syncReady(moved), false, "같은 PC 에 남은 옛 단독판(syncReady)은 옛 서버로 안 올린다");
  assert.deepEqual(kv.writes, ["sync/V:conf"], "옛 상태·키는 읽지도 쓰지도 지우지도 않는다");
  assert.deepEqual(kv.m.get("sync/V:state"), { cursor: 7, files: { "노트.md": { id: "x" } } });
  assert.equal(await D.moveToDesigner(kv, V), false, "두 번째는 할 것이 없다");
  assert.equal(await snap(), before, "볼트 바이트 같음");
  assert.equal(await D.moveBackFromDesigner(kv, V), true);
  assert.deepEqual(kv.m.get("sync/V:conf"), conf, "되돌리면 옛 설정 그대로");
  assert.equal(D.syncReady(kv.m.get("sync/V:conf")), true, "옛 동기화가 다시 돈다");
  assert.equal(await D.moveBackFromDesigner(kv, V), false);
  assert.equal(await snap(), before);
  assert.equal(D.movedConf(null), null);
  assert.equal(D.movedConf({ server: "x" }), null, "옛 Drive 설정 같은 deviceKey 없는 설정은 건드리지 않는다");
  assert.equal(D.restoredConf({ deviceKey: "새로 등록", movedToDesigner: { deviceKey: "옛" } }), null, "이미 deviceKey 가 있으면 덮지 않는다");
});

// ---- app.js 의 applyDesignerLink 배선: 실제 함수 본문을 가짜 S·가짜 껍데기로 ----
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const WIRE = srcFn(app, "applyDesignerLink") + srcFn(app, "relinkSoon") + srcCut(app, "async function syncConf", "const tauriInvoke");

function wire({ invoke, meta = { kind: "tauri", path: "/vault" }, conf = null, syncing = null }) {
  const kv = kvFake(conf ? { "sync/V:conf": conf } : {});
  const starts = [];
  const S = { v: { key: V.key, closed: false }, meta, sync: null, keys: null, syncing, syncTimer: 0 };
  const ctx = {
    S, window: { __ergo: { invoke } }, kvGet: kv.get, kvSet: kv.set, fetchLink: D.fetchLink, keysFromLink: D.keysFromLink, designerConf: D.designerConf, sameLink: D.sameLink,
    moveToDesigner: D.moveToDesigner, connectionIdentity: D.connectionIdentity, updateStatus() {}, renderSync() {}, clearInterval() {}, setTimeout: (f) => f && 0,
    startSync: async (conf2, keys, header, area) => { starts.push({ conf: conf2, keys, header, area }); S.sync = { area, auto: conf2.auto, designerLink: null }; return true; },
  };
  const e = new Function("c", `with(new Proxy(c,{has:(t,k)=>typeof k==="string"&&(k in t||!(k in globalThis)),get:(t,k)=>{if(k===Symbol.unscopables)return undefined;if(k in t)return t[k];throw new Error("시험 환경에 없는 이름: "+String(k))}})){${WIRE};return {applyDesignerLink,syncConf}}`)(ctx);
  return { e, kv, starts, S };
}
const LINK = (extra = {}) => ({ linked: true, area: "note", server: "http://127.0.0.1:9", device_id: "D", device_key: "새-기기-키", device_name: "집 PC", keys: C.b64encode(crypto.getRandomValues(new Uint8Array(64))), auto: true, ...extra });
const OLD = () => ({ server: "https://옛서버.example", deviceKey: "옛-키", deviceName: "집", auto: true, filter: { folders: ["x"], types: {} }, conflict: "copy" });

test("옛 노트 동기화의 준비 판정(app.js syncReady)과 designer_sync.syncReady 는 같은 식이다 — 옮긴 설정이 둘 다에서 '안 붙음'", async () => {
  const line = app.split("\n").find((l) => l.startsWith("const syncReady"));
  const appReady = new Function(line + "; return syncReady;")();
  for (const c of [null, {}, { deviceKey: "k" }, { movedToDesigner: { deviceKey: "k" } }, { mode: "drive" }]) assert.equal(appReady(c), D.syncReady(c));
});

test("applyDesignerLink: 연결돼 있으면 옛 설정을 옮기고 area note 로 시작하며 이 기기의 규칙은 새 설정에 이어진다", async () => {
  const t = wire({ invoke: async (c, a) => { assert.equal(a.vault, "/vault"); return LINK(); }, conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), true);
  assert.equal(t.kv.m.get("sync/V:conf").deviceKey, undefined);
  assert.equal(t.kv.m.get("sync/V:conf").movedToDesigner.deviceKey, "옛-키");
  assert.equal(t.starts.length, 1);
  const s = t.starts[0];
  assert.equal(s.area, "note");
  assert.equal(s.conf.server, "http://127.0.0.1:9");
  assert.equal(s.conf.deviceKey, "새-기기-키");
  assert.deepEqual(s.conf.filter, { folders: ["x"], types: {} });
  assert.equal(s.conf.conflict, "copy");
  assert.equal(s.keys.encKey.extractable, false);
  assert.ok(!JSON.stringify([...t.kv.m]).includes("새-기기-키"), "접속 열쇠·기기 키는 IndexedDB 에 쓰지 않는다");
  assert.deepEqual(t.S.sync.designerLink, { server: "http://127.0.0.1:9", device_key: "새-기기-키" });
});

test("applyDesignerLink: 같은 접속으로 이미 돌면 다시 시작하지 않고 자동 여부만 맞춘다", async () => {
  const t = wire({ invoke: async () => LINK({ auto: false }), conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), true);
  assert.equal(await t.e.applyDesignerLink(), true);
  assert.equal(t.starts.length, 1);
  assert.equal(t.S.sync.auto, false);
});

test("applyDesignerLink: pad_skip 을 새 동기화에 넘기고, 같은 접속에서 패드 폴더·스위치가 바뀌면 건너뛸 자리만 바꾼다", async () => {
  let pad_skip = "패드";
  const t = wire({ invoke: async () => LINK({ pad_skip }), conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), true);
  assert.equal(t.starts[0].conf.padSkip, "패드");
  t.S.sync.padSkip = "패드"; // 가짜 startSync 는 클라이언트를 안 만든다 — 실제 클라이언트가 conf.padSkip 으로 갖는 값
  pad_skip = null; // 패드 스위치를 껐다
  assert.equal(await t.e.applyDesignerLink(), true);
  assert.equal(t.starts.length, 1, "다시 시작하지 않는다");
  assert.equal(t.S.sync.padSkip, null);
  pad_skip = "";
  await t.e.applyDesignerLink();
  assert.equal(t.S.sync.padSkip, "", "빈 글자(볼트 뿌리)는 null 이 아니다");
  assert.equal(D.designerConf(LINK(), null).padSkip, null, "접속 정보에 칸이 없으면(옛 껍데기) 없음");
});

test("applyDesignerLink: 껍데기가 못 답하면 옛 설정을 건드리지 않고 false(옛 길)", async () => {
  const t = wire({ invoke: async () => { throw new Error("시험 실행에서는 동기화를 쓰지 않아요."); }, conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), false);
  assert.deepEqual(t.kv.writes, []);
  assert.deepEqual(t.starts, []);
});

test("applyDesignerLink: 연결 안 함·스위치 끔·다른 볼트는 false 이고 옛 설정은 그대로, 돌던 디자이너 동기화는 멈춘다", async () => {
  for (const reason of ["not_connected", "area_off", "other_vault"]) {
    const t = wire({ invoke: async () => ({ linked: false, reason }), conf: OLD() });
    t.S.sync = { area: "note" };
    assert.equal(await t.e.applyDesignerLink(), false, reason);
    assert.equal(t.S.sync, null, reason + ": 디자이너 동기화 멈춤");
    assert.equal(t.S.designerReason, reason);
    assert.deepEqual(t.kv.writes, [], reason + ": 옛 설정을 쓰지 않는다");
    assert.equal(t.kv.m.get("sync/V:conf").deviceKey, "옛-키");
  }
});

test("applyDesignerLink: 브라우저 안 볼트는 껍데기에 묻지도 않는다", async () => {
  let asked = 0;
  const t = wire({ invoke: async () => { asked++; return LINK(); }, meta: { kind: "idb", id: "x" }, conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), false);
  assert.equal(asked, 0);
  assert.deepEqual(t.starts, []);
});


// ---- 결함 찾기 1회차(R0739 4c) 재현 시험 ----
import * as SYNC from "../../web/js/sync.js";

test("[1] 연결 정체(서버·기기 id·볼트 지문)가 바뀌면 이전 노트 디자이너 상태·기준본·첫 연결 승인을 버린다(같으면 이어 간다)", async () => {
  const { keys } = await setup();
  const link = (server, id) => ({ server, device_id: id });
  const idA = await D.connectionIdentity(link("http://s1", "d1"), keys);
  assert.notEqual(idA, await D.connectionIdentity(link("http://s2", "d1"), keys));
  assert.equal(idA, await D.connectionIdentity(link("http://s1", "d2"), keys), "같은 서버·같은 볼트에 [연결 끊기] 뒤 다시 연결(기기 id 만 새로)해도 정체는 같다 — 지운 것이 되살아나지 않게 상태를 이어 쓴다");
  const other = await C.createVaultHeader("다른 암호", FAST, undefined, C.DESIGNER_CHECK_TEXT);
  assert.notEqual(idA, await D.connectionIdentity(link("http://s1", "d1"), other.keys), "같은 서버 주소라도 볼트가 다르면 다른 정체");
  const kv = kvFake({ "sync/V:state-designer": { cursor: 9, files: { "b.md": { id: "a".repeat(64) } } }, ["sync/V:base-designer:" + "a".repeat(64)]: new Uint8Array([1]), "sync/V:state": { cursor: 3, files: {} }, ["sync/V:base:" + "a".repeat(64)]: new Uint8Array([2]) });
  kv.del = async (st, k) => { kv.m.delete(st + "/" + k); };
  assert.equal(await D.dropStaleDesignerState(kv, V, idA), true, "저장된 정체가 없으면(이어받은 상태의 출처를 모르면) 버린다");
  assert.equal(kv.m.has("sync/V:state-designer"), false);
  assert.equal(kv.m.has("sync/V:base-designer:" + "a".repeat(64)), false);
  assert.ok(kv.m.has("sync/V:state") && kv.m.has("sync/V:base:" + "a".repeat(64)), "옛 노트 동기화의 상태·기준본은 건드리지 않는다");
  kv.m.set("sync/V:state-designer", { cursor: 5, files: {} });
  assert.equal(await D.dropStaleDesignerState(kv, V, idA), false, "같은 정체면 이어 간다");
  assert.equal(kv.m.get("sync/V:state-designer").cursor, 5);
  const Vs = { key: V.key, syncGen: 4 };
  assert.equal(await D.dropStaleDesignerState(kv, Vs, idA + "x"), true);
  assert.equal(Vs.syncGen, 5, "버릴 때 세대를 올려 옛 클라이언트의 늦은 저장이 버린 상태를 되살리지 못하게 한다(dropSyncState 와 같게)");
  assert.equal(await D.dropStaleDesignerState(kv, Vs, idA + "x"), false);
  assert.equal(Vs.syncGen, 5, "버리지 않았으면 세대를 안 올린다");
  assert.equal(await D.dropStaleDesignerState(kv, V, idA + "x"), false);
  kv.m.set("sync/V:state-designer", { cursor: 5, files: {} });
  assert.equal(await D.dropStaleDesignerState(kv, V, idA + "y"), true);
  assert.equal(kv.m.has("sync/V:state-designer"), false);
});

const APP_START = srcFn(app, "startSync");
test("[1] app.js startSync: 정체가 바뀌면 SyncClient 에 이전 state 를 넘기지 않고 syncApproved 도 지운다", async () => {
  const kv = kvFake({ "sync/V:state-designer": { cursor: 9, files: { "b.md": { id: "a".repeat(64) } } } });
  kv.del = async (st, k) => { kv.m.delete(st + "/" + k); };
  const made = [];
  const Vs = { key: V.key, closed: false, syncApproved: new Set(["designer", "state"]), syncLog: [], vault: {} };
  const ctx = { S: { v: Vs }, SyncApi: class { constructor(s, k) { this.s = s; this.k = k; } }, SyncClient: class { constructor(o) { made.push(o); } },
    designerStateKey: D.designerStateKey, designerBaseKey: D.designerBaseKey, dropStaleDesignerState: D.dropStaleDesignerState,
    kvGet: kv.get, kvSet: kv.set, kvDel: kv.del, syncStateKey: (v) => v.key("state"), dialog() {}, h() {}, updateStatus() {}, clearInterval() {}, setInterval: () => 1, setTimeout() {}, syncNow() {} };
  const start = new Function("c", `with(new Proxy(c,{has:(t,k)=>typeof k==="string"&&(k in t||!(k in globalThis)),get:(t,k)=>{if(k===Symbol.unscopables)return undefined;if(k in t)return t[k];throw new Error("시험 환경에 없는 이름: "+String(k))}})){${APP_START};return startSync}`)(ctx);
  const conf = (identity) => ({ server: "http://s", deviceKey: "k", deviceName: "pc", auto: false, identity });
  await start(conf("id-1"), {}, null, "note");
  assert.equal(made[0].state, undefined, "저장된 정체가 없던 이어받은 상태는 버린다");
  assert.equal(Vs.syncApproved.has("designer"), false);
  assert.equal(Vs.syncApproved.has("state"), true, "옛 동기화 승인은 그대로");
  kv.m.set("sync/V:state-designer", { cursor: 4, files: {} }); Vs.syncApproved.add("designer");
  await start(conf("id-1"), {}, null, "note");
  assert.equal(made[1].state.cursor, 4, "같은 정체면 이어 간다");
  assert.equal(Vs.syncApproved.has("designer"), true);
  await start(conf("id-2"), {}, null, "note");
  assert.equal(made[2].state, undefined, "서버·볼트가 바뀌면 새로 시작");
  assert.equal(Vs.syncApproved.has("designer"), false);
});

/** 본문 있는 파일 하나를 서버에 직접 올린다(남의 클라이언트가 심은 항목 흉내) */
async function plant(api, keys, wire, body, idOverride) {
  const id = idOverride || await C.pathId(keys, wire), bytes = new TextEncoder().encode(body);
  const blob = await C.encryptFile(keys, id, bytes), meta = await C.encryptMeta(keys, id, { path: wire, mtime: 1_700_000_000_000, device: "x" });
  return (await api.call("PUT", "/api/file", { query: { id, base: 0 }, body: blob, headers: { "Content-Type": "application/octet-stream", "X-Meta": meta, "X-Hmac": await C.contentMac(keys, bytes) }, ok: [200, 409, 400] })).status;
}

const many = (n, dir = "") => Array.from({ length: n }, (_, i) => `${dir}${String(i).padStart(2, "0")}.md`);
async function massWorld(files) {
  const w = await setup();
  const A = w.client("note", "A");
  for (const f of files) await A.vault.writeText(f, "글 " + f);
  await A.c.sync();
  const live = () => [...w.server.files.values()].filter((e) => !e.deleted).length;
  return { ...w, A, live };
}
const tryRun = async (c) => { try { return { ok: true, r: await c.sync() }; } catch (e) { return { ok: false, e }; } };

test("[3] 노트 영역: 큰 볼트(20개 이상)에서 알던 파일의 절반 넘게 한꺼번에 사라지면 서버에서 지우지 않고 멈추고, 확인하면 한 번만 지운다", async () => {
  const { A, live } = await massWorld(many(30));
  assert.equal(live(), 30);
  for (const f of many(5)) await A.vault.remove(f);
  assert.equal((await tryRun(A.c)).ok, true, "30개 중 5개는 보통 지움");
  assert.equal(live(), 25);
  for (const f of many(30).slice(5, 20)) await A.vault.remove(f);
  const stop = await tryRun(A.c);
  assert.ok(!stop.ok && stop.e instanceof SYNC.MassDeleteError && stop.e.massDelete === true && /25개 중 15개가 한꺼번에 사라/.test(stop.e.message), String(stop.e?.message));
  assert.equal(live(), 25, "멈춘 동안 서버는 그대로");
  assert.equal((await tryRun(A.c)).ok, false, "확인 전에는 계속 멈춘다");
  A.c.confirmMassDelete();
  const r = await A.c.sync();
  assert.equal(r.deletedRemote.length, 15);
  assert.equal(live(), 10);
});

test("[3] 볼트 비움(30개 중 30개 사라짐, 새 경로 0)은 멈추고, 작은 볼트도 전부 사라지면 멈춘다", async () => {
  const big = await massWorld(many(30));
  for (const f of many(30)) await big.A.vault.remove(f);
  assert.ok((await tryRun(big.A.c)).e instanceof SYNC.MassDeleteError);
  assert.equal(big.live(), 30);
  const small = await massWorld(many(3));
  for (const f of many(3)) await small.A.vault.remove(f);
  assert.ok((await tryRun(small.A.c)).e instanceof SYNC.MassDeleteError, "작은 볼트라도 알던 것이 전부 사라지면 볼트가 비어 보이는 것");
  assert.equal(small.live(), 3);
});

test("[3] 정상 작업은 멈추지 않는다: 폴더 이름 바꾸기 6 중 4 · 옮기기 5 중 4 · 작은 볼트 2개 지우기 3 중 2 · 첨부 폴더 8 중 5 · 큰 볼트의 폴더 옮기기 30 중 24", async () => {
  const move = async (A, from, to) => { for (const p of from) { await A.vault.writeText(to(p), await A.vault.readText(p)); await A.vault.remove(p); } };
  let w = await massWorld(["프로젝트/a.md", "프로젝트/b.md", "프로젝트/c.md", "프로젝트/d.md", "x.md", "y.md"]);
  await move(w.A, ["프로젝트/a.md", "프로젝트/b.md", "프로젝트/c.md", "프로젝트/d.md"], (p) => p.replace("프로젝트/", "프로젝트-2026/"));
  let t = await tryRun(w.A.c);
  assert.ok(t.ok, "폴더 이름 바꾸기: " + t.e?.message);
  assert.equal(w.live(), 6, "서버에는 새 이름으로(옛 이름은 지움) 같은 개수");
  w = await massWorld(["a.md", "b.md", "c.md", "d.md", "keep/e.md"]);
  await move(w.A, ["a.md", "b.md", "c.md", "d.md"], (p) => "보관/" + p);
  t = await tryRun(w.A.c); assert.ok(t.ok, "옮기기: " + t.e?.message);
  w = await massWorld(["a.md", "b.md", "c.md"]);
  await w.A.vault.remove("a.md"); await w.A.vault.remove("b.md");
  t = await tryRun(w.A.c); assert.ok(t.ok, "작은 볼트 2개 지우기: " + t.e?.message);
  assert.equal(w.live(), 1);
  w = await massWorld(["회의/회의.md", "회의/첨부/1.png", "회의/첨부/2.png", "회의/첨부/3.png", "회의/첨부/4.png", "x.md", "y.md", "z.md"]);
  for (const p of ["회의/회의.md", "회의/첨부/1.png", "회의/첨부/2.png", "회의/첨부/3.png", "회의/첨부/4.png"]) await w.A.vault.remove(p);
  t = await tryRun(w.A.c); assert.ok(t.ok, "첨부 폴더 지우기: " + t.e?.message);
  w = await massWorld(many(30, "폴더/"));
  await move(w.A, many(30, "폴더/").slice(0, 24), (p) => p.replace("폴더/", "새 폴더/"));
  t = await tryRun(w.A.c); assert.ok(t.ok, "큰 볼트 폴더 옮기기 30 중 24: " + t.e?.message);
  assert.equal(w.live(), 30);
});

test("[3] 옛 노트 동기화(영역 없음)와 받기 전용은 이 멈춤을 쓰지 않는다 — 동작 그대로", async () => {
  const { client } = await setup();
  const O = client(null, "옛"); // 확인문이 달라 영역 없는 클라이언트는 이 서버(디자이너 볼트)를 못 연다 — 멈춤 판정은 열쇠 확인 전에 일어나지 않아야 하므로 아래는 별도 서버
  void O;
  const server = new FakeServer();
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", FAST);
  await server.api("첫").initVaultHeader(header);
  const vault = new MemoryVault();
  const c = new SyncClient({ vault, api: server.api("옛 기기"), keys, deviceName: "옛 기기" });
  for (const n of ["1", "2", "3", "4"]) await vault.writeText(n + ".md", n);
  await c.sync();
  for (const n of ["1", "2", "3"]) await vault.remove(n + ".md");
  const r = await c.sync();
  assert.equal(r.deletedRemote.length, 3, "옛 동기화는 그대로 지운다");
});

test("[4] 받기: 파일 id 가 선 위 경로의 pathId 가 아니면 건너뛰고, 경로에 NUL 이 있으면 그 항목만 건너뛰고 나머지는 이어서 받는다", async () => {
  const { server, keys, client } = await setup();
  const api = server.api("남");
  await plant(api, keys, "note/좋은 글.md", "좋은");
  await plant(api, keys, "note/가짜 id.md", "MIS", "ab".repeat(32));
  await plant(api, keys, "note/나쁜\0글.md", "NUL");
  await plant(api, keys, "note/뒤 글.md", "뒤");
  const B = client("note", "B");
  const r = await B.c.sync();
  assert.deepEqual((await files(B.vault)), ["뒤 글.md", "좋은 글.md"].sort(), "id 어긋남·NUL 경로는 안 써지고 나머지는 받는다");
  assert.equal(r.undecryptable.length, 2, "건너뛴 둘은 알린다");
});

test("[5] 첫 연결 확인은 note/ 앞머리 항목만 '원격 있음' 으로 센다", async () => {
  const { keys, client } = await setup();
  const hub = client("hub", "허브 대역");
  await hub.vault.writeText("data/todo/tasks/t1.json", "{}");
  await hub.c.sync();
  const N = client("note", "N");
  await N.vault.writeText("내 글.md", "내용");
  let asked = 0;
  assert.equal(await N.c.confirmConnection(async () => { asked++; return true; }), true);
  assert.equal(asked, 0, "허브 항목만 있는 서버는 묻지 않는다");
  const peer = client("note", "P");
  await peer.vault.writeText("상대 글.md", "x"); await peer.c.sync();
  const N2 = client("note", "N2");
  await N2.vault.writeText("내 글.md", "내용");
  assert.equal(await N2.c.confirmConnection(async () => { asked++; return true; }), true);
  assert.equal(asked, 1, "노트 항목이 있으면 묻는다");
  void keys;
});

test("[9] 같은 접속이라 일찍 돌아가는 길에서도 link.keys 를 비운다", async () => {
  const raw = crypto.getRandomValues(new Uint8Array(64));
  const link = { linked: true, area: "note", server: "http://127.0.0.1:9", device_id: "D", device_key: "k", device_name: "집", keys: C.b64encode(raw), auto: true };
  const t = wire({ invoke: async () => ({ ...link }), conf: OLD() });
  assert.equal(await t.e.applyDesignerLink(), true);
  const again = { ...link, keys: C.b64encode(raw) };
  const t2 = wire({ invoke: async () => again, conf: OLD() });
  await t2.e.applyDesignerLink();
  t2.S.sync.designerLink = { server: again.server, device_key: again.device_key }; // 이미 같은 접속으로 돈다
  again.keys = C.b64encode(raw);
  assert.equal(await t2.e.applyDesignerLink(), true);
  assert.equal(again.keys, "", "일찍 돌아가도 열쇠 글자는 접속 정보에 남지 않는다");
});

await run();
