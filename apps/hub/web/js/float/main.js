// 본 창 쪽 새 창 관리(원본 ui/float_window.py 의 `FloatPanes`·`float_menu`) — 탭 [새 창으로 열기] → 저장·닫기(release) → 자리표시 → 창 띄우기,
// 새 창이 닫히면 본문을 새로 만든다(rebuild). 새 창에 있는 동안 그 탭의 본문은 본 창에 없다(두 곳에서 고치지 않게).
import { h } from "../dom.js";
import { act, invoke, listen, settingsSave } from "../api.js";
import { S, onChange, setView } from "../state.js";
import { say } from "../status.js";
import { addExitHook, runExitHooksOf } from "../exit.js";
import { embedded } from "../host.js";
import { hooks, instanceOf, rebuildHost, releaseHost } from "../panes.js";
import { openSettingsWindow } from "../conf/win.js";
import { markPage } from "../findmark.js";

const MENU_OPEN = "새 창으로 열기";
const MENU_FRONT = "새 창 앞으로 가져오기";
const PLACE_TEXT = "이 탭은 새 창에서 열려 있습니다.";
const PLACE_HINT = "새 창을 닫으면 여기로 돌아오고, 새 창에서 저장한 내용을 다시 읽습니다.";

const floating = new Set();   // 지금 새 창에 있는 탭 id — 허브 탭을 다시 읽으면 메모리가 비므로 시작 때 Rust 의 열린 새 창 목록(`float_tab_list`)으로 다시 채운다

/** 새 창 탭 저장을 기다리는 한계(ms) — 껍데기(shell/src/tray.rs)는 종료·업데이트 준비를 5초(`FLUSH_WAIT_MAX_MS`, 모든 탭 합쳐 한 번), 확정을 탭마다 2초(`COMMIT_WAIT_MAX_MS`) 안에 답받는다.
 *  새 창을 기다리다 그 한계를 넘으면 껍데기가 이 탭을 '응답 없음'으로 보므로(저장 실패와 다른 사유) 한계 안에 들어오게 줄인다. 단독판은 껍데기가 없어 Rust 기본(8초). 시험(float_embedded_check)이 tray.rs 숫자와 맞는지 본다 */
export const FLUSH_WAIT_MS = { save: 3500, commit: 1500, standalone: 8000 };
/** 부른 단계("save" 준비 · "commit" 껍데기 종료 확정 · 그 밖 "final" 전부)에 맞는 기다림 — 종료 경로(준비·확정)에만 짧은 한계를 쓰고, 설정 가져오기·저장 위치 바꾸기 같은 그 밖 길은 넉넉히(R0748 결함 찾기 2회차 2) */
export const flushWaitFor = (phase) => (phase === "save" ? FLUSH_WAIT_MS.save : phase === "commit" ? FLUSH_WAIT_MS.commit : FLUSH_WAIT_MS.standalone);

const nameOf = (id) => S.view.labels[id] ?? id;

async function front(id) {
  if (!(await invoke("float_tab_front", { id }))) say("새 창을 찾지 못했습니다 — 작업 표시줄에서 찾아 주세요", "warn");
}

function placeholder(id) {
  return h("div", { class: "fl-place" },
    h("h2", { text: nameOf(id) }), h("p", { text: PLACE_TEXT }), h("p", { class: "faint", text: PLACE_HINT }),
    h("button", { type: "button", class: "btn pri", text: "그 창 앞으로", onclick: () => front(id) }));
}

/** 탭 우클릭 메뉴 항목(원본 `float_menu`) — 새 창에 있으면 [새 창 앞으로 가져오기], 아니면 [새 창으로 열기] */
export function floatTabItems(id) {
  if (S.info.mobile) return [];   // 폰에는 떠 있는 창이 없다
  return floating.has(id) ? [{ text: MENU_FRONT, onClick: () => front(id) }] : [{ text: MENU_OPEN, onClick: () => openInWindow(id) }];
}

