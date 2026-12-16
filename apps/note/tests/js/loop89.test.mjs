// 학술팀 89회 지적 재현(loop89 A.md 1~3번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 가짜 Tauri 파일 시스템: Windows 처럼 대소문자 무시, rename 은 있는 파일을 덮는다(MoveFileEx REPLACE_EXISTING)
const m = new Map(), dirs = new Set();
const key = (p) => String(p).toLowerCase();
const tick = () => new Promise((r) => setTimeout(r, 0));
let gate = null; // 이 promise 가 풀릴 때까지 '.Note.md.' 임시의 디스크 내려 쓰기를 붙잡는다
globalThis.window = { __TAURI__: {
  fs: {
    stat: async (p) => { await tick(); if (m.has(key(p))) return { isFile: true, size: m.get(key(p)).length }; if (dirs.has(key(p))) return { isDirectory: true }; throw new Error("없음"); },
    exists: async (p) => m.has(key(p)) || dirs.has(key(p)),
    mkdir: async (p) => { dirs.add(key(p)); },
    writeFile: async (p, b) => { await tick(); m.set(key(p), b.slice()); },
    rename: async (a, b) => { await tick(); m.set(key(b), m.get(key(a))); m.delete(key(a)); },
    remove: async (p) => { m.delete(key(p)); },
  },
  core: { invoke: async (c, a) => { if (gate && a.path.startsWith(".Note.md.")) await gate; } },
} };
const { MemoryVault } = await import(web("vaultfs.js"));
const { TauriVault } = await import(web("vault-tauri.js"));
const dec = new TextDecoder();

test("1 메모리: 같은 이름 두 파일을 동시에 휴지통에 넣어도 둘 다 남는다", async () => {
  const v = new MemoryVault();
  await v.write("p/a.md", "A"); await v.write("q/a.md", "B");
  const r = await Promise.allSettled([v.trash("p/a.md"), v.trash("q/a.md")]);
  const ok = r.filter((x) => x.status === "fulfilled").map((x) => x.value);
  assert.equal(new Set(ok).size, ok.length, "같은 목적지를 두 번 돌려줌");
  const texts = [];
  for (const f of await v.list()) if (f.kind === "file") texts.push(await v.readText(f.path));
  assert.deepEqual(texts.sort(), ["A", "B"]);
});

test("1 메모리: 같은 목적지로 동시 이름 바꾸기는 하나만 성공", async () => {
  const v = new MemoryVault();
  await v.write("a.md", "A"); await v.write("b.md", "B");
  const r = await Promise.allSettled([v.rename("a.md", "c.md"), v.rename("b.md", "c.md")]);
  assert.equal(r.filter((x) => x.status === "fulfilled").length, 1);
  assert.equal((await v.list()).filter((f) => f.kind === "file").length, 2);
});

test("1 설치형: 같은 이름 두 파일을 동시에 휴지통에 넣어도 둘 다 남는다", async () => {
  m.clear(); dirs.clear();
  const v = new TauriVault({ path: "V" });
  m.set(key(v._abs("p/a.md")), new TextEncoder().encode("A"));
  m.set(key(v._abs("q/a.md")), new TextEncoder().encode("B"));
  const r = await Promise.allSettled([v.trash("p/a.md"), v.trash("q/a.md")]);
  const ok = r.filter((x) => x.status === "fulfilled").map((x) => x.value);
  assert.equal(new Set(ok).size, ok.length, "같은 목적지를 두 번 돌려줌");
  assert.deepEqual([...m.values()].map((b) => dec.decode(b)).sort(), ["A", "B"]);
});

test("1 설치형: 같은 목적지로 동시 이름 바꾸기는 하나만 성공", async () => {
  m.clear(); dirs.clear();
  const v = new TauriVault({ path: "V" });
  m.set(key(v._abs("a.md")), new Uint8Array([65]));
  m.set(key(v._abs("b.md")), new Uint8Array([66]));
  const r = await Promise.allSettled([v.rename("a.md", "c.md"), v.rename("b.md", "c.md")]);
  assert.equal(r.filter((x) => x.status === "fulfilled").length, 1);
  assert.equal(m.size, 2);
});

test("2 빈 목적지로 이름 바꾸기·빈 경로 쓰기는 거절하고 그대로 둔다", async () => {
  const v = new MemoryVault();
  await v.write("a/x.md", "X");
  for (const to of ["", "/", "."]) await assert.rejects(v.rename("a", to));
  await assert.rejects(v.rename("", "b"));
  await assert.rejects(v.write("", "Y"));
  await assert.rejects(v.write("/", "Y"));
  assert.equal(await v.readText("a/x.md"), "X");
  assert.deepEqual((await v.list()).map((f) => f.path).sort(), ["a", "a/x.md"]);
});

test("3 설치형 저장 큐: 대소문자만 다른 경로도 요청 순서대로(늦은 옛 저장이 새 저장을 덮지 않음)", async () => {
  m.clear(); dirs.clear();
  let release;
  gate = new Promise((r) => (release = r));
  const v = new TauriVault({ path: "V" });
  const old = v.writeText("Note.md", "OLD");
  const newer = v.writeText("note.md", "NEW");
  await Promise.race([newer, new Promise((r) => setTimeout(r, 50))]);
  release();
  await old; await newer;
  gate = null;
  assert.equal(dec.decode(m.get(key(v._abs("Note.md")))), "NEW");
});

await run();
