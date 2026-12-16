// ErgoDesigner 한 볼트(R0739) 노트 몫: 연 PC 폴더 볼트를 껍데기에 알리고(알림 글 전달), 껍데기가 정한 볼트를 읽고, `__ergoOpenVault` 로 여는 길 — 탭 밖에서는 아무것도 안 한다
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { reportVault, shellVault, installErgoVault } = await import(web("ui/ergovault.js"));

function win(answers = {}) {
  const w = { calls: [] };
  w.__ergo = { invoke: (cmd, args) => { w.calls.push([cmd, args]); const a = answers[cmd]; return a instanceof Error ? Promise.reject(a) : Promise.resolve(a); } };
  return w;
}

test("reportVault: PC 폴더 볼트만 알리고, 껍데기가 준 한 줄을 알림으로 낸다", async () => {
  const w = win({ vault_report: "이 폴더가 한 볼트가 됐어요" });
  const toasts = [];
  const note = await reportVault(w, { kind: "tauri", path: "/v/한볼트", name: "한볼트" }, (t) => toasts.push(t));
  assert.equal(note, "이 폴더가 한 볼트가 됐어요");
  assert.deepEqual(w.calls, [["vault_report", { path: "/v/한볼트", name: "한볼트" }]]);
  assert.deepEqual(toasts, ["이 폴더가 한 볼트가 됐어요"]);
  await reportVault(w, { kind: "idb", id: "x", name: "브라우저" }, () => assert.fail("브라우저 볼트는 알리지 않는다"));
  assert.equal(w.calls.length, 1);
});

test("reportVault: 껍데기가 못 답해도(오류) 노트는 멈추지 않고, 탭 밖(window.__ergo 없음)에서는 아무것도 안 한다", async () => {
  assert.equal(await reportVault(win({ vault_report: new Error("거부") }), { kind: "tauri", path: "/v", name: "v" }, () => assert.fail("알림 없음")), "");
  const bare = {};
  assert.equal(await reportVault(bare, { kind: "tauri", path: "/v", name: "v" }, () => {}), "");
  assert.equal(await shellVault(bare), null);
});

test("shellVault: 껍데기가 쥔 볼트 {path,name}, 없거나 이상한 답은 null", async () => {
  assert.deepEqual(await shellVault(win({ vault_current: { path: "/v/a", name: "a" } })), { path: "/v/a", name: "a" });
  assert.equal(await shellVault(win({ vault_current: null })), null);
  assert.equal(await shellVault(win({ vault_current: { path: "" } })), null);
  assert.equal(await shellVault(win({ vault_current: new Error("x") })), null);
});

test("installErgoVault: __ergoOpenVault(경로, 이름) 이 앱의 열기를 부르고 실패해도 던지지 않는다 · 탭 밖에서는 안 세운다", async () => {
  const w = win();
  const opened = [];
  installErgoVault(w, async (p, n) => { opened.push([p, n]); });
  w.__ergoOpenVault("/v/b", "b");
  await new Promise((r) => setTimeout(r, 5));
  assert.deepEqual(opened, [["/v/b", "b"]]);
  installErgoVault(w, async () => { throw new Error("못 엶"); });
  w.__ergoOpenVault("/v/c");
  await new Promise((r) => setTimeout(r, 5));
  const bare = {};
  installErgoVault(bare, () => {});
  assert.equal(bare.__ergoOpenVault, undefined);
});

await run();
