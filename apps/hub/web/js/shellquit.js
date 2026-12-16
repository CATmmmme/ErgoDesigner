// ErgoDesigner 탭 안의 종료 신호(R0714, ergo-shell 지적 11 · 결함 찾기 2회차 지적 1·2·3) — 껍데기가 끝낼 때·업데이트 때 두 단계로 부른다.
// ① 준비 `window.__ergoQuit()`: 저장만 한다(도구의 저장 훅) → `quit_flush {dirty, reason?}` 로 바로 답한다. 사람에게 묻지 않는다 — 껍데기는 답을 5초만 기다리고, 늦은 답은 버려진다(질문 상자를 기다리다 시간 초과 → 30초 안 다시 끝내면 답 없이 강제 종료되던 것).
//    저장하지 못한 것이 있으면 dirty:true — 껍데기가 끝내지 않고 이 탭을 앞에 낸다(노트·패드와 같은 길). 알림은 `onDirty` 가 이 화면에 띄운다. 하던 일(색인·편집 칸)은 멈추지 않는다 — 다른 탭 때문에 종료가 접혀도 그대로다.
// ② 확정 `window.__ergoQuitCommit()`: 껍데기가 모든 탭이 깨끗하다고 보고 정말 끝낼 때만 부른다 → 마무리 훅(색인 취소·편집 칸 닫기 …)까지 돌리고 `quit_commit {}` 로 답한다.
// 겹친 호출(트레이 종료 + 창 닫기 + 업데이트)은 진행 중인 같은 약속을 함께 받는다 — 훅이 동시에 돌거나, 먼저 부른 쪽이 비운 상태를 두 번째가 '깨끗함'으로 읽지 않게.
// 단독판은 `app:close-request` → `handleCloseRequest`(exit.js)가 모든 훅을 돌리고 [그래도 종료] 를 묻는다(바뀌지 않음) — 탭 안에서는 그 질문이 없다(사람 답을 기다릴 수 없다).
// import 가 없는 순수 모듈(node 시험이 글자 그대로 읽는다).
// w: window · saveHooks(): 저장 훅만 돌리고 실패한 이름 목록을 돌려주는 함수 · finalHooks(): 모든 훅을 돌리는 함수 · onDirty(reason): 저장 못 한 것을 화면에 알리는 함수(없어도 됨). 달았으면 true.
export function initShellQuit(w, { saveHooks, finalHooks, onDirty }) {
  if (!w.__ergo || typeof w.__ergo.report !== "function") return false;
  const shared = (fn) => { let p = null; return () => (p ??= fn().finally(() => { p = null; })); }; // 도는 중이면 그 약속을 그대로
  w.__ergoQuit = shared(async () => {
    let dirty = true, reason = "", timeout = false;
    try {
      const failed = await saveHooks();
      dirty = failed.length > 0;
      reason = failed.join("\n");
      // 실패가 모두 '답이 오지 않음'(새 창이 한계 안에 응답 없음)이면 저장 실패와 달리 껍데기의 '답 없음'으로 알린다 — 한 번은 끝내지 않지만 30초 안에 다시 끝내면 끝난다(멈춘 창에 갇히지 않게)
      timeout = dirty && (failed.timeouts ?? 0) === failed.length;
    } catch (e) { reason = String(e); } // 훅이 터져도 끝내지 않는다 — 잃지 않게
    if (dirty) { try { onDirty?.(reason, timeout); } catch { /* 알림이 터져도 답은 보낸다 */ } }
    w.__ergo.report("quit_flush", dirty ? { dirty, reason, ...(timeout ? { timeout } : {}) } : { dirty });
  });
  w.__ergoQuitCommit = shared(async () => {
    try { await finalHooks(); } catch { /* 이미 끝내기로 정했다 — 마무리가 실패해도 막지 않는다(저장은 준비 단계에서 끝났다) */ }
    w.__ergo.report("quit_commit", {});
  });
  return true;
}
