// 종료 처리 — 창을 닫으려 하면(앱 쪽이 `app:close-request` 를 보낸다) 탭이 등록한 종료 훅(저장)을 돌린 뒤 `app_exit` 로 끝낸다.
// 원본 `AppContext.run_exit_hooks`(탭 종료 처리를 모두 돌리고 저장에 실패한 탭 이름을 모아 [그래도 종료] 로 묻는다, 1.7.3·1.8.0). 훅이 없으면 바로 끝낸다.
import { invoke } from "./api.js";
import { confirmBox } from "./dialog.js";
import { say } from "./status.js";

const hooks = new Map(); // key → { name, fn }
let running = false;

/** 종료 훅 등록 — fn 은 저장을 끝내고(비동기 가능) 실패하면 throw 한다. 등록 해제 함수를 돌려준다.
 * opts.auto: 저장만 하는 훅(여러 번 불러도 안전, 도는 일을 멈추지 않음)이라 자동 저장도 돌려도 된다(R0714 상태 기억, web/js/autosave.js)
 * opts.save: 저장만 하되 하던 일(편집 칸·돌아가는 작업)은 그대로 두는 훅 — 자동 저장은 안 부르지만 껍데기의 종료·업데이트 '준비' 단계가 부른다(`runSaveHooks`).
 *   두 표시가 없는 훅은 정말 끝낼 때만 도는 마무리 훅(색인 취소·편집 칸 닫기 …)이다(ergo-shell 결함 찾기 2회차 지적 2)
 * opts.phased: 훅이 어느 단계에서 불렸는지 첫 인자로 받는다 — "save"(껍데기 종료·업데이트 준비: 저장만, 취소될 수 있다) · "commit"(껍데기 종료 확정: 전부, 짧은 한계) · "final"(그 밖에 전부 돌리는 곳: 단독판 창 닫기·설정 가져오기 …). 새 창 탭 저장이 쓴다(float/main.js).
 *   전역 '지금 단계' 변수 대신 부르는 쪽이 단계를 직접 넘긴다 — 준비·확정·탭 닫기가 겹쳐 돌아도 각 훅은 자기를 부른 단계를 본다(R0748 결함 찾기 1회차 12) */
export function addExitHook(key, name, fn, { auto = false, save = false, phased = false } = {}) {
  hooks.set(key, { name, fn, auto, save: auto || save, phased });
  return () => hooks.delete(key);
}

/** 훅 하나를 부른다 — `phased` 훅만 단계 이름을 받는다(다른 훅의 함수는 인자를 모르므로 그대로 둔다) */
const call = (h, phase) => (h.phased ? h.fn(phase) : h.fn());

/** 실패 목록 — 글 하나가 훅 하나다. `timeouts` 는 그 가운데 '저장하지 못했다'가 아니라 '답이 오지 않았다'(훅이 `{timeout:true}` 를 던졌다 — 새 창 탭이 한계 안에 답하지 않음)인 수.
 *  껍데기 종료 준비는 모두 답 없음이면 '저장 실패(Dirty)'가 아니라 '답 없음(Timeout)'으로 보고한다(shellquit.js) — 멈춘 창 하나가 종료·업데이트를 영영 막지 않게(R0748 결함 찾기 2회차 1) */
const failList = () => Object.assign([], { timeouts: 0 });
const addFail = (failed, h, e) => {
  if (e?.timeout) { failed.push(`${h.name} — ${e.message}`); failed.timeouts++; } else failed.push(`${h.name} — ${e}`);
};

/** 껍데기 종료·업데이트의 '준비' 단계 — 저장 훅(`auto`·`save`)만 돌린다. 하던 일을 멈추지 않으니 종료가 접혀도 그대로다. 실패한 이름 목록 */
export async function runSaveHooks() {
  const failed = failList();
  for (const [, h] of [...hooks]) {
    if (!h.save) continue;
    try { await call(h, "save"); } catch (e) { addFail(failed, h, e); }
  }
  return failed;
}

/** 자동 저장용 — `auto` 훅만 돌린다(`id` 를 주면 그 탭 것만). 실패한 이름 목록 */
export async function runAutoHooks(id) {
  const failed = [];
  for (const [key, h] of [...hooks]) {
    if (!h.auto || (id && !key.startsWith(`${id}:`))) continue;
    try { await h.fn(); } catch (e) { failed.push(`${h.name} — ${e}`); }
  }
  return failed;
}

/** 훅을 모두(저장 + 마무리) 돌리고 → 실패한 이름 목록 — 정말 끝낼 때(단독판 창 닫기·껍데기 종료 확정 단계) 와 설정 가져오기·저장 위치 바꾸기·업데이트 앞 저장.
 *  `phase` 는 `phased` 훅이 받는 단계 이름: 기본 "final"(기다림이 넉넉하다), 껍데기 종료 확정만 "commit"(껍데기가 탭마다 2초만 기다려 짧은 한계를 쓴다) */
export async function runExitHooks(phase = "final") {
  const failed = failList();
  for (const [, h] of [...hooks]) {
    try { await call(h, phase); } catch (e) { addFail(failed, h, e); }
  }
  return failed;
}

/** 종료 처리 상태를 앱에 알린다(pending·asking·idle) — 알리지 못해도 종료 흐름은 계속된다 */
const closeState = (state) => invoke("app_close_state", { state }).catch(() => {});

/** 질문이 떠 있는 동안 앱에 `asking` 을 다시 알리는 간격(ms) — core `CLOSE_ASK_BEAT_SECS`(2초). 앱은 알림이 6초 끊기면 화면이 죽은 것으로 보고 20초 강제 종료를 다시 건다 */
const ASK_BEAT_MS = 2000;

/** 앱 쪽의 닫기 요청을 처리한다: 훅 → (실패가 있으면 [그래도 종료] 확인) → app_exit.
 * 끝내지 않고 돌아가는 모든 길(취소·질문 상자 오류·app_exit 실패)에서 박동을 멈추고 `idle` 을 알려 `asking` 이 앱에 굳어 남지 않게 한다 */
export async function handleCloseRequest() {
  if (running) return;
  running = true;
  let asking = false, beat = null, exited = false;
  try {
    const failed = await runExitHooks();
    if (failed.length) {
      asking = true;
      await closeState("asking");   // 사용자가 답하는 동안은 앱이 20초 강제 종료로 자르지 않는다(앱 쪽 감시) — 박동으로 살아 있음을 알린다
      beat = setInterval(() => closeState("asking"), ASK_BEAT_MS);
      if (!(await confirmBox("저장하지 못한 것이 있습니다", `${failed.join("\n")}\n\n그래도 종료하면 이 내용은 사라집니다.`, "그래도 종료"))) {
        say("종료를 취소했습니다", "warn");
        return;
      }
    }
    await invoke("app_exit");
    exited = true;
  } catch (e) {
    say(`종료 처리 중 오류 — ${e}`, "error");
  } finally {
    clearInterval(beat);
    running = false;
    if (asking && !exited) await closeState("idle");   // 취소 — 요청 20초 뒤에 앱이 끝나지 않게 감시를 푼다
  }
}

/** 한 탭(키가 `<탭 id>:` 로 시작하는 훅)만 돌린다 — 탭을 새 창으로 보내기 전 저장(원본 FloatTracker 의 flush). 실패한 이름 목록 */
export async function runExitHooksOf(id) {
  const failed = [];
  for (const [key, h] of [...hooks]) {
    if (!key.startsWith(`${id}:`)) continue;
    try { await h.fn(); } catch (e) { failed.push(`${h.name} — ${e}`); }
  }
  return failed;
}
