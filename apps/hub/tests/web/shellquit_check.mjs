// 탭 안 종료 신호(web/js/shellquit.js) 시험 — import 없는 순수 모듈이라 글자 그대로 읽어 불러온다. 사용: node tests/web/shellquit_check.mjs
// 껍데기(ErgoDesigner)가 종료·업데이트 때 두 단계로 부른다: 준비 `__ergoQuit()`(저장만, `quit_flush {dirty, reason?}` 로 바로 답) → 확정 `__ergoQuitCommit()`(마무리 훅까지, `quit_commit`).
// ergo-shell 지적 11(훅이 도는지)과 결함 찾기 2회차 지적 1(사람 답을 기다리지 않음)·2(준비 단계가 하던 일을 멈추지 않음)·3(겹친 호출은 한 번만) 을 본다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const src = readFileSync(resolve(here, "../../web/js/shellquit.js"), "utf8");
const { initShellQuit } = await import("data:text/javascript;base64," + Buffer.from(src).toString("base64"));
const exit = await import(pathToFileURL(resolve(here, "../../web/js/exit.js")).href); // 진짜 훅 목록(DOM 없이 불러진다)

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const mk = () => { const reports = []; return { reports, w: { __ergo: { report: (k, d) => reports.push([k, d]) } } }; };

// 탭 밖(단독판·브라우저)에서는 아무것도 안 단다
assert.equal(initShellQuit({}, { saveHooks: async () => [], finalHooks: async () => {} }), false);

// 준비: 저장 훅이 다 성공 — dirty:false, 마무리 훅은 부르지 않는다
{
  const { w, reports } = mk(); let saved = 0, finals = 0;
  assert.equal(initShellQuit(w, { saveHooks: async () => { saved++; return []; }, finalHooks: async () => { finals++; }, onDirty: () => assert.fail("깨끗한데 알림") }), true);
  await w.__ergoQuit();
  assert.equal(saved, 1);
  assert.equal(finals, 0, "준비 단계에서 마무리 훅이 돌았다");
  assert.deepEqual(reports, [["quit_flush", { dirty: false }]]);
}
// 지적 1: 저장 실패 — 사람 답을 기다리지 않고 바로 dirty:true + 이유, 화면에는 알림
{
  const { w, reports } = mk(); const told = [];
  initShellQuit(w, { saveHooks: async () => ["할 일 저장 — 디스크 오류", "설정 — 잠김"], finalHooks: async () => {}, onDirty: (r) => told.push(r) });
  const t0 = Date.now();
  await w.__ergoQuit();
  assert.ok(Date.now() - t0 < 200, "저장 실패 답이 늦다(사람을 기다리면 안 된다)");
  assert.deepEqual(reports, [["quit_flush", { dirty: true, reason: "할 일 저장 — 디스크 오류\n설정 — 잠김" }]]);
  assert.deepEqual(told, ["할 일 저장 — 디스크 오류\n설정 — 잠김"]);
}
// 저장 훅·알림이 터져도 끝내지 않는다(잃지 않게) — 알림이 터져도 답은 간다
{
  const { w, reports } = mk();
  initShellQuit(w, { saveHooks: async () => { throw new Error("boom"); }, finalHooks: async () => {}, onDirty: () => { throw new Error("알림 실패"); } });
  await w.__ergoQuit();
  assert.deepEqual(reports, [["quit_flush", { dirty: true, reason: "Error: boom" }]]);
}
// 지적 3: 겹친 준비 호출은 훅을 한 번만 돌리고 답도 한 번, 끝난 뒤 부르면 새로 돈다
{
  const { w, reports } = mk(); let n = 0;
  initShellQuit(w, { saveHooks: async () => { n++; await sleep(40); return []; }, finalHooks: async () => {} });
  const a = w.__ergoQuit(), b = w.__ergoQuit();
  assert.equal(a, b, "겹친 호출은 진행 중인 같은 약속을 돌려준다");
  await Promise.all([a, b]);
  assert.equal(n, 1);
  assert.equal(reports.length, 1);
  await w.__ergoQuit();
  assert.equal(n, 2, "끝난 뒤의 호출은 다시 돈다");
}
// 확정: 마무리 훅까지 돌고 quit_commit 으로 답한다. 마무리가 터져도 답은 간다. 겹쳐도 한 번.
{
  const { w, reports } = mk(); let finals = 0;
  initShellQuit(w, { saveHooks: async () => [], finalHooks: async () => { finals++; await sleep(20); } });
  await Promise.all([w.__ergoQuitCommit(), w.__ergoQuitCommit()]);
  assert.equal(finals, 1);
  assert.deepEqual(reports, [["quit_commit", {}]]);
}
{
  const { w, reports } = mk();
  initShellQuit(w, { saveHooks: async () => [], finalHooks: async () => { throw new Error("x"); } });
  await w.__ergoQuitCommit();
  assert.deepEqual(reports, [["quit_commit", {}]]);
}
// 지적 2: 진짜 exit.js 훅 — 저장 훅(auto·save)은 준비에서, 마무리 훅(색인 취소 같은 것)은 확정에서만 돈다
{
  const ran = [];
  exit.addExitHook("t:auto", "자동", async () => { ran.push("auto"); }, { auto: true });
  exit.addExitHook("t:save", "저장", async () => { ran.push("save"); }, { save: true });
  exit.addExitHook("t:cancel", "색인 중지", async () => { ran.push("cancel"); });
  const { w, reports } = mk();
  initShellQuit(w, { saveHooks: exit.runSaveHooks, finalHooks: exit.runExitHooks });
  await w.__ergoQuit();
  assert.deepEqual(ran, ["auto", "save"], "준비 단계가 저장 훅만 돌려야 한다(다른 탭 때문에 종료가 접혀도 하던 일이 그대로)");
  assert.deepEqual(reports, [["quit_flush", { dirty: false }]]);
  ran.length = 0;
  await w.__ergoQuitCommit();
  assert.deepEqual(ran, ["auto", "save", "cancel"], "확정 단계는 모든 훅");
  // 저장 훅이 실패하면 dirty — 마무리 훅은 안 돈다
  ran.length = 0;
  exit.addExitHook("t:bad", "나쁜 저장", async () => { throw new Error("디스크"); }, { save: true });
  await w.__ergoQuit();
  assert.equal(reports.at(-1)[1].dirty, true);
  assert.ok(reports.at(-1)[1].reason.includes("나쁜 저장 — Error: 디스크"));
  assert.ok(!ran.includes("cancel"));
}
console.log("shellquit_check: 통과");
