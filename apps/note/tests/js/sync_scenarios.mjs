// 두 가상 기기(메모리 볼트 A·B) 동기화 시나리오 — 통로만 바꿔 진짜 서버(e2e_sync.mjs)·가짜 서버(sync_scenarios.test.mjs) 둘 다 돌린다.
// makeApi("A"|"B") → SyncApi 꼴 통로(A·B 는 서로 다른 기기). 서버 전용 시험(등록 키 401 등)은 각 파일에 둔다.
import assert from "node:assert/strict";
import { test, web } from "./harness.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient, syncIgnored, SYNC_MAX_FILE } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

export const MARK = "PLAINTEXT-MARKER-가나다";

// makeVault(이름) 로 볼트 종류를 바꿔 끼운다(기본 메모리 볼트, 디스크 볼트는 disk_scenarios.test.mjs)
export function syncScenarios(makeApi, makeVault = (name) => new MemoryVault(name)) {
  const PASS = "두 기기 공통 암호 5678";
  const A = makeVault("A"), B = makeVault("B");
  let ca, cb;
  const when = new Date(2026, 9, 24, 13, 5);

  async function files(v) {
    const out = {};
    for (const f of await v.list()) if (f.kind === "file" && !syncIgnored(f.path)) out[f.path] = await v.readText(f.path);
    return out;
  }

  test("A: 볼트 암호 처음 정하기(서버에는 소금·검증 블록만)", async () => {
    const api = makeApi("A");
    assert.equal(await api.getVaultHeader(), null);
    const { header, keys } = await C.createVaultHeader(PASS);
    await api.initVaultHeader(header);
    await assert.rejects(() => api.initVaultHeader(header), (e) => e.status === 409);
    ca = new SyncClient({ vault: A, api, keys, deviceName: "A기기", now: () => when });
  });

  test("B: 틀린 암호는 거절, 맞는 암호로 열기", async () => {
    const api = makeApi("B");
    const header = await api.getVaultHeader();
    await assert.rejects(() => C.openVaultHeader("틀린 암호", header), C.WrongPasswordError);
    const keys = await C.openVaultHeader(PASS, header);
    cb = new SyncClient({ vault: B, api, keys, deviceName: "B기기", now: () => when });
  });

  test("A 에서 만든 노트가 B 로 간다(바뀐 것만)", async () => {
    await A.writeText("노트.md", "# 노트\n" + MARK + "\n[[폴더/둘]]");
    await A.writeText("폴더/둘.md", "둘째 " + MARK);
    await A.writeText(".odyssey/workspace.json", "{\"이 기기\":1}");
    const ra = await ca.sync();
    assert.deepEqual(ra.pushed.sort(), ["노트.md", "폴더/둘.md"]);
    const rb = await cb.sync();
    assert.deepEqual(rb.pulled.sort(), ["노트.md", "폴더/둘.md"]);
    assert.equal(await B.readText("노트.md"), await A.readText("노트.md"));
    assert.equal(await B.exists(".odyssey/workspace.json"), false, "기기 배치 파일은 동기화하지 않음");
    const again = await cb.sync();
    assert.equal(again.pulled.length + again.pushed.length, 0, "바뀐 게 없으면 주고받지 않음");
  });

  test("충돌: 기준본 없는 글은 늦은 수정 우선, 진 원격 판은 이력에 남긴다", async () => {
    await A.writeText("노트.md", "# 노트\nA 가 고침", { mtime: 200 });
    await B.writeText("노트.md", "# 노트\nB 가 고침", { mtime: 300 });
    await ca.sync();
    const rb = await cb.sync();
    assert.equal(rb.conflicts.length, 0);
    assert.equal(await B.readText("노트.md"), "# 노트\nB 가 고침");
    const h = await cb.history("노트.md");
    const old = await Promise.all(h.versions.filter((v) => !v.deleted).map((v) => cb.fetchVersion("노트.md", v.version).then((b) => new TextDecoder().decode(b))));
    assert.ok(old.includes("# 노트\nA 가 고침"));
    await ca.sync();
    assert.deepEqual(await files(A), await files(B), "두 기기가 같아짐");
  });

  test("새 파일 이름 충돌: 늦은 원격 판 우선, 진 로컬은 휴지통", async () => {
    await A.writeText("같은 이름.md", "A 판", { mtime: 300 });
    await B.writeText("같은 이름.md", "B 판", { mtime: 200 });
    await ca.sync();
    const rb = await cb.sync();
    assert.equal(rb.conflicts.length, 0);
    await ca.sync();
    const fa = await files(A);
    assert.equal(fa["같은 이름.md"], "A 판");
    assert.equal(await B.readText(".trash/같은 이름.md"), "B 판");
    assert.deepEqual(fa, await files(B));
  });

  test("20MB 넘는 파일은 읽지도 올리지도 않고, 커져도 서버 판을 지우지 않는다(큰 파일을 아는 통로가 서버에도 붙기 전까지 서버 통로는 건너뜀)", async () => {
    if (makeApi("A").bigFiles) return;
    await A.write("큰.pdf", new Uint8Array(SYNC_MAX_FILE + 1));
    await A.writeText("자랄.bin", "작음");
    const ra = await ca.sync();
    assert.deepEqual(ra.skipped, ["큰.pdf"]);
    assert.deepEqual(ra.pushed, ["자랄.bin"]);
    await A.write("자랄.bin", new Uint8Array(SYNC_MAX_FILE + 1));
    const r2 = await ca.sync();
    assert.equal(r2.deletedRemote.length + r2.pushed.length, 0);
    await cb.sync();
    assert.equal(await B.readText("자랄.bin"), "작음");
    assert.equal(await B.exists("큰.pdf"), false);
    await A.remove("큰.pdf"); await A.remove("자랄.bin"); await B.remove("자랄.bin");
    await ca.sync(); await cb.sync();
  });

  test("삭제 전파: A 에서 지우면 B 에서는 휴지통으로", async () => {
    await A.trash("폴더/둘.md");
    const ra = await ca.sync();
    assert.deepEqual(ra.deletedRemote, ["폴더/둘.md"]);
    const rb = await cb.sync();
    assert.deepEqual(rb.removed, ["폴더/둘.md"]);
    assert.equal(await B.exists("폴더/둘.md"), false);
    assert.equal(await B.exists(".trash/둘.md"), true, "B 에서도 지우지 않고 휴지통에 둔다");
  });

  test("지움 대 고침(고친 쪽이 먼저 올라감): 지우지 않고 고친 판을 살린다", async () => {
    await A.writeText("셋.md", "처음");
    await ca.sync(); await cb.sync();
    await B.writeText("셋.md", "B 가 고침");
    await cb.sync();
    await A.remove("셋.md");
    const ra = await ca.sync();
    assert.equal(ra.deletedRemote.length, 0);
    assert.equal(await A.readText("셋.md"), "B 가 고침");
  });

  test("지움 대 고침(지움이 먼저 올라감): 고친 판이 되살아난다", async () => {
    await A.writeText("넷.md", "처음");
    await ca.sync(); await cb.sync();
    await A.remove("넷.md");
    await ca.sync();
    await B.writeText("넷.md", "B 가 고침");
    await cb.sync();
    await ca.sync();
    assert.equal(await A.readText("넷.md"), "B 가 고침");
    assert.equal(await B.readText("넷.md"), "B 가 고침");
  });

  test("판 기록: 이전 판 목록과 되돌리기 자료", async () => {
    const h = await ca.history("노트.md");
    assert.ok(h.versions.length >= 2, "판 " + h.versions.length);
    const old = h.versions[h.versions.length - 1];
    const bytes = await ca.fetchVersion("노트.md", old.version);
    assert.ok(new TextDecoder().decode(bytes).includes(MARK));
  });

  test("다른 암호로 만든 키로는 받지 못하고 아무것도 덮지 않는다", async () => {
    const { keys } = await C.createVaultHeader("엉뚱한 암호");
    const V = makeVault("C");
    await V.writeText("노트.md", "지켜야 할 글");
    const cc = new SyncClient({ vault: V, api: makeApi("B"), keys, deviceName: "C" });
    // 동기화 전에 키를 볼트 머리로 확인해 멈춘다 — 아무것도 올리거나 덮지 않는다
    await assert.rejects(() => cc.sync(), C.WrongPasswordError);
    assert.equal(await V.readText("노트.md"), "지켜야 할 글");
    const r = await ca.sync();
    assert.equal(r.undecryptable.length, 0, "서버가 더럽혀지지 않음");
  });

  test("받는 중 강제 종료(상태 저장 전): 다시 켜서 맞추면 충돌 사본 없이 이어 받고, 그사이 지운 파일은 되살아나지 않는다", async () => {
    for (let i = 0; i < 6; i++) await A.writeText(`끊김/${i}.md`, "A 글 " + i);
    await ca.sync();
    // 앱이 꺼지면 finally 의 저장도 못 한다 — 꺼진 뒤 저장은 버리고, 다시 켠 클라이언트는 마지막으로 저장된 상태만 받는다
    let saved = structuredClone(cb.state), dead = false, writes = 0;
    const save = async (st) => { if (!dead) saved = structuredClone(st); };
    const killed = Object.create(B);
    killed.write = async (p, d, o) => { if (p.startsWith("끊김/") && ++writes > 4) { dead = true; throw new Error("강제 종료"); } return B.write(p, d, o); };
    const c1 = new SyncClient({ vault: killed, api: makeApi("B"), keys: cb.keys, deviceName: "B기기", now: () => when, state: structuredClone(saved), saveState: save });
    await assert.rejects(() => c1.sync(), /강제 종료/);
    assert.equal(await B.readText("끊김/0.md"), "A 글 0"); // 받은 것은 디스크에 있음
    await B.remove("끊김/0.md"); // 다시 켠 뒤 사용자가 지움
    cb = new SyncClient({ vault: B, api: makeApi("B"), keys: cb.keys, deviceName: "B기기", now: () => when, state: structuredClone(saved), saveState: save });
    const r = await cb.sync();
    assert.deepEqual(r.conflicts, []);
    assert.ok(!(await B.exists("끊김/0.md")), "지운 파일이 되살아남");
    assert.deepEqual(r.deletedRemote, ["끊김/0.md"]);
    for (let i = 1; i < 6; i++) assert.equal(await B.readText(`끊김/${i}.md`), "A 글 " + i);
    await ca.sync();
    assert.ok(!(await A.exists("끊김/0.md")));
  });

  test("기록을 잃은 파일이 서버 판과 같은 내용이면 충돌 사본 없이 기록만 되살린다", async () => {
    await A.writeText("잃은 기록.md", "같은 글"); await ca.sync(); await cb.sync();
    delete cb.state.files["잃은 기록.md"]; // 받아 쓰고 상태 저장 전에 꺼진 것과 같음
    const r = await cb.sync();
    assert.deepEqual(r.conflicts, []);
    assert.equal(cb.state.files["잃은 기록.md"].hmac, ca.state.files["잃은 기록.md"].hmac);
    assert.deepEqual((await B.list()).filter((f) => f.path.startsWith("잃은 기록")).map((f) => f.path), ["잃은 기록.md"]);
  });

  test("감시로 받은 바뀐 경로만 올릴 것을 확인하고, 폴더가 바뀌거나 전체 훑기 때가 되면 전체를 본다", async () => {
    let touched = new Set();
    const W = Object.create(B);
    W.takeTouched = () => { const t = touched; touched = new Set(); return t; };
    const c2 = new SyncClient({ vault: W, api: makeApi("B"), keys: cb.keys, deviceName: "B기기", now: () => when, state: cb.state });
    await c2.sync(); // 처음은 전체
    await A.writeText("감시/가.md", "가 원본"); await A.writeText("감시/나.md", "나 원본");
    await ca.sync();
    assert.deepEqual((await c2.sync()).pulled.sort(), ["감시/가.md", "감시/나.md"], "받기는 바뀐 경로와 상관없이");
    await B.writeText("감시/가.md", "가 B 가 고침"); await B.writeText("감시/나.md", "몰래");
    touched.add("감시/가.md");
    assert.deepEqual((await c2.sync()).pushed, ["감시/가.md"], "알린 경로만 올림");
    await B.remove("감시/가.md"); touched.add("감시/가.md");
    const rd = await c2.sync();
    assert.deepEqual([rd.deletedRemote, rd.pushed], [["감시/가.md"], []]);
    c2._fullAt = 0; // 10분 지남
    assert.deepEqual((await c2.sync()).pushed, ["감시/나.md"], "전체 훑기에서 놓친 것을 잡음");
    await B.writeText("감시/새/다.md", "새 폴더"); touched.add("감시/새");
    assert.deepEqual((await c2.sync()).pushed, ["감시/새/다.md"], "폴더가 바뀌면 전체");
    await ca.sync();
    assert.equal(await A.readText("감시/나.md"), "몰래"); // cb 는 같은 상태 객체를 쓰는 전체 훑기 클라이언트로 남긴다(뒤 시험은 감시 없이 쓴다)
  });

  return { A, B, clients: () => ({ ca, cb }), files };
}
