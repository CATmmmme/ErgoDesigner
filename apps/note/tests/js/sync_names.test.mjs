// 이름 재현(검토 A3·A4): Windows 대소문자만 바꾼 이름, 한글 NFC/NFD — 가짜 서버 두 기기, 합성 볼트만.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
const { MemoryVault, normPath } = await import(web("vaultfs.js"));
const { SyncClient, fileSyncMark } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

/** Windows(NTFS)처럼 대소문자를 가리지 않는 볼트: 같은 이름(대소문자 무시)이 있으면 그 파일을 쓰고, 이름은 처음 것 그대로 */
class FoldVault extends MemoryVault {
  _real(path) {
    const p = normPath(path), low = p.toLowerCase();
    if (this.files.has(p) || this.folders.has(p)) return p;
    for (const k of this.files.keys()) if (k.toLowerCase() === low) return k;
    for (const k of this.folders) if (k.toLowerCase() === low) return k;
    return p;
  }
  read(p) { return super.read(this._real(p)); }
  write(p, d, o) { return super.write(this._real(p), d, o); }
  stat(p) { return super.stat(this._real(p)); }
  remove(p) { return super.remove(this._real(p)); }
  /** 탐색기 이름 바꾸기처럼 대소문자만 바꾸기도 받는다 */
  async rename(a, b) {
    const ra = this._real(a);
    if (ra.toLowerCase() === normPath(b).toLowerCase()) { const f = this.files.get(ra); this.files.delete(ra); this.files.set(normPath(b), f); return; }
    return super.rename(ra, b);
  }
}

const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
async function pair(make = () => new MemoryVault()) {
  const server = new FakeServer();
  const a0 = server.api("A기기");
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", FAST);
  await a0.initVaultHeader(header);
  const A = make(), B = make();
  const ca = new SyncClient({ vault: A, api: a0, keys, deviceName: "A기기" });
  const cb = new SyncClient({ vault: B, api: server.api("B기기"), keys, deviceName: "B기기" });
  return { server, A, B, ca, cb };
}
const names = async (v) => (await v.list()).filter((f) => f.kind === "file" && !f.path.startsWith(".")).map((f) => f.path).sort();

test("A3 재현: Windows 에서 대소문자만 바꾼 이름(note.md → Note.md)이 어느 기기에서도 노트를 지우지 않는다", async () => {
  const { A, B, ca, cb } = await pair(() => new FoldVault());
  await A.writeText("note.md", "내용 그대로");
  await ca.sync(); await cb.sync();
  assert.deepEqual(await names(B), ["note.md"]);
  await A.rename("note.md", "Note.md");
  for (let i = 0; i < 3; i++) { await ca.sync(); await cb.sync(); }
  assert.equal((await names(A)).length, 1, "A: " + (await names(A)));
  assert.equal((await names(B)).length, 1, "B: " + (await names(B)));
  assert.equal(await A.readText((await names(A))[0]), "내용 그대로");
  assert.equal(await B.readText((await names(B))[0]), "내용 그대로");
});

const nfc = "폴더/한글 노트.md", nfd = nfc.normalize("NFD");
const form = (p) => p === nfc ? "NFC" : p === nfd ? "NFD" : p.includes("충돌") ? "사본" : p;
const quiet = (r) => r.pushed.length + r.pulled.length + r.removed.length + r.deletedRemote.length + r.conflicts.length === 0;

