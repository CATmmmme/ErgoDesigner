// 비동기 일 한 번에 하나만 — 화면과 무관한 순수 도우미(node 시험에서 그대로 쓴다).

/** 비동기 fn 을 한 번에 하나만 — 도는 중에 또 부르면 끝난 뒤 한 번만 더 돈다(감시 이벤트가 몰려도 전체 다시 읽기가 겹치지 않게) */
export function singleFlight(fn) {
  let running = null, again = false;
  return function run() {
    if (running) { again = true; return running; }
    running = (async () => {
      // fn 이 동기로 던져도 거절 Promise 로 받아 finally 가 running 대입보다 늦게 돈다.
      // 한 번 실패해도 예약된 재실행은 돌고, 기다린 호출 모두 마지막 실행의 결과(성공·오류)를 받는다
      try {
        let err;
        do { again = false; err = null; try { await new Promise((ok) => ok(fn())); } catch (e) { err = e; } } while (again);
        if (err) throw err;
      } finally { running = null; }
    })();
    return running;
  };
}
