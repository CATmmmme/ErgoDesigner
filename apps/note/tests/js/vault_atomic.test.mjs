// 설치형 본문 저장(R0468): 같은 폴더 임시 파일 → 바꿔치기. 가짜 plugin-fs 로 단계마다 끊기·잠금·디스크 부족·연속 저장을 넣고
// 대상 파일은 늘 옛 판 아니면 새 판인지(중간 상태 없음), 남은 임시·목록·동기화 제외를 본다. 실제 강제 종료는 bench 쪽(HANDOFF R0468).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const files = new Map(); // 절대 경로 → 바이트
const persisted = new Map(); // 전원 중단 모형: sync한 바이트만 남는다
const mtimes = new Map(); // 절대 경로 → 수정 시각(없으면 0 = 아주 옛날)
const inject = { writeFail: null, renameLocks: 0, crashAt: null, syncFail: null, log: [] };
const dead = () => { if (inject.dead) throw new Error("이미 꺼짐"); };
const crash = (at) => { if (inject.crashAt === at) { inject.dead = true; throw Object.assign(new Error("강제 종료(" + at + ")"), { crash: true }); } };
globalThis.window = {
  __TAURI__: {
    core: {
      invoke: async (cmd, a) => { dead();
        assert.equal(cmd, "plugin:note|vault_sync_file");
        if (inject.syncFail) throw new Error(inject.syncFail);
        inject.log.push(["sync", a.root + "\\" + a.path.replace(/\//g, "\\")]);
        const p = a.root + "\\" + a.path.replace(/\//g, "\\"); persisted.set(p, files.get(p).slice());
      },
    },
    fs: {
      stat: async (p) => { dead(); if (p === "D:\\v") return { isDirectory: true }; if (!files.has(p)) throw new Error("없음"); return { isDirectory: false, isFile: true, size: files.get(p).length, mtime: mtimes.get(p) || 0 }; },
      exists: async (p) => { dead(); return p === "D:\\v" || files.has(p); },
      readDir: async (d) => { dead(); const pre = d + "\\"; const out = [...files.keys()].filter((p) => p.startsWith(pre) && !p.slice(pre.length).includes("\\")).map((p) => ({ name: p.slice(pre.length), isFile: true }));
        if (!out.length) throw new Error("폴더 없음"); return out; },
      mkdir: async () => {},
      writeFile: async (p, b, o = {}) => { dead();
        if (o.createNew && files.has(p)) throw new Error("이미 있음");
        if (inject.writeFail) { files.set(p, b.slice(0, 3)); throw new Error(inject.writeFail); } // 반쯤 쓰다 실패
        crash("write");
        if (o.append) { const old = files.get(p) || new Uint8Array(); const all = new Uint8Array(old.length + b.length); all.set(old); all.set(b, old.length); files.set(p, all); }
        else files.set(p, b);
        inject.log.push(["write", p]); crash("afterWrite");
      },
      rename: async (a, b) => { dead();
        crash("rename");
        if (inject.renameLocks > 0) { inject.renameLocks--; throw new Error("다른 프로세스가 사용 중(os error 32)"); }
        files.set(b, files.get(a)); files.delete(a);
        if (persisted.has(a)) { persisted.set(b, persisted.get(a)); persisted.delete(a); }
        inject.log.push(["rename", a, b]); crash("afterRename");
      },
      remove: async (p) => { dead(); files.delete(p); },
      readFile: async (p) => { dead(); if (!files.has(p)) throw new Error("없음"); return files.get(p); },
      open: async (p) => { let at = 0; return {
        seek: async (n) => { at = n; }, close: async () => {},
        read: async (b) => { dead(); const data = files.get(p); if (!data) throw new Error("없음"); const part = data.subarray(at, at + b.length); b.set(part); at += part.length; return part.length; },
      }; },
    },
  },
};
const { TauriVault } = await import(web("vault-tauri.js"));
const { isTempName } = await import(web("vaultfs.js"));
const { syncIgnored } = await import(web("sync.js"));
const v = new TauriVault({ id: "t", path: "D:\\v" });
const T = "D:\\v\\폴더\\노트.md", OLD = "옛 판", NEW = "새 판";
const reset = () => { files.clear(); persisted.clear(); files.set(T, new TextEncoder().encode(OLD)); persisted.set(T, files.get(T)); Object.assign(inject, { dead: false, writeFail: null, renameLocks: 0, crashAt: null, syncFail: null, log: [] }); };
const target = () => new TextDecoder().decode(files.get(T));
const temps = () => [...files.keys()].filter((p) => p !== T);

test("저장: 같은 폴더 임시(.이름.UUID.odtmp)에 새로 만들기로 쓰고 바꿔치기, 남는 임시 없음", async () => {
  reset();
  await v.writeText("폴더/노트.md", NEW);
  assert.equal(target(), NEW);
  assert.deepEqual(temps(), []);
  const [[, tmp], [s, synced], [, a, b]] = inject.log;
  assert.match(tmp, /^D:\\v\\폴더\\\.노트\.md\.[0-9a-f-]{36}\.odtmp$/);
  assert.deepEqual([s, synced], ["sync", tmp]); // 바꿔치기 전에 디스크까지
  assert.deepEqual([a, b], [tmp, T]);
});

test("디스크 내려 쓰기 실패: 저장 실패로 — 원본 그대로, 임시 지움", async () => {
  reset(); inject.syncFail = "장치가 준비되지 않음(os error 21)";
  await assert.rejects(v.writeText("폴더/노트.md", NEW), /21/);
  assert.equal(target(), OLD);
  assert.deepEqual(temps(), []);
});

for (const at of ["write", "afterWrite", "rename", "afterRename"]) {
  test(`강제 종료(${at}): 대상은 옛 판 또는 새 판만`, async () => {
    reset(); inject.crashAt = at;
    await assert.rejects(v.writeText("폴더/노트.md", NEW));
    assert.equal(target(), at === "afterRename" ? NEW : OLD);
  });
}

test("잠금: 바꿔치기가 두 번 막혀도 다시 해서 저장", async () => {
  reset(); inject.renameLocks = 2;
  await v.writeText("폴더/노트.md", NEW);
  assert.equal(target(), NEW);
  assert.deepEqual(temps(), []);
});

test("잠금이 안 풀리면: 실패를 던지고 원본 그대로, 임시는 지움", async () => {
  reset(); inject.renameLocks = 99;
  await assert.rejects(v.writeText("폴더/노트.md", NEW), /os error 32/);
  assert.equal(target(), OLD);
  assert.deepEqual(temps(), []);
});

test("디스크 부족: 임시 쓰기 실패면 원본 그대로, 반쯤 쓴 임시는 지움", async () => {
  reset(); inject.writeFail = "디스크 공간 부족(os error 112)";
  await assert.rejects(v.writeText("폴더/노트.md", NEW), /112/);
  assert.equal(target(), OLD);
  assert.deepEqual(temps(), []);
});

test("연속 저장: 같은 파일은 차례대로 — 마지막 판이 남고 쓰기·바꿔치기가 엇갈리지 않음", async () => {
  reset();
  await Promise.all(["1", "2", "3"].map((s) => v.writeText("폴더/노트.md", s)));
  assert.equal(target(), "3");
  assert.deepEqual(inject.log.map((x) => x[0]), ["write", "sync", "rename", "write", "sync", "rename", "write", "sync", "rename"]);
});

test("앞 저장이 실패해도 다음 저장은 함", async () => {
  reset(); inject.renameLocks = 4; // 첫 저장의 시도 수(1 + 다시 3)만큼만 막힘
  const a = v.writeText("폴더/노트.md", "1").catch(() => "실패");
  const b = v.writeText("폴더/노트.md", "2");
  assert.equal(await a, "실패");
  await b;
  assert.equal(target(), "2");
});

test("볼트 열기: 하루 지난 큰 파일 받기 조각만 지움(받는 중일 수 있는 새 조각·다른 파일·.odtmp 는 둠)", async () => {
  reset();
  const L = "D:\\v\\.odyssey\\local\\", tmp = "D:\\v\\.노트.md.123e4567-e89b-12d3-a456-426614174000.odtmp";
  for (const n of ["part-old", "part-new", "base.json"]) files.set(L + n, new Uint8Array(1));
  files.set(tmp, new Uint8Array(1));
  mtimes.set(L + "part-new", Date.now());
  await v.open();
  assert.deepEqual([...files.keys()].sort(), [T, tmp, L + "base.json", L + "part-new"].sort());
});

test("남은 임시 정리: 대상과 바이트가 같은 .odtmp 만 지움(다른 내용·크기 같아도 다른 바이트는 둠, 긴 이름은 앞 80자)", async () => {
  reset(); files.clear();
  const enc = (s) => new TextEncoder().encode(s), u = (n) => `123e4567-e89b-12d3-a456-42661417400${n}`;
  const long = "가".repeat(90) + ".md";
  files.set("D:\\v\\가.md", enc("같음"));
  files.set(`D:\\v\\.가.md.${u(1)}.odtmp`, enc("같음"));
  files.set(`D:\\v\\.가.md.${u(2)}.odtmp`, enc("다름")); // 크기는 같고 바이트만 다름 — 최신 편집본일 수 있음
  files.set(`D:\\v\\.가.md.${u(3)}.odtmp`, enc("더 긴 새 편집"));
  files.set(`D:\\v\\.고아.md.${u(4)}.odtmp`, enc("같음")); // 대상 없음
  files.set("D:\\v\\" + long, enc("긴"));
  files.set(`D:\\v\\.${long.slice(0, 80)}.${u(5)}.odtmp`, enc("긴"));
  const v2 = new TauriVault({ id: "t2", path: "D:\\v" });
  const listed = (await v2.list()).map((f) => f.path).sort();
  assert.deepEqual(listed, [long, "가.md"].sort()); // 목록엔 임시가 안 보임
  await v2.dropSameTemps();
  assert.deepEqual([...files.keys()].filter((p) => p.endsWith(".odtmp")).map((p) => p.slice(-7, -6)).sort(), ["2", "3", "4"]);
});

test("임시 이름은 목록·동기화에서 빠짐(보통 점 파일은 그대로)", () => {
  const t = "폴더/.노트.md.123e4567-e89b-12d3-a456-426614174000.odtmp";
  assert.ok(isTempName(t) && syncIgnored(t));
  assert.ok(!isTempName("폴더/.노트.md") && !syncIgnored("폴더/.노트.md") && !isTempName("a.odtmp"));
});

test("복구는 원자 저장 경로 사용·옛 대상과 임시본 모두 휴지통, 다시 정리해도 휴지통 보존", async () => {
  reset();
  const vault = new TauriVault({ id: "recovery", path: "D:\\v" });
  vault._noFast = true;
  vault._listSlow = async () => [...files].map(([p, b]) => ({ path: p.slice(5).replace(/\\/g, "/"), kind: "file", size: b.length, mtime: mtimes.get(p) || 0 }));
  const p = "폴더/노트.md", tmp = "폴더/.노트.md.123e4567-e89b-12d3-a456-426614174000.odtmp";
  files.set(vault._abs(tmp), new TextEncoder().encode(NEW));
  const { inspectRecovery } = await import(web("recovery.js"));
  const [c] = await vault.recoveryCandidates();
  const result = await vault.recoverTemp(c, await inspectRecovery(vault, c));
  assert.equal(await vault.readText(p), NEW);
  assert.equal(await vault.readText(result.backup), OLD);
  assert.equal(await vault.readText(result.archived), NEW);
  assert.ok(inject.log.some((l) => l[0] === "sync"));
  await vault.dropSameTemps();
  assert.equal(await vault.readText(result.archived), NEW);
  assert.deepEqual(await vault.recoveryCandidates(), []);
});

test("복구 앞에 진행 중인 저장이 있으면 끝난 뒤 다시 검사해서 덮어쓰지 않음", async () => {
  reset();
  const vault = new TauriVault({ id: "recovery-queue", path: "D:\\v" });
  const tmp = "폴더/.노트.md.123e4567-e89b-12d3-a456-426614174000.odtmp";
  files.set(vault._abs(tmp), new TextEncoder().encode(NEW));
  const c = { tempPath: tmp, stem: "노트.md", targetPath: "폴더/노트.md" };
  const { inspectRecovery } = await import(web("recovery.js"));
  const snapshot = await inspectRecovery(vault, c);
  const writing = vault.writeText(c.targetPath, "진행 중 저장");
  await assert.rejects(vault.recoverTemp(c, snapshot), /바뀌었/);
  await writing;
  assert.equal(await vault.readText(c.targetPath), "진행 중 저장");
  assert.equal(await vault.readText(tmp), NEW);
});

for (const size of [0, 5 * 1024 * 1024]) test(`조각 저장 ${size}: 조각 → sync → rename, 전원 모형에서도 새 바이트`, async () => {
  reset(); const bytes = new Uint8Array(size).fill(73);
  await v.writeChunks("폴더/노트.md", (async function* () { for (let i = 0; i < size; i += 1024 * 1024) yield bytes.slice(i, i + 1024 * 1024); })());
  assert.deepEqual(files.get(T), bytes); assert.deepEqual(persisted.get(T), bytes);
  const log = inject.log.map((x) => x[0]); assert.deepEqual(log.slice(-2), ["sync", "rename"]); assert.ok(log.slice(0, -2).every((x) => x === "write"));
});
test("조각 저장 sync 실패면 기존 대상 보존, rename 없음", async () => {
  reset(); inject.syncFail = "내려쓰기 실패";
  await assert.rejects(v.writeChunks("폴더/노트.md", [new Uint8Array([1, 2])]), /내려쓰기/);
  assert.equal(target(), OLD); assert.ok(!inject.log.some((x) => x[0] === "rename"));
});
test("큰 충돌 사본 _copyBig도 sync 후 rename, sync 실패는 대상 보존", async () => {
  reset(); const { SyncClient } = await import(web("sync.js"));
  const c = new SyncClient({ vault: v });
  const bytes = new Uint8Array(5 * 1024 * 1024).fill(19); files.set("D:\\v\\big", bytes);
  await c._copyBig("big", "copy", bytes.length);
  assert.deepEqual(persisted.get("D:\\v\\copy"), bytes);
  inject.syncFail = "내려쓰기 실패";
  await assert.rejects(c._copyBig("big", "폴더/노트.md", bytes.length), /내려쓰기/); assert.equal(target(), OLD);
});
test("볼트 경로 잇기: 윈도 볼트는 \\, 리눅스 볼트는 /", () => {
  assert.equal(v._abs("폴더/노트.md"), T);
  assert.equal(new TauriVault({ id: "u", path: "\\\\서버\\공유\\" })._abs("가/나.md"), "\\\\서버\\공유\\가\\나.md");
  assert.equal(new TauriVault({ id: "l", path: "/home/u/v/" })._abs("폴더/노트.md"), "/home/u/v/폴더/노트.md");
  assert.equal(new TauriVault({ id: "l2", path: "/home/u/v" })._abs(""), "/home/u/v");
});
await run();
