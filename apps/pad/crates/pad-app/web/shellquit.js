// ErgoDesigner 탭 안의 종료·업데이트 신호(R0714, ergo-shell 지적 11 · 결함 찾기 2회차 지적 5·3) — 껍데기가 `window.__ergoQuit()` 를 부르면 입력칸의 미확정 글을 확정 op 로 보내고
// 결과를 `__ergo.report("quit_flush", {dirty, reason?})` 로 답한다(ErgoNote `initShellQuit`·ErgoHub `shellquit.js` 와 같은 신호). 저장 질문은 안 한다 — 저장 안 한 문서는 저널로 다음에 복구를 묻는다.
// 편집 줄(`chain`)이 밀려 있으면 끝나길 끝까지 기다리지 않는다: 껍데기는 답을 5초만 기다리고(`tray.rs` `FLUSH_WAIT_MAX_MS`), 그 안에 답이 없으면 말없이 시간 초과 → 30초 안에 다시 끝내면 강제 종료돼
// 확정 못 한 글을 잃는다. 그래서 `BUSY_MS`(5초보다 짧게)가 지나도 안 끝났으면 '처리 중' 으로 dirty:true 를 답해 껍데기가 이 탭을 앞에 내게 한다. 겹친 호출은 진행 중인 같은 약속을 받는다.
// 이유 글은 종료·업데이트 둘 다 맞게 쓴다("끝내지 않았습니다" 처럼 한쪽 말은 안 쓴다).
(function (root) {
  /** 껍데기 답 대기 상한(5000 ms)보다 짧게 — 늦은 답은 버려진다 */
  const BUSY_MS = 3000;
  const MSG_FAILED = "확정하지 못한 편집이 있습니다 — 오류를 확인한 뒤 다시 해 주세요";
  const MSG_BUSY = "편집을 아직 처리하는 중입니다 — 끝난 뒤 다시 해 주세요";

  /** flush(): 입력칸 확정을 밀어 넣고 끝나면 참(못 닿았으면 거짓)을 주는 함수 · report(kind, data) · say(text, isError). 돌려주는 것: 부르면 답을 보낸 뒤 끝나는 함수(겹치면 같은 약속) */
  function create({ flush, report, say = () => {}, busyMs = BUSY_MS }) {
    let running = null;
    async function run() {
      let timer = null;
      let busy = false;
      const late = new Promise((resolve) => { timer = setTimeout(() => { busy = true; resolve(false); }, busyMs); });
      let ok = false;
      try { ok = (await Promise.race([flush(), late])) !== false; } catch { ok = false; }
      clearTimeout(timer);
      if (ok) return report("quit_flush", { dirty: false });
      const reason = busy ? MSG_BUSY : MSG_FAILED;
      try { say(reason, true); } catch { /* 알림이 터져도 답은 보낸다 */ }
      report("quit_flush", { dirty: true, reason });
    }
    return () => (running ??= run().finally(() => { running = null; }));
  }

  const api = { create, BUSY_MS, MSG_FAILED, MSG_BUSY };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padShellQuit = api;
})(typeof window !== "undefined" ? window : globalThis);
