// 팩에 든 계산기 화면을 격리 틀 하나로 띄우고 인사까지 맡는다(R0768). 주고받는 길은 link.js, 파일·되돌리기는 이 파일이 모른다.
// 약속 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md 2단계 '격리'·3단계. 고전 스크립트: window.padCalcHost, 노드에서는 module.exports.
(function (root) {
  "use strict";
  const L = typeof module === "object" && module.exports ? require("./link.js") : root.padCalcLink;
  /** 틀을 띄운 때부터 인사까지. 화면 스크립트가 처음부터 멈추면 load 도 오지 않으므로 인사 제한(link.js)과 따로 잰다. */
  const OPEN_WAIT_MS = 10000;

  /**
   * 화면 하나를 띄운다.
   * opts: {document, win, screen:{id, title, src}, handlers:{요청: (b) => 답}, lang, onFault(글), onLost(글), makeChannel}
   *  · handlers 는 화면이 앱에 하는 부탁(state.changed·calc.run·look.key …).
   *  · onLost: 열린 화면을 더 못 쓰게 됐다(스스로 다른 쪽으로 옮겨 감·부탁을 쏟아 냄). 이미 닫힌 뒤에 부른다.
   * 돌려주는 것: {el, opened: Promise<{format, requests}>, ask(t, b), can(t), close()}
   */
  function mount({ document, win = root, screen, handlers = {}, lang = "ko", onFault = () => {}, onLost = () => {}, makeChannel = () => new win.MessageChannel() }) {
    const el = document.createElement("iframe");
    el.className = "calc-frame";
    el.setAttribute("sandbox", "allow-scripts");
    el.setAttribute("referrerpolicy", "no-referrer");
    el.setAttribute("title", screen.title);
    el.tabIndex = 0;
    let link = null, loads = 0, closed = false, accepts = new Set(), settle;
    const opened = new Promise((ok, bad) => { settle = { ok, bad }; });
    opened.catch(() => {}); // 부른 쪽이 기다리지 않고 닫아도 '처리 안 된 거절' 이 남지 않게

    const limit = win.setTimeout(() => shut(new L.LinkError("timeout", "화면이 열리지 않습니다")), OPEN_WAIT_MS);
    function shut(why) {
      if (closed) return;
      closed = true;
      win.clearTimeout(limit);
      settle.bad(why);
      link?.close();
      el.remove();
    }
    el.addEventListener("load", async () => {
      if (closed) return;
      loads += 1;
      if (loads > 1) { // 틀 안 문서가 스스로 옮겨 갔다 — 포트를 다시 주지 않는다
        shut(new L.LinkError("failed", "화면이 다른 쪽으로 옮겨 갔습니다"));
        return onLost("계산기 화면이 스스로 다른 쪽으로 옮겨 가서 닫았습니다.");
      }
      const ch = makeChannel();
      link = L.createLink(ch.port1, { handlers, onFault, timers: win, onFlood: () => {
        shut(new L.LinkError("failed", "화면이 부탁을 너무 많이 보냅니다"));
        onLost("계산기 화면이 부탁을 너무 많이 보내 닫았습니다.");
      } });
      // 틀의 출처가 null 이라 대상 출처를 적을 수 없다. 그래서 이 메시지에는 포트만 싣고, 계산 자료는 모두 포트로 보낸다.
      el.contentWindow.postMessage("ergo-calc", "*", [ch.port2]);
      try {
        const hello = await link.ask("hello", { ports: Object.keys(L.APP_PORTS), requests: Object.values(L.APP_PORTS).flat(), screen: screen.id, lang });
        if (!Number.isSafeInteger(hello.format) || hello.format < 1) throw new L.LinkError("bad", "화면이 자료 판을 밝히지 않았습니다");
        accepts = new Set(Array.isArray(hello.requests) ? hello.requests.filter((r) => typeof r === "string") : []);
        win.clearTimeout(limit);
        settle.ok({ format: hello.format, requests: [...accepts] });
      } catch (e) {
        shut(e.code === "timeout" ? new L.LinkError("timeout", "화면이 열리지 않습니다") : e);
      }
    });
    el.src = screen.src;

    return {
      el,
      opened,
      /** 화면이 이 부탁을 받는가(ready.requests). */
      can: (t) => accepts.has(t),
      ask(t, b, wait) {
        if (!link || closed) return Promise.reject(new L.LinkError("closed", "화면이 닫혔습니다"));
        return link.ask(t, b, wait);
      },
      close: () => shut(new L.LinkError("closed", "화면이 닫혔습니다")),
      get closed() { return closed; },
    };
  }

  /** look.set 으로 보내는 색 23개와 글꼴 2개(앱 CSS 변수 이름에서 `--` 를 뗀 것). */
  const LOOK_VARS = Object.freeze(["text", "text-muted", "text-faint", "bg", "card", "input", "menu", "line", "border-strong", "hover", "checked", "plate-mid", "primary", "primary-bg", "primary-ink", "ok-ink", "ok-bg", "warn", "warn-ink", "warn-bg", "error", "error-ink", "error-bg", "font", "font-mono"]);
  /** 지금 앱의 색·글꼴. `el` 은 앱 문서의 뿌리 요소. */
  function look(el, win = root) {
    const css = win.getComputedStyle(el);
    const vars = {};
    for (const k of LOOK_VARS) {
      const v = css.getPropertyValue(`--${k}`).trim();
      if (v) vars[k] = v;
    }
    return { vars, dark: css.colorScheme.split(" ")[0] === "dark", scale: 1 };
  }

  const api = { mount, look, LOOK_VARS };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padCalcHost = api;
})(typeof window !== "undefined" ? window : globalThis);
