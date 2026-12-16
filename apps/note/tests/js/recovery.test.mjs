import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { collectRecovery, inspectRecovery, restoreRecovery, discardRecovery } = await import(web("recovery.js"));
const temp = (path, n = 0) => {
  const slash = path.lastIndexOf("/");
  return path.slice(0, slash + 1) + "." + path.slice(slash + 1).slice(0, 80) + `.123e4567-e89b-12d3-a456-42661417400${n}.odtmp`;
};
async function fixture(path = "노트.md", text = "새 판") {
  const v = new MemoryVault();
  await v.writeText(path, "옛 판"); await v.writeText(temp(path), text);
  return v;
}
test("같은 크기·바이트는 후보 아님, 스캔은 임시를 지우지 않음", async () => {
  const v = await fixture("노트.md", "옛 판");
  assert.deepEqual(await collectRecovery(v), []); assert.ok(await v.exists(temp("노트.md")));
});
test("크기가 같아도 다른 바이트는 후보", async () => {
  const v = await fixture(); const [c] = await collectRecovery(v);
  assert.equal(c.targetPath, "노트.md"); assert.equal(c.size, 7);
});
test("첫 저장 중 끊겨 대상이 없어도 후보·새 파일 복구", async () => {
  const v = new MemoryVault(); await v.writeText(temp("새.md"), "첫 글");
  const [c] = await collectRecovery(v); const result = await restoreRecovery(v, c, await inspectRecovery(v, c));
  assert.equal(await v.readText("새.md"), "첫 글"); assert.equal(result.backup, null);
});
test("복구하면 옛 대상과 사용한 임시본 모두 휴지통에, 후보 재등장 없음", async () => {
  const v = await fixture(); const [c] = await collectRecovery(v);
  const r = await restoreRecovery(v, c, await inspectRecovery(v, c));
  assert.equal(await v.readText("노트.md"), "새 판");
  assert.equal(await v.readText(r.backup), "옛 판"); assert.equal(await v.readText(r.archived), "새 판");
  assert.equal(await v.exists(c.tempPath), false); assert.deepEqual(await collectRecovery(v), []);
});
test("버리기는 임시본만 휴지통으로, 이름 충돌 사본도 보존", async () => {
  const v = await fixture(); const [c] = await collectRecovery(v);
  await v.writeText(".trash/" + c.tempPath, "먼저 버린 판");
  const dest = await discardRecovery(v, c);
  assert.equal(await v.readText(dest), "새 판"); assert.equal(await v.readText("노트.md"), "옛 판");
  assert.equal(await v.readText(".trash/" + c.tempPath), "먼저 버린 판");
});
test("여러 후보·하위 폴더는 각자의 대상과 연결", async () => {
  const v = await fixture("하위/노트.md");
  await v.writeText(temp("하위/노트.md", 1), "또 다른 판");
  await v.writeText(temp("다른/노트.md", 2), "첫 판");
  const list = await collectRecovery(v);
  assert.deepEqual(list.map((c) => c.targetPath).sort(), ["다른/노트.md", "하위/노트.md", "하위/노트.md"].sort());
  const c = list.find((c) => c.targetPath === "하위/노트.md");
  await restoreRecovery(v, c, await inspectRecovery(v, c));
  assert.equal((await collectRecovery(v)).length, 2);
});
test("80자로 잘린 긴 이름은 같은 폴더의 전체 대상 이름 찾기", async () => {
  const path = "하위/" + "가".repeat(90) + ".md", v = await fixture(path);
  const [c] = await collectRecovery(v); assert.equal(c.targetPath, path);
  await restoreRecovery(v, c, await inspectRecovery(v, c)); assert.equal(await v.readText(path), "새 판");
});
test("같은 앞 80자 여러 대상은 자동 선택하지 않음", async () => {
  const stem = "가".repeat(80), v = await fixture(stem + "A.md");
  await v.writeText(stem + "B.md", "다른 판");
  const [c] = await collectRecovery(v); assert.equal(c.targetPath, null); assert.equal(c.targetPaths.length, 2);
  await assert.rejects(inspectRecovery(v, c), /골라/);
  await restoreRecovery(v, c, await inspectRecovery(v, c, stem + "B.md"));
  assert.equal(await v.readText(stem + "A.md"), "옛 판"); assert.equal(await v.readText(stem + "B.md"), "새 판");
});
test("긴 이름의 대상 없음은 원래 이름을 입력해야 복구", async () => {
  const path = "하위/" + "a".repeat(85) + ".txt", v = new MemoryVault(); await v.writeText(temp(path), "내용");
  const [c] = await collectRecovery(v); assert.equal(c.targetPath, null);
  await assert.rejects(inspectRecovery(v, c, "../악성.md"));
  await restoreRecovery(v, c, await inspectRecovery(v, c, path)); assert.equal(await v.readText(path), "내용");
});
test("비교 뒤 대상 변경·임시 변경은 덮어쓰지 않음", async () => {
  for (const which of ["노트.md", temp("노트.md")]) {
    const v = await fixture(); const [c] = await collectRecovery(v); const s = await inspectRecovery(v, c);
    await v.writeText(which, "나중 편집");
    await assert.rejects(restoreRecovery(v, c, s), /바뀌었/);
    assert.equal(await v.readText(which), "나중 편집"); assert.ok(await v.exists(c.tempPath));
  }
});
test("저장 실패면 원래 대상 복원·임시본 보존", async () => {
  const v = await fixture(); const [c] = await collectRecovery(v);
  await assert.rejects(restoreRecovery(v, c, await inspectRecovery(v, c), async () => { throw new Error("디스크 부족"); }), /디스크/);
  assert.equal(await v.readText("노트.md"), "옛 판"); assert.equal(await v.readText(c.tempPath), "새 판");
});
test("휴지통·내부 조각·저장 중 파일은 후보에서 제외", async () => {
  const v = await fixture(); v._writing = new Map([["노트.md", Promise.resolve()]]);
  await v.writeText(temp(".trash/다름.md"), "버린 판"); await v.writeText(temp(".odyssey/local/조각.md"), "조각");
  assert.deepEqual(await collectRecovery(v), []);
});
test("이진 파일도 바이트를 그대로 복구", async () => {
  const v = await fixture("그림.png"); const bytes = new Uint8Array([0, 255, 128, 1]); await v.write(temp("그림.png"), bytes);
  const [c] = await collectRecovery(v); await restoreRecovery(v, c, await inspectRecovery(v, c));
  assert.deepEqual(await v.read("그림.png"), bytes);
});
await run();
