// 스모크 시험이 같이 쓰는 CDP(Chrome DevTools Protocol) 연결 도우미. browser_smoke.mjs·print_smoke.mjs 가 쓴다.
// 사용: const c = createCdp({ timeoutMs, untilMs }); await c.connect(wsUrl); c.cdp(...) / c.evaluate(...) / c.until(...)
// 한 연결 = 한 객체(사례마다 connect → close). c.events 는 연결 뒤 받은 이벤트(사례를 시작할 때 비운다).

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** @param {{timeoutMs?: number, untilMs?: number}} o timeoutMs: CDP 응답 상한(0 이면 없음), untilMs: until 의 기본 상한 */
export function createCdp({ timeoutMs = 10000, untilMs = 10000 } = {}) {
  let seq = 0;
  const waiters = new Map();
  const c = {
    ws: null,
    events: [],
    cdp(method, params = {}) {
      const id = ++seq;
      c.ws.send(JSON.stringify({ id, method, params }));
      return new Promise((ok, bad) => {
        const timer = timeoutMs ? setTimeout(() => { waiters.delete(id); bad(new Error(`CDP 시간 초과: ${method}`)); }, timeoutMs) : null;
        waiters.set(id, (m) => { clearTimeout(timer); m.error ? bad(new Error(`${method}: ${m.error.message}`)) : ok(m.result); });
      });
    },
    async evaluate(expr) {
      const r = await c.cdp('Runtime.evaluate', { expression: expr, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
      return r.result.value;
    },
    async until(what, expr, ms = untilMs) {
      const end = Date.now() + ms;
      for (;;) {
        if (await c.evaluate(expr).catch(() => false)) return;
        if (Date.now() > end) throw new Error(`시간 초과: ${what}`);
        await sleep(50);
      }
    },
    /** 디버거 WebSocket 에 붙는다. 이벤트는 c.events 에 쌓인다. */
    async connect(url) {
      c.ws = new WebSocket(url);
      c.ws.onmessage = (e) => {
        const m = JSON.parse(e.data);
        if (m.id) { waiters.get(m.id)?.(m); waiters.delete(m.id); } else c.events.push(m);
      };
      await new Promise((r, bad) => {
        const timer = setTimeout(() => bad(new Error('CDP WebSocket 연결 시간 초과')), 10000);
        c.ws.onopen = () => { clearTimeout(timer); r(); };
        c.ws.onerror = () => { clearTimeout(timer); bad(new Error('CDP WebSocket 연결 실패')); };
      });
    },
    get isOpen() { return c.ws?.readyState === WebSocket.OPEN; },
    close() { c.ws?.close(); },
  };
  return c;
}
