// 팩 화면 쪽 연결 코드(R0768): 앱의 인사를 받고 창구 넷을 함수로 바꿔 준다. 묶음기가 link.js 와 이 파일을 화면 html 앞머리에 넣는다.
// 약속 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md 2·3단계. 고전 스크립트: window.ergoScreen, 노드에서는 module.exports.
(function (root) {
  "use strict";
  const L = typeof module === "object" && module.exports ? require("../crates/pad-app/web/calc/link.js") : root.padCalcLink;
  /** 끌기처럼 잦은 바뀜을 이 간격에 한 번으로 모은다(밀리초). */
  const GATHER_MS = 100;
  /** 앱이 'busy' 라 한 바뀜을 다시 보내기까지. */
  const RETRY_MS = 250;
  /** 웹뷰가 앱 전체에 하는 일(새로고침·찾기·인쇄·커서 모드)의 키 — 틀 안에서는 앱이 막을 수 없어 여기서 막는다. */
  const isBrowserKey = (k, mod) => ["f3", "f5", "f7"].includes(k) || (mod && ["f", "g", "p", "r"].includes(k));

  /**
   * screen: 계산 한 건의 편집기. 있어야 하는 것 —
   *   format            이 화면이 쓰는 자료 판(1부터)
   *   set({state, format, why})        이 내용으로 다시 그린다(state 가 null 이면 새 계산)
   *   flush() → {state, blank, list}   치던 칸까지 담은 지금 내용
   * 있으면 쓰는 것 — make({title}) → {state, card, report} · compare(other|null) · focus()
   * open(app): 앱과 이어진 뒤 한 번 부른다. app = {has(창구 또는 요청), run(input), changed(b), stepEnd(), list(b), key(이름)}
   */
  function start(screen, { win = root, document = root.document } = {}) {
    let link = null, seq = null /* 앱이 내용을 준 적이 없다 */, waiting = null, last = null, timer = 0, offered = new Set();

    /** 모아 둔 바뀜을 지금 보낸다. 너무 잦다고 물리친 것이 아직 마지막 내용이면 다시 보낸다. 다른 까닭(앞 순번 등)이면 앱 쪽이 옳다. */
    function send() {
      win.clearTimeout(timer);
      timer = 0;
      if (!waiting) return;
      const b = waiting, at = seq;
      waiting = null;
      last = b;
      link.ask("state.changed", { ...b, seq }).catch((e) => {
        if (e.code !== "busy" || waiting || last !== b || seq !== at) return;
        waiting = b;
        timer = win.setTimeout(send, RETRY_MS);
      });
    }
    // 앱은 계산을 하나 돌리고 하나만 세워 둔다. 여기서 하나씩 보내 빨리 이어 쳐도 마지막 입력이 'busy' 로 버려지지 않게 한다.
    const queue = [];
    let running = false;
    async function pump() {
      if (running || !queue.length) return;
      running = true;
      const job = queue.shift();
      try { job.ok((await link.ask("calc.run", { input: job.input })).result); } catch (e) { job.bad(e); }
      running = false;
      pump();
    }
    const app = {
      has: (name) => offered.has(name),
      /** 계산한다. group 을 주면 아직 보내지 않은 같은 묶음의 옛 계산을 버린다(그것은 code "stale" 로 거절된다) — 치는 동안의 계산에 쓴다. */
      run: (input, group = null) => new Promise((ok, bad) => {
        const old = group ? queue.findIndex((j) => j.group === group) : -1;
        if (old >= 0) queue.splice(old, 1)[0].bad(new L.LinkError("stale", "새 입력으로 바뀌었습니다"));
        queue.push({ input, group, ok, bad });
        pump();
      }),
      /** 내용이 바뀌었다: {state, group, blank, list}. group 이 바뀌면 앞의 것을 먼저 보내 되돌리기 단계가 섞이지 않게 한다. */
      changed(b) {
        if (waiting && waiting.group !== b.group) send();
        waiting = b;
        if (!b.group) send();
        else if (!timer) timer = win.setTimeout(send, GATHER_MS);
      },
      stepEnd() { send(); link.ask("state.step_end").catch(() => {}); },
      list(b) { send(); link.ask("state.list", { ...b, seq }).catch(() => {}); },
      key(name) { send(); link.ask("look.key", { key: name }).catch(() => {}); },
    };
    const paint = ({ vars, dark, scale }) => {
      const el = document.documentElement;
      for (const [k, v] of Object.entries(vars && typeof vars === "object" ? vars : {})) if (/^[a-z][a-z-]*$/.test(k) && typeof v === "string") el.style.setProperty(`--${k}`, v);
      el.dataset.theme = dark === true ? "dark" : "light"; // 화면 CSS 가 `:root[data-theme="light"]` 로 갈라 쓸 수 있게
      el.style.colorScheme = el.dataset.theme;
      if (Number.isFinite(scale) && scale > 0) el.style.setProperty("--scale", String(scale));
    };
    const handlers = {
      hello(b) {
        offered = new Set([...(Array.isArray(b.ports) ? b.ports : []), ...(Array.isArray(b.requests) ? b.requests : [])]);
        screen.open?.(app);
        return { format: screen.format, requests: Object.keys(handlers) };
      },
      "state.set": async (b) => {
        win.clearTimeout(timer);
        timer = 0;
        waiting = null; // 앱이 새 내용을 정했다 — 보내지 않은 옛 바뀜은 버린다
        seq = Number.isSafeInteger(b.seq) ? b.seq : seq;
        await screen.set({ state: b.state ?? null, format: b.format, why: b.why });
        const at = document.activeElement; // 앱이 정한 값은 '치던 글'이 아니다 — 아니면 되돌린 뒤 되살리기 키가 이 칸에 갇힌다
        if (textBox(at)) { at.dataset.base = at.value; delete at.dataset.undone; }
      },
      "state.flush": async () => {
        win.clearTimeout(timer);
        timer = 0;
        waiting = null;
        return { ...(await screen.flush()), seq };
      },
      "look.set": (b) => paint(b),
      "look.focus": () => { screen.focus?.(); },
    };
    if (screen.compare) handlers["state.compare"] = (b) => screen.compare(b.other ?? null);
    if (screen.make) handlers["doc.make"] = (b) => screen.make({ title: String(b.title ?? "") });

    function onHello(e) {
      if (e.source !== win.parent || e.data !== "ergo-calc" || !e.ports?.[0]) return;
      win.removeEventListener("message", onHello);
      link = L.createLink(e.ports[0], { handlers, timers: win });
    }
    win.addEventListener("message", onHello);

    // 칸에 '치던 글'이 있나: 초점을 받았거나 확정한 때의 글(dataset.base)과 견준다. 있으면 되돌리기는 그 칸의 것이다.
    const textBox = (el) => !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !["checkbox", "radio", "button"].includes(el.type)));
    const typing = (el, name) => textBox(el) && (el.value !== (el.dataset.base ?? el.value) || (name === "redo" && !!el.dataset.undone));
    document.addEventListener("focusin", (e) => { if (textBox(e.target)) e.target.dataset.base = e.target.value; });
    document.addEventListener("change", (e) => { if (textBox(e.target)) { e.target.dataset.base = e.target.value; delete e.target.dataset.undone; } }, true);
    document.addEventListener("input", (e) => {
      if (!textBox(e.target)) return;
      if (e.inputType === "historyUndo") e.target.dataset.undone = "1";
      else if (e.inputType !== "historyRedo") delete e.target.dataset.undone;
    }, true);

    // 초점이 틀 안이면 이 키들은 앱에 닿지 않는다. 화면이 제 일로 쓴 것(preventDefault)과 글을 고치던 칸의 되돌리기는 넘기지 않는다.
    document.addEventListener("keydown", (e) => {
      if (e.defaultPrevented || !link || e.isComposing) return;
      const k = String(e.key).toLowerCase(), mod = (e.ctrlKey || e.metaKey) && !e.altKey;
      const name = k === "escape" ? "esc" : mod && k === "z" ? (e.shiftKey ? "redo" : "undo") : mod && k === "y" ? "redo" : "";
      if (isBrowserKey(k, mod)) return e.preventDefault();
      if (!name || (name !== "esc" && typing(document.activeElement, name))) return;
      e.preventDefault();
      app.key(name);
    });
    return app;
  }

  const api = { start, GATHER_MS };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.ergoScreen = api;
})(typeof window !== "undefined" ? window : globalThis);
