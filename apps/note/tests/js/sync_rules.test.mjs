// 기기별 동기화 규칙: 합성 볼트 두 개와 가짜 서버만 쓴다.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
import { MemBase } from "./merge_scenarios.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient, syncExcluded, autoSyncEnabled } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };

async function pair() {
  const server = new FakeServer();
  const api = (name) => server.api(name);
  const { header, keys } = await C.createVaultHeader("규칙 시험 암호", FAST);
  await api("A").initVaultHeader(header);
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const client = (vault) => new SyncClient({ vault, api: api(vault.name), keys, deviceName: vault.name, baseStore: new MemBase() });
  return { A, B, ca: client(A), cb: client(B), server };
}

test("golden 선택: 기본 전부 켬, 노트·구성은 종류 제외 밖", () => {
  for (const p of ["a.png", "a.mp3", "a.mov", "a.pdf", "a.zip", "a.md", "a.canvas", "a.txt", "a.json", ".odyssey/a.bin"]) {
    assert.equal(syncExcluded(p), false);
    if (/\.(md|canvas|txt|json)$/.test(p) || p.startsWith(".odyssey/"))
      assert.equal(syncExcluded(p, { types: { other: false } }), false);
  }
  assert.equal(syncExcluded("가/나.md", { folders: ["가/"] }), true);
  assert.equal(syncExcluded("가나/나.md", { folders: ["가"] }), false);
});

for (const [label, path, filter] of [["종류", "그림.png", { types: { image: false } }], ["폴더", "제외/노트.md", { folders: ["제외"] }]]) {
  test(`regression 선택 ${label}: 올림·받음·원격 삭제 금지, 기록 유지, 재개 시 원격 변경`, async () => {
    const { A, B, ca, cb } = await pair();
    cb.filter = filter;
    await B.writeText(path, "기기 파일", { mtime: 100 });
    assert.deepEqual((await cb.sync()).pushed, []);
    await A.writeText(path, "원격 처음", { mtime: 200 });
    await ca.sync(); await cb.sync();
    assert.equal(await B.readText(path), "기기 파일");
    // 로컬 내용을 같게 한 뒤 켜서 기존 동기화 기록을 만든다.
    await B.writeText(path, "원격 처음", { mtime: 200 });
    cb.filter = null; await cb.sync();
    cb.filter = filter; await B.trash(path);
    assert.deepEqual((await cb.sync()).deletedRemote, []);
    assert.ok(cb.state.files[path]); // 기록은 제외를 풀 때까지 둔다(풀 때 로컬에 없으면 그때 잊고 다시 받음)
    assert.equal(await A.readText(path), "원격 처음");
    await A.writeText(path, "그사이 원격 변경", { mtime: 300 });
    await ca.sync(); await cb.sync();
    assert.equal(await B.exists(path), false);
    cb.filter = null;
    // 제외하는 동안 로컬 지움을 원격 삭제로 보내지 않게, 기존 로컬 파일은 그대로인 경우를 재현한다.
    await B.writeText(path, "원격 처음", { mtime: 200 });
    const r = await cb.sync();
    assert.ok(r.pulled.includes(path));
    assert.equal(await B.readText(path), "그사이 원격 변경");
  });
}

