// 화면 없는 동기화 도구의 디스크 볼트(scripts/vault_disk.mjs): 어댑터 약속·임시 파일 뒤 바꿔치기·진짜 조각·볼트 밖 거절.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test, run } from "./harness.mjs";
import { DiskVault } from "../../scripts/vault_disk.mjs";

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "odyssey-disk-vault-"));
process.on("exit", () => fs.rmSync(tmp, { recursive: true, force: true }));
let n = 0;
const fresh = () => { const root = path.join(tmp, "v" + ++n); fs.mkdirSync(root); return { root, v: new DiskVault(root) }; };
const MB = 1024 * 1024;
const dec = new TextDecoder();
const rejects = (p, re = /볼트 밖|절대 경로|NUL|링크/) => assert.rejects(p, re);

test("쓰기·읽기·목록·상태: 하위 폴더는 알아서 만들고 수정 시각을 받는다", async () => {
  const { v } = fresh();
  await v.writeText("폴더/하위/한글 이름.md", "가나다", { mtime: 1_700_000_000_123 });
  assert.equal(await v.readText("폴더/하위/한글 이름.md"), "가나다");
  assert.deepEqual(await v.stat("폴더/하위/한글 이름.md"), { kind: "file", mtime: 1_700_000_000_123, size: 9 });
  assert.deepEqual(await v.stat("폴더"), { kind: "folder", mtime: 0, size: 0 });
  assert.equal(await v.stat("없음"), null);
  assert.equal(await v.exists("폴더/하위"), true);
  const l = (await v.list()).map((f) => `${f.kind}:${f.path}`).sort();
  assert.deepEqual(l, ["file:폴더/하위/한글 이름.md", "folder:폴더", "folder:폴더/하위"]);
  await v.writeText("폴더/하위/한글 이름.md", "고침");
  assert.equal(await v.readText("폴더/하위/한글 이름.md"), "고침");
});

test("폴더 위에 파일·파일 밑에 폴더는 거절, 이름 바꾸기·지우기·휴지통", async () => {
  const { v, root } = fresh();
  await v.writeText("폴더/가.md", "가");
  await v.writeText("파일.md", "x");
  await assert.rejects(() => v.writeText("폴더", "x"), /같은 이름의 폴더/);
  await assert.rejects(() => v.writeText("파일.md/밑.md", "x"), /같은 이름의 파일/);
  await assert.rejects(() => v.rename("폴더/가.md", "파일.md"), /이미 있는 이름/);
  await assert.rejects(() => v.rename("없음.md", "나.md"), /없는 경로/);
  await assert.rejects(() => v.rename("폴더", "폴더/안"), /자기 안/);
  await v.rename("폴더/가.md", "새 폴더/나.md");
  assert.equal(await v.readText("새 폴더/나.md"), "가");
  assert.equal(await v.exists("폴더/가.md"), false);
  assert.equal(await v.trash("새 폴더/나.md"), ".trash/나.md");
  await v.writeText("나.md", "둘");
  assert.equal(await v.trash("나.md"), ".trash/나 1.md");
  assert.equal(await v.readText(".trash/나.md"), "가");
  await v.remove("폴더");
  assert.equal(await v.exists("폴더"), false);
  await assert.rejects(() => v.remove(""), /볼트 자체/);
  assert.ok(fs.existsSync(root));
});

test("쓰기는 같은 폴더 임시 파일 뒤 바꿔치기: 도중에 실패하면 원본 그대로·임시 없음, before 가 false 면 바꾸지 않는다", async () => {
  const { v, root } = fresh();
  await v.writeText("노트.md", "원본");
  const boom = (async function* () { yield new Uint8Array([1, 2, 3]); throw new Error("끊김"); })();
  await assert.rejects(() => v.writeChunks("노트.md", boom), /끊김/);
  assert.equal(await v.readText("노트.md"), "원본");
  const r = await v.writeChunks("노트.md", (async function* () { yield new Uint8Array([9]); })(), { before: async () => false });
  assert.equal(r, false);
  assert.equal(await v.readText("노트.md"), "원본");
  assert.deepEqual(fs.readdirSync(root), ["노트.md"], "임시 파일이 남지 않음");
  assert.equal(await v.writeChunks("노트.md", (async function* () { yield enc("새 판"); })(), { before: async () => true, mtime: 5000 }), undefined);
  assert.deepEqual([await v.readText("노트.md"), (await v.stat("노트.md")).mtime], ["새 판", 5000]);
  await v.write("노트.md", new Uint8Array(0));
  assert.equal((await v.stat("노트.md")).size, 0);
});
const enc = (s) => new TextEncoder().encode(s);

