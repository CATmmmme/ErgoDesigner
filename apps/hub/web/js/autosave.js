// 탭 상태 자동 저장(R0714 상태 기억) — 도구가 `ctx.addExit(…, { auto: true })` 로 등록한 저장을, 사용자가 손을 멈춘 뒤 한 번씩 부른다.
// 단독판은 창을 닫을 때 종료 훅이 돌지만, ErgoDesigner 의 허브 탭은 껍데기가 종료 때 이 화면을 기다려 주지 않는다(`beforeunload` 만 보내고 끝낸다) —
// 그러면 도구 입력(폴더·엑셀·검색어…)이 마지막에 눌러 저장한 것까지만 남는다. 입력이 있을 때마다 조금 뒤에 저장해 두면 어느 쪽으로 끝나도 마지막 모습이 남는다.
import { runAutoHooks } from "./exit.js";

export const AUTOSAVE_MS = 1500;
const timers = new Map(); // 탭 id → 예약

/** 그 탭의 자동 저장을 예약한다(이미 예약돼 있으면 뒤로 민다) */
export function touchTab(id) {
  clearTimeout(timers.get(id));
  timers.set(id, setTimeout(() => { timers.delete(id); runAutoHooks(id).then((failed) => { if (failed.length) console.warn("자동 저장 실패:", failed.join(" · ")); }); }, AUTOSAVE_MS));
}

/** 탭 본체(.tool-host)에서 입력·고름·누름이 있으면 자동 저장을 예약한다. 캡처 단계라 도구가 이벤트를 멈춰도 듣는다 */
export function watchTab(el, id) {
  const poke = () => touchTab(id);
  for (const t of ["input", "change", "click", "keyup"]) el.addEventListener(t, poke, true);
}

/** 파일·폴더 고르기 대화가 값을 돌려준 뒤(대화는 몇 초 걸려 위 디바운스를 지나므로) 앞에 보이는 탭의 자동 저장을 예약한다 */
export function touchVisible(activeId) { if (activeId) touchTab(activeId); }

/** 끝나기 직전(껍데기 종료가 보내는 beforeunload) — 기다리는 일은 못 하지만 저장을 바로 시작한다 */
export function flushAutosaves() {
  for (const t of timers.values()) clearTimeout(t);
  timers.clear();
  return runAutoHooks();
}
