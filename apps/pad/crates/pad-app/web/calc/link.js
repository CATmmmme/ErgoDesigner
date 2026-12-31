// 계산기 화면(격리 틀)과 앱이 포트 하나로 주고받는 길(R0768). 앱과 팩 화면이 이 파일 하나를 같이 쓴다 — 묶음기가 화면 html 안에 그대로 넣는다.
// 약속 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md 2·3단계. 고전 스크립트: window.padCalcLink, 노드에서는 module.exports.
//  · 글은 JSON 문자열. 부탁 `{id, t, b}` → 답 `{id, ok:true, b}` 또는 `{id, ok:false, code, text}`.
//  · 모든 부탁에 답이 온다. 모르는 부탁에는 `unknown` 으로 답한다(조용히 버리지 않는다).
(function (root) {
  "use strict";
  /** 앱이 여는 창구와 그 요청. 처음 내주는 판 뒤로는 더하기만 하고, 뜻이 바뀌면 `@2` 를 새로 연다. */
  const APP_PORTS = Object.freeze({
    "state@1": ["state.changed", "state.step_end", "state.list"],
    "calc@1": ["calc.run"],
    "doc@1": [],
    "look@1": ["look.key"],
  });
  /** 화면이 받는 부탁(앱 → 화면). */
  const SCREEN_REQUESTS = Object.freeze(["hello", "state.set", "state.flush", "state.compare", "doc.make", "look.set", "look.focus"]);
  const CODES = new Set(["unknown", "bad", "too_big", "busy", "no_calc", "failed"]);
  /** 메시지 하나의 상한(바이트). 계산 파일 상한 1 MiB 와 계산 답을 넉넉히 담는다. */
  const MAX_MESSAGE = 2 * 1024 * 1024;
  /** 요청 이름마다 1초에 받아들이는 부탁 수 — 넘으면 `busy` 로 답한다. 이름마다 따로 세어 잦은 계산이 내용 바뀜을 밀어내지 않는다. */
  const MAX_PER_SECOND = 60;
  /** 1초에 받는 글의 양(바이트). 이것이나 위 수를 FLOOD_SECONDS 초 내리 넘기면 onFlood. */
  const MAX_BYTES_PER_SECOND = 32 * 1024 * 1024;
  const FLOOD_SECONDS = 5;
  const WAIT_MS = Object.freeze({ hello: 5000, "state.flush": 3000, "calc.run": 60000, "doc.make": 60000 });
  const OTHER_WAIT_MS = 5000;

  /** 부탁이 실패한 까닭: `code` 와 사람이 읽을 글. 시간이 넘으면 code 는 "timeout", 길이 닫히면 "closed". */
  class LinkError extends Error {
    constructor(code, text) {
      super(text || code);
      this.name = "LinkError";
      this.code = code;
    }
  }
  const bytes = (s) => (s.length * 3 <= MAX_MESSAGE ? s.length : new TextEncoder().encode(s).length);
  const isObject = (v) => !!v && typeof v === "object" && !Array.isArray(v);

  /**
   * 포트 하나를 쥔 쪽. handlers: {요청 이름: (b) => 답 또는 Promise}. 던지면 `failed`(LinkError 면 그 code)로 답한다.
   * onFault(글): 약속을 어긴 메시지(너무 큼·JSON 아님)를 받았다 — 답할 id 를 모르므로 알리기만 한다.
   * onFlood(): 한도를 몇 초째 넘기고 있다. 한 번만 부른다 — 끊을지는 부른 쪽이 정한다.
   */
  function createLink(port, { handlers = {}, onFault = () => {}, onFlood = () => {}, timers = root, now = () => Date.now() } = {}) {
    const waiting = new Map(); // id → {ok, bad, timer}
    let serial = 0, closed = false;
    let second = 0, size = 0, over = false, streak = 0, flooded = false; // 지금 1초의 양, 넘쳤나, 내리 넘친 초
    const counts = new Map(); // 요청 이름 → 지금 1초의 수

    const post = (m) => {
      if (closed) return false;
      const text = JSON.stringify(m);
      if (bytes(text) > MAX_MESSAGE) return false;
      port.postMessage(text);
      return true;
    };
    const refuse = (id, code, text) => post({ id, ok: false, code, text: String(text).slice(0, 2000) });
    function strain() {
      if (!over) { over = true; streak += 1; }
      if (streak >= FLOOD_SECONDS && !flooded) { flooded = true; onFlood(); }
    }
    function weigh(n) {
      const t = Math.floor(now() / 1000);
      if (t !== second) {
        if (!over || t !== second + 1) streak = 0;
        second = t; size = 0; over = false;
        counts.clear();
      }
      size += n;
      if (size > MAX_BYTES_PER_SECOND) strain();
    }
    function tooMany(name) {
      const n = (counts.get(name) ?? 0) + 1;
      counts.set(name, n);
      if (n <= MAX_PER_SECOND) return false;
      strain();
      return true;
    }
    async function serve(m) {
      const fn = Object.hasOwn(handlers, m.t) ? handlers[m.t] : null;
      if (tooMany(fn ? m.t : "")) return refuse(m.id, "busy", "요청이 너무 잦습니다");
      if (!fn) return refuse(m.id, "unknown", `모르는 요청입니다: ${m.t.slice(0, 80)}`);
      try {
        const b = await fn(isObject(m.b) ? m.b : {});
        if (!post({ id: m.id, ok: true, b: b ?? {} })) refuse(m.id, "too_big", "답이 너무 큽니다");
      } catch (e) {
        refuse(m.id, CODES.has(e?.code) ? e.code : "failed", e?.message || e);
      }
    }
    port.onmessage = (e) => {
      if (closed) return;
      weigh(typeof e.data === "string" ? e.data.length : 0);
      if (closed) return; // 넘쳐서 방금 끊었다
      if (typeof e.data !== "string") return onFault("글이 아닌 메시지");
      if (bytes(e.data) > MAX_MESSAGE) return onFault("너무 큰 메시지");
      let m;
      try { m = JSON.parse(e.data); } catch { return onFault("JSON 이 아닌 메시지"); }
      if (!isObject(m) || !Number.isSafeInteger(m.id)) return onFault("모양이 틀린 메시지");
      if (typeof m.t === "string") return void serve(m);
      const w = waiting.get(m.id);
      if (!w) return; // 시간이 넘은 뒤 늦게 온 답
      waiting.delete(m.id);
      timers.clearTimeout(w.timer);
      if (m.ok === true) w.ok(isObject(m.b) ? m.b : {});
      else w.bad(new LinkError(CODES.has(m.code) ? m.code : "failed", typeof m.text === "string" ? m.text : ""));
    };

    return {
      /** 부탁하고 답을 기다린다. */
      ask(t, b = {}, wait = WAIT_MS[t] ?? OTHER_WAIT_MS) {
        return new Promise((ok, bad) => {
          if (closed) return bad(new LinkError("closed", "화면이 닫혔습니다"));
          const id = ++serial;
          const timer = timers.setTimeout(() => { waiting.delete(id); bad(new LinkError("timeout", "답이 오지 않습니다")); }, wait);
          waiting.set(id, { ok, bad, timer });
          let why = null;
          try { if (!post({ id, t, b })) why = new LinkError("too_big", "보낼 내용이 너무 큽니다"); } catch (e) { why = new LinkError("bad", `보낼 수 없는 내용입니다: ${e?.message || e}`); }
          if (why) { timers.clearTimeout(timer); waiting.delete(id); bad(why); }
        });
      },
      close() {
        if (closed) return;
        closed = true;
        for (const w of waiting.values()) { timers.clearTimeout(w.timer); w.bad(new LinkError("closed", "화면이 닫혔습니다")); }
        waiting.clear();
        port.onmessage = null;
        port.close?.();
      },
      get closed() { return closed; },
    };
  }

  /**
   * 팩의 `needs`·`wants` 가운데 이 앱에 없는 것. 적는 꼴은 창구(`doc@1`) 또는 창구 안의 요청 하나(`calc@1/calc.run`).
   * ports 는 앱이 여는 창구 표(기본 APP_PORTS).
   */
  function lacking(wanted, ports = APP_PORTS) {
    return (Array.isArray(wanted) ? wanted : []).filter((w) => {
      const [name, request] = String(w).split("/");
      return !Object.hasOwn(ports, name) || (request !== undefined && !ports[name].includes(request));
    });
  }

  const api = { APP_PORTS, SCREEN_REQUESTS, MAX_MESSAGE, MAX_PER_SECOND, WAIT_MS, OTHER_WAIT_MS, LinkError, createLink, lacking };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padCalcLink = api;
})(typeof window !== "undefined" ? window : globalThis);