/** 원본 `FloatTracker.open` 의 순서 — 저장(flush) → 탭 닫기(release) → 자리표시 → 창 띄우기. 못 띄우면 되돌린다 */
async function openInWindow(id) {
  if (floating.has(id)) { await front(id); return; }
  try { await invoke("float_can_open"); } catch (e) { say(`새 창으로 열지 않았습니다 — ${e}`, "warn"); return; }   // 거절(주인이 아님 …)을 저장·마무리 훅이 돌기 전에 알린다
  const failed = await runExitHooksOf(id);
  if (failed.length) { say(`저장하지 못해 새 창으로 열지 않았습니다 — ${failed.join(" / ")}`, "error"); return; }
  releaseHost(id, placeholder(id));
  floating.add(id);
  let r = "failed", why = "";
  try { r = await invoke("float_tab_open", { id }); } catch (e) { console.error(e); why = String(e); }   // 거절(주인이 아님 …)은 이유를 알린다
  if (r === "failed") {
    floating.delete(id);
    await rebuildHost(id);
    say(`새 창으로 전환하지 못했습니다 — ${why ? `${why} — ` : ""}탭을 본 창에 그대로 둡니다`, "error");
  } else if (r === "opened") say(`새 창으로 열었습니다: ${nameOf(id)}`, "ok");
}

/** 새 창이 닫혔다 — 본문을 다시 만든다 */
function backFromWindow(id) {
  if (!floating.delete(id)) return;
  if (!S.view.ws.instances[id]) return;
  Promise.resolve(rebuildHost(id)).then(() => say(`새 창을 닫아 본 창으로 돌아왔습니다: ${nameOf(id)}`, "ok"));
}

/** 열려 있는 할 일 관리 탭(없으면 새로 연다)을 앞에 낸다. 새 창에 있으면 그 창을 앞으로 가져오고 {floated} 만(그 창이 일을 받는다), 아니면 {inst}(편집 함수들이 든 탭 접속) */
async function todoTab() {
  const find = () => Object.keys(S.view.ws.instances).find((k) => S.view.ws.instances[k].tool === "todo");
  let id = find();
  if (id && floating.has(id)) { await front(id); return { floated: id }; }
  if (id) await act("ws_set_active", { id }); else { await act("ws_open", { tool: "todo", side: S.view.ws.focus }); id = find(); }
  return { inst: id ? await instanceOf(id) : null };
}

/** 알람 [열기](원본 `open_in_todo`) — 열려 있는 할 일 관리 탭(없으면 새로 열고, 새 창에 있으면 그 창)에서 그 할 일 편집 */
async function openTask(tid) {
  const t = await todoTab();
  if (t.floated) { await invoke("float_task_edit", { key: t.floated, id: tid }); return; }
  if (t.inst?.editTask) await t.inst.editTask(tid); else say("할 일 관리 탭을 열지 못했습니다", "warn");
}

/** ErgoDesigner 의 `ergo://hub/<종류>/<id>`(R0726 연동 1단계, `window.__ergoLink`) — 할 일은 편집 상자, 회의·일정은 그 항목, 메모는 메모판(`find` 가 있으면 그 메모 카드를 짚는다)을 연다. 새 창에 있는 할 일 탭이면 `floated`(그 창이 일을 받는다)가 온다.
 *  `find`(R0745)는 찾기 탭의 검색어 — 링크 글자와 따로 온다. 열린 자리에서 찾은 글을 강조하고 가운데로 굴린다(할 일·일정 상자는 첫 일치 선택, 회의 화면·메모판은 그 카드 짚기(찾기칸은 그대로)). */