test("임시 이름이 긴 한글 이름에서도 255바이트를 넘지 않는다, 목록에는 임시 파일이 안 보인다", async () => {
  const { v, root } = fresh();
  const name = "가".repeat(80) + ".md"; // 243바이트
  await v.writeText(name, "긴 이름");
  assert.equal(await v.readText(name), "긴 이름");
  fs.writeFileSync(path.join(root, ".숨김.11111111-2222-3333-4444-555555555555.odtmp"), "찌꺼기");
  assert.deepEqual((await v.list()).map((f) => f.path), [name]);
});

test("바뀐 파일은 원래 권한을 지킨다(600 이 644 로 풀리지 않음)", async () => {
  const { v, root } = fresh();
  await v.writeText("비밀.md", "a");
  fs.chmodSync(path.join(root, "비밀.md"), 0o600);
  await v.writeText("비밀.md", "b");
  assert.equal(fs.statSync(path.join(root, "비밀.md")).mode & 0o777, 0o600);
});

test("진짜 조각: writeChunks 는 받는 도중 이미 임시 파일에 쓰고 있고(모아 두지 않음), readRange 는 범위만 읽는다", async () => {
  const { v, root } = fresh();
  const size = 3 * 8 * MB + 5; // 20MiB 를 넘는다
  const piece = (i) => { const b = new Uint8Array(i === 3 ? 5 : 8 * MB); b.fill(i + 1); return b; };
  let seen = null;
  await v.writeChunks("큰/파일.bin", (async function* () {
    for (let i = 0; i < 4; i++) {
      if (i === 2) { // 앞 두 조각을 준 뒤: 임시 파일에 16MiB 가 이미 있고 대상은 아직 없다
        const dir = path.join(root, "큰");
        const tmpName = fs.readdirSync(dir).find((f) => f.endsWith(".odtmp"));
        seen = { tmp: fs.statSync(path.join(dir, tmpName)).size, target: fs.existsSync(path.join(dir, "파일.bin")) };
      }
      yield piece(i);
    }
  })());
  assert.deepEqual(seen, { tmp: 16 * MB, target: false });
  assert.equal((await v.stat("큰/파일.bin")).size, size);
  const mid = await v.readRange("큰/파일.bin", 8 * MB - 2, 8 * MB + 2);
  assert.deepEqual([...mid], [1, 1, 2, 2]);
  const tail = await v.readRange("큰/파일.bin", size - 10, size + 100);
  assert.equal(tail.length, 10);
  assert.equal(tail[9], 4);
});

test("볼트 밖 경로 거절: .. · 절대 경로 · NUL — 읽기·쓰기·상태·폴더·이름 바꾸기·지우기 모두, 밖에는 아무것도 안 생긴다", async () => {
  const { v, root } = fresh();
  const outside = path.join(tmp, "밖.txt");
  fs.writeFileSync(outside, "밖의 글");
  for (const bad of ["../밖.txt", "a/../../밖.txt", "/etc/passwd", "\\밖.txt", "a\0b.md"]) {
    await rejects(v.read(bad));
    await rejects(v.readRange(bad, 0, 1));
    await rejects(v.write(bad, "x"));
    await rejects(v.writeChunks(bad, (async function* () { yield enc("x"); })()));
    await rejects(v.stat(bad));
    await rejects(v.mkdir(bad));
    await rejects(v.remove(bad));
    await rejects(v.rename(bad, "안.md"));
    await v.writeText("안.md", "안");
    await rejects(v.rename("안.md", bad));
  }
  assert.equal(fs.readFileSync(outside, "utf8"), "밖의 글");
  assert.deepEqual(fs.readdirSync(tmp).filter((f) => !f.startsWith("v")), ["밖.txt"]);
  assert.deepEqual(fs.readdirSync(root).filter((f) => f !== "안.md"), []);
});