test("A4: NFD·NFC 같은 한글 이름은 한 id — 늦은 원격 우선·진 로컬 휴지통·자기 이름 유지", async () => {
  const { A, B, ca, cb } = await pair();
  assert.notEqual(nfc, nfd);
  assert.equal(await C.pathId(ca.keys, nfd), await C.pathId(ca.keys, nfc));
  await B.writeText(nfc, "B 판", { mtime: 300 });
  await cb.sync();
  await A.writeText(nfd, "A 판(맥에서 만든 이름)", { mtime: 200 });
  for (let i = 0; i < 2; i++) { await ca.sync(); await cb.sync(); }
  assert.deepEqual((await names(B)).map(form).sort(), ["NFC"]);
  assert.deepEqual((await names(A)).map(form).sort(), ["NFD"]);
  assert.equal(await B.readText(nfc), "B 판");
  assert.equal(await A.readText(nfd), "B 판");
  assert.equal(await A.readText(".trash/" + nfd.slice(nfd.lastIndexOf("/") + 1)), "A 판(맥에서 만든 이름)");
  // 맥에서 고치면 윈도의 NFC 이름으로 들어온다(새 NFD 파일이 생기지 않음), 다시 맞춰도 조용
  await A.writeText(nfd, "A 가 고침");
  await ca.sync(); await cb.sync();
  assert.equal(await B.readText(nfc), "A 가 고침");
  assert.deepEqual((await names(B)).map(form).sort(), ["NFC"]);
  assert.ok(quiet(await ca.sync()) && quiet(await cb.sync()));
});

test("A4 기존 id 호환: NFC 이름 id 는 옛 판과 같고, 옛 판에서 이미 둘로 갈린 id 는 지우지 않고 그대로 — 새 기기도 둘 다 받음", async () => {
  const { server, A, B, ca, cb } = await pair();
  await B.writeText(nfc, "B 판");
  await cb.sync();
  assert.equal(cb.state.files[nfc].id, await C.pathId(cb.keys, nfc), "NFC 이름은 NFC 그대로 잰 id(옛 판과 같음)");
  // 옛 판이 NFD 바이트로 잰 id 로 올린 맥 파일 — 다른 id 로 흉내
  await A.writeText(nfd, "A 판(옛 id)");
  const legacy = await C.pathId(ca.keys, "옛 판 NFD id:" + nfd);
  ca.state.files[nfd] = { id: legacy, version: 0, hmac: "옛", mtime: -1, size: -1 };
  for (let i = 0; i < 2; i++) { await ca.sync(); await cb.sync(); }
  for (const v of [A, B]) assert.deepEqual((await names(v)).map(form).sort(), ["NFC", "NFD"]);
  assert.equal(await B.readText(nfd), "A 판(옛 id)");
  assert.equal(await A.readText(nfc), "B 판");
  assert.ok(quiet(await ca.sync()) && quiet(await cb.sync()), "다시 맞춰도 오가지 않음");
  // 새 기기(빈 볼트·빈 기록)가 처음부터 다시 맞춰도 둘 다
  const D = new MemoryVault();
  const cd = new SyncClient({ vault: D, api: server.api("D기기"), keys: ca.keys, deviceName: "D기기" });
  await cd.sync();
  assert.deepEqual((await names(D)).map(form).sort(), ["NFC", "NFD"]);
  assert.equal(await D.readText(nfd), "A 판(옛 id)");
  assert.ok(quiet(await cd.sync()));
});

test("나무 동기화 표시: 맞음·올릴 것·충돌 사본·건너뜀(서버 통로 20MB)·대상 아님", () => {
  const f = { mtime: 5, size: 10 };
  assert.equal(fileSyncMark("a.md", f, { mtime: 5, size: 10 }, false), "ok");
  assert.equal(fileSyncMark("a.md", f, { mtime: 6, size: 10 }, false), "push");
  assert.equal(fileSyncMark("a.md", f, undefined, false), "push");
  assert.equal(fileSyncMark("폴더/a (충돌 B기기 2026-10-24 13-05).md", f, undefined, false), "conflict");
  assert.equal(fileSyncMark("a (충돌 B기기 2026-10-24 13-05 2).md", f, undefined, false), "conflict");
  assert.equal(fileSyncMark("a (충돌 메모).md", f, undefined, false), "push");
  const big = { mtime: 1, size: 21 * 1024 * 1024 };
  assert.equal(fileSyncMark("v.mp4", big, undefined, false), "skip");
  assert.equal(fileSyncMark("v.mp4", big, undefined, true), "push");
  assert.equal(fileSyncMark(".odyssey/local/x.json", f, undefined, false), null);
  assert.equal(fileSyncMark("a.md", undefined, undefined, false), null);
});

await run();