export async function openHubLink({ kind, id, find = "" }) {
  const t = await todoTab();
  if (t.floated) {   // 할 일 관리 탭이 새 창에 있다(ErgoDesigner 에서도 새 창을 쓴다, R0748) — 그 창을 앞으로 가져왔다. 할 일은 그 창이 편집 상자를 열고, 나머지는 그 창에서 열어 달라고 알린다
    if (kind === "task") await invoke("float_task_edit", { key: t.floated, id, find });   // 찾기 탭의 검색어도 그 창에 넘긴다(편집 상자가 첫 일치를 짚는다)
    else say("할 일 관리 탭이 새 창에 있습니다 — 그 창에서 열어 주세요", "warn");
    return;
  }
  const inst = t.inst;
  if (!inst) { say("할 일 관리 탭을 열지 못했습니다", "warn"); return; }
  if (kind === "task") await inst.editTask(id, { find });
  else if (kind === "meeting" || kind === "schedule") {
    await inst.openPlan(kind, id);
    if (find) markPage(kind === "schedule" ? [...document.querySelectorAll(".scrim")].pop()?.querySelector(".dialog") : inst.page("meeting")?.el, find);
  } else if (kind === "memo") {
    const shown = await inst.showPage("memo");
    if (find && shown !== false) await inst.page("memo")?.focusMemo?.(id);
  } else say(`알 수 없는 링크 종류입니다: ${kind}`, "warn");
}

/** 바탕화면 시계 우클릭 [위치](원본 `clock_pos_request`) — 바탕화면에 둔 할 일 탭(없으면 첫 할 일 탭)의 시계를 그 자리로. 열린 할 일 탭이 없으면(새 창에 있는 탭은 못 닿는다) 설정에만 남겨 다음에 열 때 그 자리 */
async function moveClock(pos) {
  const ids = Object.keys(S.view.ws.instances).filter((k) => S.view.ws.instances[k].tool === "todo" && !floating.has(k));
  const insts = (await Promise.all(ids.map((id) => Promise.resolve(instanceOf(id)).then((inst) => [id, inst]).catch(() => [id, null])))).filter(([, i]) => i?.setClockPos);
  const pick = insts.find(([, i]) => i.clockPos() === "desktop") || insts[0];
  if (pick) { await pick[1].setClockPos(pos); return; }
  const corner = { tl: [0, 0], tr: [1, 0], bl: [0, 1], br: [1, 1] }[pos];   // core `desk::CORNER_FRAC` 와 같은 값 — 열린 탭이 없을 때만 쓴다
  await settingsSave("todo", corner ? { clock_pos: pos, clock_xy: corner } : { clock_pos: pos });
  say("시계 자리를 바꿔 두었습니다 — 할 일 관리를 열면 그 자리에 뜹니다", "ok");
}

/** 허브 화면이 해 줄 일 하나 — 알람 [열기]·시계 우클릭 [위치]·[설정…] 이 Rust 에서 `push_action` 으로 쌓은 것(원본 `_launcher_request`) */
async function runAction(p) {
  if (p.action === "open_task") await openTask(p.id).catch((e) => say(`할 일을 열지 못했습니다 — ${e}`, "error"));
  else if (p.action === "clock_pos") await moveClock(p.pos).catch((e) => say(`시계 자리를 옮기지 못했습니다 — ${e}`, "error"));
  else if (p.action === "settings") await openSettingsWindow(p.page || "clock").catch((e) => say(`설정 창을 열지 못했습니다 — ${e}`, "error"));
}

/** 떠 있는 창이 허브 화면에 맡긴 일을 받는다(R0748) — 단독판 본 창과 ErgoDesigner 허브 탭이 같다. 허브 화면이 아직 없을 때(탭이 안 열렸다)의 일은 Rust 가 쌓아 두었다가
 *  이 함수가 화면이 다 그려진 뒤 한 번 가져가고, 그 뒤로는 `float:actions` 알림마다 가져간다. 화면을 앞으로 내는 일은 Rust 가 한다 */