test("바깥을 가리키는 심볼릭 링크는 거치지 않는다(폴더 링크·파일 링크·끊긴 링크), 볼트 안 링크는 목록에서 뺀다", async () => {
  const { v, root } = fresh();
  const out = path.join(tmp, "밖 폴더" + n);
  fs.mkdirSync(out);
  fs.writeFileSync(path.join(out, "비밀.md"), "밖의 글");
  fs.symlinkSync(out, path.join(root, "폴더링크"));
  fs.symlinkSync(path.join(out, "비밀.md"), path.join(root, "파일링크.md"));
  fs.symlinkSync(path.join(tmp, "없는 곳"), path.join(root, "끊긴링크"));
  await rejects(v.read("폴더링크/비밀.md"));
  await rejects(v.write("폴더링크/새.md", "x"));
  await rejects(v.write("폴더링크/하위/새.md", "x"));
  await rejects(v.mkdir("폴더링크/하위"));
  await rejects(v.stat("폴더링크/비밀.md"));
  await rejects(v.remove("폴더링크/비밀.md"));
  await rejects(v.read("파일링크.md"));
  await rejects(v.readRange("파일링크.md", 0, 1));
  await rejects(v.rename("파일링크.md", "가져옴.md"));
  await rejects(v.write("끊긴링크/새.md", "x"));
  assert.deepEqual(fs.readdirSync(out), ["비밀.md"]);
  assert.equal(fs.readFileSync(path.join(out, "비밀.md"), "utf8"), "밖의 글");
  // 볼트 안 링크: 목록에는 없다(따라가지 않음)
  await v.writeText("실제/글.md", "안");
  fs.symlinkSync(path.join(root, "실제"), path.join(root, "안 링크"));
  fs.symlinkSync(path.join(root, "실제", "글.md"), path.join(root, "글 링크.md"));
  assert.deepEqual((await v.list()).map((f) => f.path).sort(), ["실제", "실제/글.md"]);
});

test("윈도 기기가 못 받는 이름과 대소문자만 다른 짝을 골라낸다", async () => {
  const { windowsUnsafe } = await import("../../scripts/agent_sync.mjs");
  assert.deepEqual(windowsUnsafe(["회의/14시 30분.md", "a/b.md", ".trash/x.md", "con치기.md"]), []);
  assert.deepEqual(windowsUnsafe(["14:30 회의.md", "끝점./a.md", "폴더/NUL.txt", "물음?.md", "끝 공백 "]), ["14:30 회의.md", "끝점./a.md", "폴더/NUL.txt", "물음?.md", "끝 공백 "]);
  assert.deepEqual(windowsUnsafe(["Note.md", "sub/x.md", "note.md"]), ["Note.md ↔ note.md"]);
  assert.deepEqual(windowsUnsafe([".trash/14:30.md", ".odyssey/local/14:30.log", "COM¹.md"]), ["COM¹.md"]);
});

test("기록에는 파일이 있는데 볼트 폴더가 비었으면 서버에 닿기 전에 멈춘다", async () => {
  const { syncOnce } = await import("../../scripts/agent_sync.mjs");
  const home = path.join(tmp, "home-empty"), vault = path.join(tmp, "vault-empty");
  fs.mkdirSync(home);
  fs.writeFileSync(path.join(home, "conf.json"), JSON.stringify({ server: "http://127.0.0.1:9", deviceKey: "k", deviceName: "시험", vault }));
  fs.writeFileSync(path.join(home, "key"), new Uint8Array(64));
  fs.writeFileSync(path.join(home, "state.json"), JSON.stringify({ cursor: 3, files: { "a.md": { id: "x", version: 1 } }, bigAware: true }));
  await assert.rejects(() => syncOnce({ home }), /비어 있어요/);
  await assert.rejects(() => syncOnce({ home, pullOnly: true }), /비어 있어요/);
});

await run();
