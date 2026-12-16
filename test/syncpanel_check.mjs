// 동기화 칸 한 벌(shell/web/ui/syncpanel.js, R0739 4e)의 단위 시험 — 데스크톱 설정 탭과 폰 설정 화면이 같은 모듈을 쓴다. 가짜 DOM·가짜 invoke 로 node 에서 돈다.
//   node test/syncpanel_check.mjs
// 본다: ① 연결 전 화면(연결 칸만)·연결 뒤 화면(상태·스위치) ② [연결] 이 칸 값을 `sync_connect` 로 보내고 암호·코드 칸을 비움 ③ 새 동기화는 암호 두 번이 다르면 보내지 않음
// ④ 스위치는 `sync_set` 으로 그 칸만 보내고 실패하면 체크를 되돌림 ⑤ 마지막 결과 글(올림·받음·충돌) ⑥ 상태를 못 읽으면 까닭만 보임.
import assert from "node:assert/strict";
import { mountSync } from "../shell/web/ui/syncpanel.js";

const IDS = ["sync-off", "sync-on", "sync-old", "sync-err", "sync-url", "sync-code", "sync-pw", "sync-pw2", "sync-name", "sync-join", "sync-create", "sync-server", "sync-device",
  "sync-hub-todo", "sync-hub-settings", "sync-note", "sync-pad-docs", "sync-pad-lib", "sync-pad-note", "sync-settings", "sync-settings-note", "sync-auto", "sync-old-left", "sync-last", "sync-halt", "sync-halt-text",
  "sync-halt-hint", "sync-confirm", "sync-now", "sync-old-off", "sync-disconnect", "sync-note-halt", "sync-note-halt-text", "sync-note-halt-hint", "sync-note-open"];
function dom() {
  const els = {};
  for (const id of IDS) {
    const l = {};
    els[id] = { id, hidden: false, textContent: "", value: "", checked: false, disabled: false, addEventListener: (t, f) => { l[t] = f; }, fire: (t) => l[t]() };
  }
  globalThis.document = { querySelectorAll: () => [] };
  globalThis.window = globalThis;
  return els;
}
const settle = () => new Promise((r) => setTimeout(r, 5));
function setup(handler, extra = {}) {
  const els = dom(), calls = [], told = [], progress = [];
  const invoke = async (cmd, args) => { calls.push([cmd, args]); return handler(cmd, args); };
  const api = mountSync({ $: (id) => els[id], invoke, tell: (t, lv) => told.push([t, lv]), progress: (t) => progress.push(t), ...extra });
  return { els, calls, told, progress, api };
}
const AREAS = { hub_todo: true, hub_settings: false, note: true, pad_docs: false, pad_lib: false };
let n = 0;
const ok = (m) => { n += 1; console.log("ok", m); };