test("edge 일시 중지: 저장 예약·주기·시작 자동 동기화는 꺼지고 수동은 유지", async () => {
  assert.equal(autoSyncEnabled({ auto: false }), false);
  assert.equal(autoSyncEnabled({}), true);
  assert.equal(autoSyncEnabled(null), false);
  const app = await readFile(new URL("../../web/js/app.js", import.meta.url), "utf8");
  assert.match(app, /scheduleAutoSync = debounce\(\(\) => \{ if \(autoSyncEnabled\(S.sync\)\) syncNow\(true\)/);
  assert.ok(app.includes("if (quiet && S.sync.auto === false) return;"));
  assert.match(app, /click: \(\) => syncNow\(\)/);
});

{
  for (const [name, mineTime, remoteTime] of [["원격 승리", 200, 300], ["로컬 승리", 300, 200], ["동률", 200, 200]]) {
    test(`golden 그림 충돌 ${name}: 늦은 수정·진 로컬 휴지통·진 원격 이력`, async () => {
      const { A, B, ca, cb } = await pair(), p = "그림.png";
      await A.writeText(p, "기준", { mtime: 100 }); await ca.sync(); await cb.sync();
      await A.writeText(p, "원격", { mtime: remoteTime });
      await B.writeText(p, "내 판", { mtime: mineTime }); await ca.sync();
      const r = await cb.sync();
      if (mineTime === remoteTime) {
        assert.equal(r.conflicts.length, 1);
        assert.equal(await B.readText(r.conflicts[0].savedAs), "내 판");
        assert.equal(await B.readText(p), "원격");
      } else {
        assert.equal(r.conflicts.length, 0);
        assert.equal(await B.readText(p), mineTime > remoteTime ? "내 판" : "원격");
        if (mineTime < remoteTime) assert.equal(await B.readText(".trash/그림.png"), "내 판");
        const hist = await cb.history(p);
        const old = await Promise.all(hist.versions.map((v) => cb.fetchVersion(p, v.version).then((b) => new TextDecoder().decode(b))));
        assert.ok(old.includes("원격"));
      }
      await ca.sync(); assert.equal(await A.readText(p), await B.readText(p));
    });
  }
}

test("golden merge 겹친 글 두 줄·json 같은 키 로컬 값·canvas 노드 병합", async () => {
  const { A, B, ca, cb } = await pair();
  for (const [p, base, theirs, mine, want] of [
    ["노트.md", "시작\n중간\n끝\n", "시작\n원격\n끝\n", "시작\n로컬\n끝\n", "시작\n로컬\n원격\n끝\n"],
    ["설정.json", '{"x":0,"a":0}', '{"x":1,"a":1}', '{"x":2,"a":0}', '{"x":2,"a":1}'],
    ["판.canvas", '{"nodes":[{"id":"n","x":0,"y":0}]}', '{"nodes":[{"id":"n","x":1,"y":1}]}', '{"nodes":[{"id":"n","x":2,"y":0}]}', '{"nodes":[{"id":"n","x":2,"y":1}]}'],
  ]) {
    await A.writeText(p, base, { mtime: 100 }); await ca.sync(); await cb.sync();
    await A.writeText(p, theirs, { mtime: 200 }); await B.writeText(p, mine, { mtime: 300 }); await ca.sync();
    const r = await cb.sync();
    assert.deepEqual(r.merged, [p]); assert.equal(r.conflicts.length, 0); assert.equal(await B.readText(p), want);
  }
});

test("regression copy: 떨어진 글 수정도 충돌 사본", async () => {
  const { A, B, ca, cb } = await pair(); cb.conflict = "copy";
  const p = "글.md";
  await A.writeText(p, "하나\n\n둘\n", { mtime: 100 }); await ca.sync(); await cb.sync();
  await A.writeText(p, "원격\n\n둘\n", { mtime: 200 }); await B.writeText(p, "하나\n\n로컬\n", { mtime: 300 }); await ca.sync();
  const r = await cb.sync();
  assert.equal(r.merged.length, 0); assert.equal(r.conflicts.length, 1);
  assert.equal(await B.readText(r.conflicts[0].savedAs), "하나\n\n로컬\n"); assert.equal(await B.readText(p), "원격\n\n둘\n");
});

test("edge 기준본 없는 글·1MiB 넘는 글: 수정 시각으로 판단", async () => {
  for (const large of [false, true]) {
    const { A, B, ca, cb } = await pair();
    const p = "글.md", pad = large ? "가".repeat(400000) : "";
    await A.writeText(p, "기준" + pad, { mtime: 100 }); await ca.sync(); await cb.sync();
    cb.baseStore.clear();
    await A.writeText(p, "원격" + pad, { mtime: 300 }); await B.writeText(p, "로컬" + pad, { mtime: 200 }); await ca.sync();
    const r = await cb.sync(); assert.equal(r.conflicts.length + r.merged.length, 0);
    assert.equal(await B.readText(p), "원격" + pad); assert.equal(await B.readText(".trash/글.md"), "로컬" + pad);
  }
});

test("regression 최신 판 받기 중 로컬 추가 편집: 휴지통 이동·덮기 없이 미룸", async () => {
  const { A, B, ca, cb } = await pair(); const p = "그림.png";
  await A.writeText(p, "기준", { mtime: 100 }); await ca.sync(); await cb.sync();
  await A.writeText(p, "원격", { mtime: 300 }); await B.writeText(p, "로컬", { mtime: 200 }); await ca.sync();
  const call = cb.api.call.bind(cb.api);
  cb.api.call = async (m, u, o) => { const r = await call(m, u, o); if (m === "GET" && u === "/api/file") await B.writeText(p, "추가 편집", { mtime: 400 }); return r; };
  const r = await cb.sync(); assert.ok(r.deferred.includes(p)); assert.equal(await B.readText(p), "추가 편집"); assert.equal(await B.exists(".trash/그림.png"), false);
});

test("edge 시각 없음은 사본·받기 전용은 설정과 무관하게 사본", async () => {
  const { A, B, ca, cb } = await pair(); const p = "글.md";
  await A.writeText(p, "원격", { mtime: 300 }); await ca.sync();
  await B.writeText(p, "로컬", { mtime: 200 });
  const r = await cb.sync({ pullOnly: true });
  assert.equal(r.conflicts.length, 1); assert.equal(await B.readText(r.conflicts[0].savedAs), "로컬");
  assert.equal(await B.readText(p), "원격");
  const entry = { id: await C.pathId(cb.keys, p), meta: await C.encryptMeta(cb.keys, await C.pathId(cb.keys, p), { path: p }) };
  assert.equal(await cb._resolveConflict(p, null, new Uint8Array([1]), { mtime: 200 }, entry, {}, new Map()), false);
});

for (const [label, filter] of [["폴더", { folders: ["제외"] }], ["종류", { types: { image: false } }]]) {
  test(`regression F1 ${label}: 제외 중 로컬 삭제 후 해제하면 원격 삭제 없이 다시 받음`, async () => {
    const { A, B, ca, cb } = await pair(), p = "제외/그림.png";
    await A.writeText(p, "그림", { mtime: 100 }); await ca.sync(); await cb.sync();
    cb.filter = filter; await cb.sync();
    await B.trash(p);
    assert.deepEqual((await cb.sync()).deletedRemote, []);
    cb.filter = null;
    const r = await cb.sync();
    assert.deepEqual(r.deletedRemote, []);
    assert.deepEqual(r.pulled, [p]);
    await ca.sync();
    assert.equal(await A.readText(p), "그림"); assert.equal(await B.readText(p), "그림");
  });
}

test("regression F1 제외 중 원격만 바뀐 json: 해제하면 병합·충돌 없이 원격 판을 받음", async () => {
  const { A, B, ca, cb } = await pair(), p = "제외/판.json";
  await A.writeText(p, '{"a":0,"b":0}', { mtime: 100 }); await ca.sync(); await cb.sync();
  cb.filter = { folders: ["제외"] }; await cb.sync();
  await A.writeText(p, '{"a":0,"b":1}', { mtime: 200 }); await ca.sync(); await cb.sync();
  assert.equal(await B.readText(p), '{"a":0,"b":0}');
  cb.filter = null;
  const r = await cb.sync();
  assert.deepEqual(r.merged, []); assert.deepEqual(r.conflicts, []); assert.deepEqual(r.pulled, [p]);
  assert.equal(await B.readText(p), '{"a":0,"b":1}');
  assert.deepEqual((await ca.sync()).pulled, []);
});

for (const p of ["설정.json", "판.canvas"]) {
  test(`regression F5 ${p}: 기준본 없는 깨진 JSON은 글 이어 붙이기 대신 수정 시각 판단`, async () => {
    const { A, B, ca, cb } = await pair();
    await A.writeText(p, '{"a":0}', { mtime: 100 }); await ca.sync(); await cb.sync();
    cb.baseStore.clear();
    await A.writeText(p, '{"원격":', { mtime: 300 }); await B.writeText(p, '{"로컬":', { mtime: 200 }); await ca.sync();
    const r = await cb.sync();
    assert.deepEqual(r.merged, []); assert.deepEqual(r.conflicts, []);
    assert.equal(await B.readText(p), '{"원격":');
    assert.equal(await B.readText(".trash/" + p), '{"로컬":');
    await ca.sync(); assert.equal(await A.readText(p), '{"원격":');
  });
}

test("R0688 첫 동기화부터 적용: 끈 종류는 처음 받기에서 받지 않고, 서버·다른 기기 사본은 그대로", async () => {
  const { A, B, ca, cb } = await pair();
  await A.writeText("노트.md", "본문"); await A.write("그림.png", new Uint8Array([1, 2, 3])); await A.write("영상.mp4", new Uint8Array([4, 5, 6]));
  await ca.sync();
  cb.filter = { folders: [], types: { video: false } }; // 폰 판 암호 단계에서 영상만 끈 모양(conf.filter)
  const r = await cb.sync();
  assert.ok(await B.exists("노트.md")); assert.ok(await B.exists("그림.png"));
  assert.ok(!(await B.exists("영상.mp4")), "끈 종류를 받음");
  assert.ok(!r.removed.length && !r.deletedRemote.length);
  await cb.sync(); // 두 번째 맞추기에서도 서버 사본을 지우지 않는다
  const C2 = new MemoryVault("C"); const cc = new SyncClient({ vault: C2, api: cb.api, keys: cb.keys, deviceName: "C", baseStore: new MemBase() });
  await cc.sync(); assert.ok(await C2.exists("영상.mp4"), "서버에서 영상이 사라짐");
});

await run();