export async function initFloatActions() {
  let busy = false, again = false;
  const drain = async () => {
    if (busy) { again = true; return; }
    busy = true;
    try {
      do {
        again = false;
        const list = await invoke("float_actions_take");
        for (const p of Array.isArray(list) ? list : []) runAction(p || {});   // 기다리지 않는다 — 설정 창은 닫힐 때까지 끝나지 않는 일이고, 그동안 온 다음 요청을 붙잡으면 닫은 뒤 다시 열린다
      } while (again);
    } catch (e) { say(`떠 있는 창의 요청을 받지 못했습니다 — ${e}`, "warn"); }
    busy = false;
  };
  await listen("float:actions", () => { drain(); });
  await drain();
}

/** 본 창 시작 때 한 번 — 새 창 이벤트를 받는다 */
export async function initFloat() {
  // 새 창에 있던 탭이 본 창에서 닫혔다 — Rust 가 그 창을 저장시킨 뒤 닫는다. 저장하지 못하면 창을 닫지 않고(내용을 잃지 않게) 이유를 알린다
  // 실패하면 Rust 가 창·추적을 그대로 두므로(저장 못 한 내용을 잃지 않게) 이쪽 '새 창에 있음' 표시도 지우지 않는다 — 둘이 어긋나 같은 id 의 고아 창이 남지 않게(R0748 결함 찾기 2회차 3). 그 창은 사용자가 직접 닫는다(저장 못 하면 [그래도 닫기] 로 묻는다)
  hooks.gone = (id) => {
    invoke("float_tab_forget", { id }).then(() => floating.delete(id), (e) => say(`새 창은 닫지 않았습니다 — 저장하지 못했습니다: ${e?.message ?? e}`, "error"));
  };
  hooks.floated = (id) => (floating.has(id) ? placeholder(id) : null);   // 새 창에 있는 탭은 본문 대신 자리표시로 만든다(허브 탭을 다시 읽은 뒤에도)
  // 닫힘 알림을 먼저 달고 목록을 받는다 — 목록을 기다리는 사이 닫힌 창이 낡은 목록으로 되살아나 자리표시가 남지 않게(R0748 결함 찾기 2회차 4)
  const closedMeanwhile = new Set();
  let listing = true;
  await listen("float:tab-closed", (p) => { if (listing) closedMeanwhile.add(p.id); else backFromWindow(p.id); });
  try { for (const id of await invoke("float_tab_list")) if (S.view.ws.instances[id] && !closedMeanwhile.has(id)) floating.add(id); } catch (e) { console.error(e); }
  listing = false;
  await listen("float:view", (v) => { if (v && v.ws) setView(v); });   // 새 창(도구 모음)이 연 탭
  // 작업 공간 모양을 새 창 도구 모음에 알리는 `float:ws` 는 Rust 가 바뀔 때마다 직접 낸다(허브 탭에 emit 권한을 주지 않는다 — hub-plugin `start_ws_emitter`)
  // 끝내기 전 새 창 탭도 저장 — 껍데기(ErgoDesigner)는 끝내기를 두 단계로 부른다: 준비는 저장만(`save`, 취소될 수 있다 — 새 창 탭도 저장 훅만 돌린다), 확정은 전부.
  // 훅은 부른 단계를 첫 인자로 받는다(`phased`). 단독판은 닫을 때 한 번에 전부(`handleCloseRequest`). 새 창 저장이 실패하면 Rust 가 오류를 돌려 이 훅이 실패한다 — 종료 준비는 '저장 못 함'으로 답한다.
  // 실패의 두 갈래(Rust `FlushError.kind`): `failed` = 새 창이 저장하지 못했다고 답함 → 그대로 실패 · `timeout` = 한계 안에 답하지 않음 → `{timeout:true}` 로 올려 껍데기가 '답 없음'으로 보게 한다(exit.js·shellquit.js)
  addExitHook("float", "새 창", async (phase) => {
    try { await invoke("float_flush_all", { saveOnly: phase === "save", waitMs: flushWaitFor(phase) }); }
    catch (e) { throw e?.kind === "timeout" ? Object.assign(new Error(e.message), { timeout: true }) : (e?.message ?? e); }
  }, { save: true, phased: true });
}