// ① 연결 전·후 화면
{
  let st = { configured: false, old_sync: false };
  const t = setup((c) => (c === "sync_state" ? st : {}));
  await t.api.refresh();
  assert.equal(t.els["sync-off"].hidden, false);
  assert.equal(t.els["sync-on"].hidden, true);
  st = { configured: true, url: "https://s.example", name: "내 폰", areas: AREAS, auto: true, last: { at: Date.UTC(2026, 11, 11, 3, 4), ok: true, report: { pushed: 2, pulled: 1, conflicts: ["a"] } }, pad: {} };
  await t.api.refresh();
  assert.equal(t.els["sync-on"].hidden, false);
  assert.equal(t.els["sync-server"].textContent, "https://s.example");
  assert.equal(t.els["sync-note"].checked, true);
  assert.equal(t.els["sync-pad-docs"].checked, false);
  assert.match(t.els["sync-last"].textContent, /올림 2 · 받음 1 · 충돌 1/);
  ok("render before and after connecting; last result text");
}
// ② 연결: 칸 값을 보내고 암호·코드는 비운다
{
  const t = setup((c) => (c === "sync_state" ? { configured: false } : { configured: true, areas: AREAS, last: { at: 1, ok: true, report: {} } }));
  await t.api.refresh();
  Object.assign(t.els["sync-url"], { value: "https://s.example" }); Object.assign(t.els["sync-code"], { value: "123456" });
  Object.assign(t.els["sync-pw"], { value: "pw" }); Object.assign(t.els["sync-name"], { value: "내 폰" });
  t.els["sync-join"].fire("click");
  await settle();
  const c = t.calls.find((x) => x[0] === "sync_connect");
  assert.deepEqual(c[1], { mode: "join", url: "https://s.example", code: "123456", password: "pw", name: "내 폰" });
  assert.equal(t.els["sync-pw"].value, "", "암호 칸은 연결 뒤 비운다");
  assert.equal(t.els["sync-code"].value, "");
  assert.ok(t.told.some(([x, lv]) => /연결했습니다/.test(x) && lv === "ok"));
  ok("join sends the fields and clears password and code");
}
// ③ 새 동기화: 암호 두 번이 다르면 보내지 않는다
{
  const t = setup((c) => (c === "sync_state" ? { configured: false } : {}));
  await t.api.refresh();
  t.els["sync-pw"].value = "a"; t.els["sync-pw2"].value = "b";
  t.els["sync-create"].fire("click");
  await settle();
  assert.equal(t.calls.filter((x) => x[0] === "sync_connect").length, 0);
  assert.ok(t.told.some(([x, lv]) => /두 번 같게/.test(x) && lv === "error"));
  ok("create refuses two different passwords");
}
// ④ 스위치: 그 칸만 보내고 실패하면 체크를 되돌린다
{
  let fail = false;
  const t = setup((c, a) => { if (c === "sync_set" && fail) throw new Error("서버 거절"); return c === "sync_state" ? { configured: true, areas: AREAS, last: null, pad: {} } : {}; });
  await t.api.refresh();
  t.els["sync-pad-docs"].checked = true;
  t.els["sync-pad-docs"].fire("change");
  await settle();
  assert.deepEqual(t.calls.find((x) => x[0] === "sync_set")[1], { values: { pad_docs: true } });
  fail = true;
  t.els["sync-note"].checked = false;
  t.els["sync-note"].fire("change");
  await settle();
  assert.equal(t.els["sync-note"].checked, true, "실패하면 체크를 되돌린다");
  assert.ok(t.told.some(([x, lv]) => /노트을\(를\) 끄지 못했어요/.test(x) && lv === "error"));
  ok("switch sends only its key and rolls back on failure");
}
// ④-2 볼트 설정 스위치(R0746 나5): 그 칸(settings)만 보내고, 볼트를 못 쓰는 까닭은 안내 글로 보인다(켜 있을 때만)
{
  let st = { configured: true, areas: { ...AREAS, settings: true }, last: null, pad: {}, settings: { dir: "/v/.ergo/settings", ok: true, hold: null, colors: true } };
  const t = setup((c) => (c === "sync_state" ? st : {}));
  await t.api.refresh();
  assert.equal(t.els["sync-settings"].checked, true);
  assert.equal(t.els["sync-settings-note"].hidden, true, "볼트에 닿으면 안내 없음");
  t.els["sync-settings"].checked = false;
  t.els["sync-settings"].fire("change");
  await settle();
  assert.deepEqual(t.calls.find((x) => x[0] === "sync_set")[1], { values: { settings: false } });
  for (const [view, re] of [[{ dir: null, ok: false, hold: null }, /볼트를 쓰지 않아/], [{ dir: "/v/.ergo/settings", ok: false, hold: null }, /닿지 못해/], [{ dir: "/v/.ergo/settings", ok: false, hold: "드라이브가 끊겼어요" }, /쉬고 있어요 — 드라이브가 끊겼어요/]]) {
    st = { ...st, settings: view };
    await t.api.refresh();
    assert.equal(t.els["sync-settings-note"].hidden, false);
    assert.match(t.els["sync-settings-note"].textContent, re);
  }
  st = { ...st, areas: { ...AREAS, settings: false } };
  await t.api.refresh();
  assert.equal(t.els["sync-settings-note"].hidden, true, "끄면 안내도 없다");
  ok("volt settings switch sends only its key and explains why it rests");
}
// ⑥ 상태를 못 읽으면 까닭만
{
  const t = setup(() => { throw new Error("시험 실행"); });
  await t.api.refresh();
  assert.equal(t.els["sync-err"].hidden, false);
  assert.match(t.els["sync-err"].textContent, /동기화 상태를 읽지 못했어요/);
  assert.equal(t.els["sync-off"].hidden, true);
  ok("unreadable state shows the reason only");
}
// ⑦ 폰: 노트 영역의 대량 삭제 멈춤이 이 갈래에 보이고(알림을 놓쳐도), 글이 '이 폰'·폰 방식이다
{
  let stopped = false, opened = 0;
  const st = { configured: true, url: "https://s.example", name: "내 폰", areas: AREAS, auto: true, last: { at: 1, ok: true, report: {} }, pad: { docs: null } };
  const t = setup((c) => (c === "sync_state" ? st : {}), { phone: true, noteState: () => ({ massStop: stopped }), openNote: () => { opened += 1; } });
  await t.api.refresh();
  assert.equal(t.els["sync-note-halt"].hidden, true, "멈추지 않았으면 안 보인다");
  stopped = true;
  await t.api.refresh();
  assert.equal(t.els["sync-note-halt"].hidden, false, "노트가 멈추면 보인다");
  assert.match(t.els["sync-note-halt-text"].textContent, /이 폰의 노트가 한꺼번에 사라져/);
  assert.match(t.els["sync-note-halt-hint"].textContent, /노트의 동기화 칸에서 \[지운 것이 맞아요 — 올리기\]/);
  t.els["sync-note-open"].fire("click");
  assert.equal(opened, 1, "[노트의 동기화 칸 열기] 가 노트를 연다");
  // 노트 스위치가 꺼져 있으면(노트가 맞추지 않는다) 멈춤 상태를 읽지 않는다
  st.areas = { ...AREAS, note: false };
  await t.api.refresh();
  assert.equal(t.els["sync-note-halt"].hidden, true);
  // 폰 글: 패드 폴더 칸이 없다는 안내, '이 PC' 가 없다
  st.areas = { ...AREAS, pad_docs: true };
  await t.api.refresh();
  assert.match(t.els["sync-pad-note"].textContent, /이 폰의 계산서 폴더를 열지 못해/);
  assert.ok(!/패드 폴더/.test(t.els["sync-pad-note"].textContent) && !/이 PC/.test(t.els["sync-pad-note"].textContent), t.els["sync-pad-note"].textContent);
  st.areas = AREAS;
  st.last = { at: 1, ok: false, halt: "mass_delete", error: "할 일 3개가 한꺼번에 사라졌어요" };
  await t.api.refresh();
  assert.match(t.els["sync-halt-text"].textContent, /^이 폰에서/);
  assert.ok(!/이 PC/.test(t.els["sync-halt-text"].textContent));
  // 데스크톱 모양(phone 아님)은 그대로
  const d = setup((c) => (c === "sync_state" ? { ...st, areas: { ...AREAS, pad_docs: true } } : {}));
  await d.api.refresh();
  assert.match(d.els["sync-pad-note"].textContent, /위 '패드 폴더' 에서 정해 주세요/);
  ok("phone: note-area halt is findable in the sync pane; phone wording");
}
console.log(JSON.stringify({ pass: true, cases: n }));
