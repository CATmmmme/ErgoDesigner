// 학술팀 64회 지적 재현(loop64 A.md 1~7번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// IdbVault 의 db 를 메모리 Map 으로 흉내 낸다(완료 이벤트는 다음 마이크로태스크)
const fakeDb = (d) => ({
  transaction() {
    const t = { objectStore: () => ({ put: (x, k) => d.set(k, x), delete: (k) => d.delete(k) }) };
    queueMicrotask(() => t.oncomplete());
    return t;
  },
});

// ---------- 1. 파일을 부모 폴더로 쓰는 경로는 거절(메모리·DB 둘 다) ----------
test("1: 파일 a 가 있으면 a/b 쓰기·a/c 폴더·a/d 로 옮기기를 거절하고 a 를 지킨다", async () => {
  const { IdbVault } = await import(web("storage.js"));
  const { MemoryVault } = await import(web("vaultfs.js"));
  const d = new Map(), v = new IdbVault("x", "x");
  v.db = fakeDb(d);
  await v.writeText("a", "OLD");
  await v.writeText("z", "Z");
  await assert.rejects(v.writeText("a/b", "NEW"));
  await assert.rejects(v.mkdir("a/c"));
  await assert.rejects(v.mkdir("a"));
  await assert.rejects(v.rename("z", "a/d"));
  assert.equal(d.get("a").kind, "file");
  assert.equal(await v.readText("a"), "OLD");
  assert.equal(d.has("a/b"), false);
  assert.equal(await v.exists("z"), true, "옮기기 실패 뒤 원본 그대로");
  const m = new MemoryVault();
  await m.writeText("a", "OLD");
  await assert.rejects(m.writeText("a/b/c", "NEW"));
  assert.equal(m.folders.has("a"), false, "메모리에 반쯤 만든 폴더가 남지 않는다");
  assert.equal(await m.readText("a"), "OLD");
});

// ---------- 2. Setext 제목 블록은 밑줄에서 끝난다 ----------
test("2: Setext 제목을 지워도 뒤 본문은 남는다", async () => {
  const { deleteBlock, parseBlocks } = await import(web("blocks/model.js"));
  assert.equal(deleteBlock("Title\n=====\nKEEP\n\n# NEXT", 0).text, "KEEP\n\n# NEXT");
  assert.equal(deleteBlock("Title\n---\nKEEP", 0).text, "KEEP", "- 밑줄도");
  assert.deepEqual(parseBlocks("a\nb\n===\nc").blocks.map((b) => [b.start, b.end]), [[0, 2], [3, 3]], "여러 줄 제목");
});

// ---------- 3. 띄어 쓴 구분선은 목록보다 먼저 ----------
test("3: - - -·* * * 는 구분선이고 뒤 문단을 묶지 않는다", async () => {
  const { deleteBlock, parseBlocks } = await import(web("blocks/model.js"));
  for (const hr of ["- - -", "* * *"]) {
    const s = hr + "\nKEEP\n\n# NEXT";
    assert.equal(parseBlocks(s).blocks[0].kind, "hr", hr);
    assert.equal(deleteBlock(s, 0).text, "KEEP\n\n# NEXT", hr);
  }
  assert.equal(parseBlocks("- a").blocks[0].kind, "list", "보통 목록은 그대로");
});

// ---------- 4. 허용 목록은 자체 키만 ----------
test("4: constructor 같은 상속 이름 속성은 조용히 뺀다", async () => {
  const { serializeDiagramSvg } = await import(web("blocks/diagram-export.js"));
  assert.equal(serializeDiagramSvg({ tagName: "rect", attrs: { constructor: "x", toString: "y" } }), "<rect></rect>");
});

// ---------- 5. 이모지 되풀이 입력도 다음 줄로 돈다 ----------
test("5: 같은 이모지를 두 번 치면 다음 항목", async () => {
  const { typeAhead } = await import(web("pages/select.js"));
  assert.equal(typeAhead(["a", "b"], () => "😀note", "a", "😀😀"), "b");
  assert.equal(typeAhead(["a", "b"], () => "😀note", "a", "😀"), "b");
  assert.equal(typeAhead(["a", "b"], (p) => p + "x", "a", "bb"), "b", "보통 글자 그대로");
});

// ---------- 6. 0~999년도 네 자리 ----------
test("6: 99년은 0099-01-01", async () => {
  const { ymd } = await import(web("datefmt.js"));
  const d = new Date(2000, 0, 1);
  d.setFullYear(99);
  assert.equal(ymd(d), "0099-01-01");
  d.setFullYear(5);
  assert.equal(ymd(d, "/"), "0005/01/01");
  assert.equal(ymd(new Date(2026, 9, 30)), "2026-10-30");
});

// ---------- 7. topLevel 은 조상만 본다(결과 같음 + 2만 개 1 s 안) ----------
test("7: topLevel 결과는 같고 2만 개도 빠르다", async () => {
  const { topLevel } = await import(web("pages/select.js"));
  const isF = (p) => !p.includes(".");
  assert.deepEqual(topLevel(["가.md", "가/나.md", "가/나/다.md", "폴더", "폴더/x.png", "폴더x/y.md", "기타.png", "기타/z.md"], isF),
    ["가.md", "폴더", "폴더x/y.md", "기타.png", "기타/z.md"]);
  const a = Array.from({ length: 20000 }, (_, i) => "note" + i + ".md");
  const t = performance.now();
  assert.equal(topLevel(a).length, 20000);
  const ms = performance.now() - t;
  assert.ok(ms < 1000, `2만 개 ${ms.toFixed(0)} ms`);
});

await run();
