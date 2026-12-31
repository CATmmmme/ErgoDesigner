// web/app.js 시험: DOM·IPC·대화상자·창을 흉내 내 node:vm 에서 돌린다(창·빌드 도구 없음).
// 실행: node --test crates/pad-app/tests/web_app.test.js
// 앞 세 시험은 Codex 반대 검토(briefs/p1-app-review.out) 중간 3건의 재현을 고친 뒤 통과하는 시험으로 옮긴 것이다.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
require("../web/ime.js"); // 전역 isImeKeyEvent — Node 쪽에서 직접 불러 쓰는 화면 모듈(calc_ctl.js)이 부른다(vm 안 모듈은 아래 createContext 에 따로 준다)

const SRC = fs.readFileSync(path.join(__dirname, "..", "web", "app.js"), "utf8");
const IME_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "ime.js"), "utf8");
const KINDS_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "kinds.js"), "utf8");
const FILEIO_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "fileio.js"), "utf8");
const NUMSHOW_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "numshow.js"), "utf8");
const SEL_SRC =fs.readFileSync(path.join(__dirname, "..", "web", "selectorview.js"), "utf8");
const NUMPAD_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "numpad.js"), "utf8");
const FIELDS_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "workbench", "fields.js"), "utf8");
const SESSION_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "board", "session.js"), "utf8");
const EMPTYSTART_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "emptystart.js"), "utf8");
const summary = (id, p = null, regions = [], extra = {}) => ({ id, path: p, title: "", regions, results: {}, warnings: [], ...extra });
const region = (id, source = "x", section = "s") => ({ section, id, kind: "math", source });
const settle = () => new Promise((r) => setImmediate(r));
const update = (order, extra = {}) => ({ id: "d1", order, changed: [], results: {}, can_undo: true, can_redo: false, dirty: true, focus: null, ...extra });

// pending: Rust 대기열 흉내(doc_take_pending 이 꺼내 비운다). lateListen: listen 완료를 늦춘다.
// rpc: 명령별 응답(없으면 null). saveTo: 저장 대화상자 응답(기본은 resolveSave 로 푸는 약속).
// withMath: window.padMath(MathLive 패드 프로필)를 가짜 수식칸으로 대신한다. 칸은 값(.value)이 곧 LaTeX 인 El 이고, 사용자가 치는 것은 value 대입으로 흉내 낸다.
// withFrame: window.padFrame 대역(web_frame.test.js) — 있으면 여러 문서를 탭으로 연다.
// withText: { canon, attach(el, canonJson) } — window.padText(ProseMirror 글 편집기)를 대신한다. 편집기는 attach 가 .value·resetHistory 를 단 El 이다(tests/web_text.test.js 가 동봉 ProseMirror 로 만든다).
function boot({ pending = [], lateListen = false, rpc = {}, saveTo, openTo = null, withMath = false, withText = null, withFrame = undefined, withScene3d = undefined, withStyles = undefined, withVirtual = undefined, withCalc = false, embedded = false, withEmptyStart = false } = {}) {
  const elements = {};
  const handlers = {};
  const docListeners = new Map();
  const calls = [];
  const queue = [...pending];
  const state = { saveArgs: [], active: null, replaced: 0, titles: [], destroyed: 0, hidden: 0, shown: 0, closeHandler: null };
  let finishListen;
  let resolveSave;
  const saving = new Promise((r) => (resolveSave = r));
  // boot 는 다른 시험이 글로 잘라 new Function 으로 평가하기도 해(require 없음) 도우미를 createRequire 로 불러온다
  const { guardReadonly } = process.getBuiltinModule("node:module").createRequire(path.join(__dirname, "x.js"))("./common/readonly_guard.cjs");
  class El {
    constructor() {
      this.children = [];
      this.listeners = {};
      this.hidden = false;
      this.className = "";
      this.textContent = "";
      this.value = "";
      this.dataset = {};
      this.style = {}; // 후보 그래프 막대 너비(selectorview.js drawUtilGraph)
      this.attrs = {};
    }
    setAttribute(k, v) {
      this.attrs[k] = String(v);
    }
    removeAttribute(k) {
      delete this.attrs[k];
    }
    getAttribute(k) {
      return k in this.attrs ? this.attrs[k] : null;
    }
    contains(t) { return this === t || this.children.some((c) => c && c.contains && c.contains(t)); } // 진짜 Node.contains (카드 고르기 목록의 포커스 지킴)
    after() {} // ask 의 content 를 본문 아래에 붙이는 호출(스타일 관리자 시험)
    append(...xs) {
      this.children.push(...xs);
    }
    replaceChildren(...xs) {
      state.replaced += 1;
      const before = this.children;
      // 진짜 DocumentFragment 처럼 조각을 주면 안의 자식으로 바꾼다.
      this.children = xs.flatMap((x) => (x.isFragment ? x.children : [x]));
      // 진짜 브라우저처럼 포커스한 요소가 떼이면 focusout 이 난다(떼이는 칸을 행이 아직 편집기로 볼 때의 결함을 잡는다).
      const holds = (el, t) => el === t || el.children.some((c) => holds(c, t));
      const act = state.active;
      if (act && before.some((c) => holds(c, act)) && !this.children.some((c) => holds(c, act))) {
        state.active = null;
        get("regions").listeners.focusout?.({ target: act, relatedTarget: null });
      }
    }
    addEventListener(type, fn) {
      this.listeners[type] = fn;
    }
    remove() { const i = document.body.children.indexOf(this); if (i >= 0) document.body.children.splice(i, 1); } // 숫자 자판 판 떼기(numpad.js)
    // 입력칸이 내는 합성 이벤트는 영역 위임 처리기로 간다(진짜 DOM 에서는 버블링).
    dispatchEvent(e) {
      get("regions").listeners[e.type]?.({ target: this });
    }
    focus() {
      state.active = this;
    }
    // 진짜 blur() 처럼 focusout 을 낸다(수식칸이 Enter 로 닫힐 때 앱이 그 처리기를 거친다).
    blur() {
      if (state.active !== this) return;
      state.active = null;
      get("regions").listeners.focusout?.({ target: this, relatedTarget: null });
    }
  }
  guardReadonly(El);
  const get = (id) => (elements[id] ??= new El());
  const document = {
    getElementById: get,
    createElement: () => new El(),
    body: new El(),
    createDocumentFragment: () => Object.assign(new El(), { isFragment: true }),
    addEventListener: (type, fn, capture = false) => {
      const listeners = docListeners.get(type) || [];
      listeners.push({ fn, capture });
      docListeners.set(type, listeners);
    },
    removeEventListener: (type, fn) => docListeners.set(type, (docListeners.get(type) || []).filter(l => l.fn !== fn)),
    get activeElement() {
      return state.active;
    },
    title: "",
  };
  const fields = [];
  const padMath = withMath
    ? {
        markup: (latex, display) => (display?.wrap ? `<m wrap>${latex}</m>` : `<m>${latex}</m>`),
        field: (mount, options) => {
          const f = new El();
          f.isField = true;
          f.options = options;
          mount(f);
          fields.push(f);
          return f;
        },
      }
    : undefined;
  const texts = [];
  const padText = withText
    ? {
        canon: withText.canon,
        field: (canonJson) => {
          const f = new El();
          f.isText = true;
          withText.attach(f, canonJson);
          texts.push(f);
          return f;
        },
      }
    : undefined;
  // 가짜 타이머: 150 ms 쉼을 시계 없이 시험한다. fire() 가 예약된 것을 모두 울린다(지워진 것은 울리지 않는다).
  const timers = new Map();
  let timerId = 0;
  const toasts = [];
  const context = vm.createContext({
    document,
    isImeKeyEvent: new Function("window", `${IME_SRC}; return window.isImeKeyEvent;`)({}), // index.html 에서 ime.js 가 만드는 전역 함수(조합 중 Enter·Esc 가드)
    Event: class { constructor(type) { this.type = type; } },
    setTimeout: (fn, ms) => (timers.set(++timerId, { fn, ms }), timerId),
    clearTimeout: (id) => timers.delete(id),
    window: {
      padNotify: (text, opts) => toasts.push({ text, level: opts?.level ?? "info" }), // 공용 토스트 대역(notify.js) — 알림 줄은 없다(R0721)
      padHost: embedded ? { embedded: true, hostAvailable: false } : undefined, // ErgoDesigner 탭 안(host.js 가 만드는 것과 같은 꼴, R0714)
      padFrame: withFrame,
      padVirtual: withVirtual,
      padSelector3d: withScene3d, // 3D 도식 모듈 대역(selector_region.test.js)
      padMath,
      PadCalc: withCalc ? require("../web/calc_ctl.js") : undefined, // 계산 제어(P6)
      padStyles: withStyles, // styles.js 대역(문서 스타일 연결 시험)
      padText,
      __TAURI__: {
        core: {
          invoke: async (cmd, args) => {
            // 열기·저장 대화상자는 Rust 명령이다(calls 에는 안 남기고 saveArgs 에 어떤 대화상자가 몇 번 열렸는지만 남긴다).
            if (cmd === "dialog_open_doc") return openTo;
            if (cmd === "dialog_save_doc" || cmd === "dialog_save_pdf") {
              state.saveArgs.push({ cmd, args });
              return saveTo === undefined ? saving : saveTo;
            }
            calls.push({ cmd, args: args === undefined ? args : JSON.parse(JSON.stringify(args)) }); // 다른 영역(realm)의 객체라 deepEqual 이 되도록 복사
            if (cmd === "doc_take_pending") return queue.splice(0);
            if (rpc[cmd]) {
              const r = rpc[cmd](args);
              if (r instanceof Error) throw r;
              return r;
            }
            return null;
          },
        },
        event: {
          listen: (name, fn) => {
            const done = () => {
              handlers[name] = fn;
              return () => {};
            };
            if (!lateListen) return Promise.resolve(done());
            return new Promise((r) => (finishListen = () => r(done())));
          },
        },
        window: {
          getCurrentWindow: () => ({
            setTitle: async (t) => state.titles.push(t),
            destroy: async () => (state.destroyed += 1),
            hide: async () => {
              state.hidden += 1;
              await state.hideGate; // 시험이 늦은 hide 를 흉내 낸다
            },
            show: async () => (state.shown += 1),
            onCloseRequested: async (fn) => {
              state.closeHandler = fn;
              return () => {};
            },
          }),
        },
      },
    },
  });
  vm.runInContext(NUMSHOW_SRC, context); // window.padNumShow(숫자 꼴 한 벌) — selectorview.js 보다 먼저(index.html 순서)
  vm.runInContext(SEL_SRC, context); // window.padSelView — app.js 보다 먼저(index.html 의 스크립트 순서와 같다)
  vm.runInContext(NUMPAD_SRC, context); // window.padNumpad(숫자 자판)
  vm.runInContext(FIELDS_SRC, context); // window.padWbFields(맨 숫자에 단위 덧붙이기 — 영역 카드 칸도 같은 함수, index.html 순서와 같다)
  vm.runInContext(KINDS_SRC, context); // window.padKinds(영역 종류 등록표)
  if (withEmptyStart) vm.runInContext(EMPTYSTART_SRC, context); // window.padEmptyStart(빈 화면 안내 카드, R0746 가6) — index.html 순서와 같다
  vm.runInContext(FILEIO_SRC, context);
  vm.runInContext(SESSION_SRC, context); // window.padBoardSession(편집 순서 가드·판 자동 저장) — app.js 보다 먼저, index.html 순서와 같다
  vm.runInContext(SRC, context);
  const key = (target, k, extra = {}) => {
    const e = { target, key: k, shiftKey: false, isComposing: false, defaultPrevented: false, stopped: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; }, ...extra };
    return e;
  };
  return {
    get,
    calls,
    document,
    queue,
    state,
    resolveSave,
    timers: () => [...timers.values()],
    fire: () => {
      const due = [...timers.values()];
      timers.clear();
      for (const t of due) t.fn();
    },
    finishListen: () => finishListen(),
    notify: () => handlers["doc-pending"]?.({ payload: null }),
    emit: (name, payload) => handlers[name]?.({ payload }), // Rust 이벤트 흉내
    run: (code) => vm.runInContext(code, context), // 화면 안에서 식을 돌린다(종류 등록 대역 등)
    show: (s) => context.show(s),
    fn: (name, ...args) => context[name](...args), // app.js 맨 위 함수를 직접 부른다
    current: () => vm.runInContext("current", context),
    rows: () => get("regions").children,
    row: (id) => vm.runInContext("current", context).rows.get(id),
    cmds: (name) => calls.filter((c) => c.cmd === name),
    toasts, // 낸 알림 전부 {text, level}
    note: () => { const t = toasts.at(-1); return { textContent: t ? t.text : "", className: t?.level === "error" ? "error" : "" }; }, // 마지막 알림(없으면 빈 글)
    fields: () => fields,
    texts: () => texts,
    // 이벤트 흉내: 영역 목록(#regions)과 문서 전체의 처리기를 직접 부른다.
    keyIn: (target, k, extra) => {
      const e = key(target, k, extra);
      get("regions").listeners.keydown(e);
      return e;
    },
    blur: (target) => get("regions").listeners.focusout({ target }),
    // 포커스가 target 으로 옮겨 오거나(focusIn) 다른 곳으로 떠남(leave), 사용자가 침(typed — 값은 먼저 대입한다).
    focusIn: (target) => {
      state.active = target;
      get("regions").listeners.focusin({ target });
    },
    leave: (target) => {
      if (state.active === target) state.active = null;
      get("regions").listeners.focusout({ target, relatedTarget: null });
    },
    typed: (target) => get("regions").listeners.input({ target }),
    click: (target) => get("regions").listeners.click({ target }),
    docKey: (k, extra) => {
      const e = key(null, k, extra);
      // 캡처 처리기가 먼저, 그 안에서 stopPropagation 이 불렸으면 버블 처리기는 받지 못한다(DOM 과 같다)
      for (const { fn, capture } of [...(docListeners.get("keydown") || [])].sort((a, b) => Number(b.capture) - Number(a.capture))) {
        if (e.stopped && !capture) break;
        fn(e);
      }
      return e;
    },
    tool: (id, cls) => vm.runInContext("current", context).rows.get(id).el.children[0].children.find((b) => b.className === cls),
    pick: (label) => get("ask-buttons").children.find((b) => b.textContent === label),
    // 트레이 "끝내기"(Rust 이벤트): 저장 질문·문서 닫기를 끝까지 돈 뒤 창을 없앤다
    quitWindow: async () => handlers["tray-quit"]({ payload: null }),
    closeWindow: async () => {
      const e = { prevented: false, preventDefault() { this.prevented = true; } };
      await state.closeHandler(e);
      return e;
    },
  };
}

// W7-FIO: 실제 파일 모듈과 app.js 를 함께 돌려 연결 시점·승인·늦은 응답을 검증한다.
const fileReply = (writes = [], updates = []) => ({ status: "ok", reads: 1, writes, updates });
const fileWrite = (status = "approval_needed") => ({ region: "r1", path: "out.txt", status, message: "" });
const fileBox = (app, id = "r1") => app.row(id).el.children.find((node) => node.className === "band fileio");
const fileText = (node) => node.textContent + node.children.map(fileText).join("");

test("저장 대화상자를 기다리는 동안 다른 문서가 와도 처음 문서를 저장한다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1"));
  const saving = app.get("save").onclick();
  app.queue.push({ opened: summary("d2", "C:/B.odpad") });
  app.notify();
  await settle();
  assert.equal(app.current().id, "d2");
  assert.equal(app.cmds("doc_close").length, 0, "저장 중인 문서는 저장이 끝나기 전에 닫지 않는다");
  app.resolveSave("C:/A.odpad");
  await saving;
  const saveAs = app.calls.find((c) => c.cmd === "doc_save_as");
  assert.equal(saveAs.args.id, "d1");
  assert.equal(saveAs.args.path, "C:/A.odpad");
  assert.equal(app.current().id, "d2", "저장이 끝나도 화면은 지금 보는 문서 그대로");
  await settle();
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d1"], "저장이 끝난 뒤에 처음 문서를 닫는다");
});

test("웹이 구독을 마치기 전에 쌓인 열기 요청도 구독이 끝난 뒤 꺼내 보인다", async () => {
  const app = boot({ lateListen: true, pending: [{ opened: summary("d2", "C:/B.odpad") }, { error: "열 수 없음" }] });
  await settle();
  assert.equal(app.calls.some((c) => c.cmd === "doc_take_pending"), false, "구독이 끝나기 전에는 꺼내지 않는다");
  assert.equal(app.current(), null);
  app.finishListen();
  await settle();
  assert.equal(app.current().id, "d2");
  assert.equal(app.note().textContent, "열 수 없음", "실패한 열기의 오류도 보인다");
  assert.equal(app.note().className, "error");

  app.queue.push({ opened: summary("d3") });
  app.notify();
  await settle();
  assert.equal(app.current().id, "d3", "구독 뒤 알림으로도 가져온다");
});

test("영역이 아주 많아도 표시되고 그리다 실패하면 이전 문서가 그대로다", async () => {
  const app = boot();
  await settle();
  app.show(summary("old", "C:/old.odpad", [region("r1")]));
  app.show(summary("big", "C:/big.odpad", Array.from({ length: 150000 }, (_, i) => region(`r${i}`))));
  assert.equal(app.current().id, "big");
  assert.equal(app.get("regions").children.length, 150000);

  app.show(summary("old2", "C:/old2.odpad", [region("r1")]));
  assert.throws(() => app.show(summary("broken", "C:/broken.odpad", [region("r1"), null])), { name: "TypeError" });
  assert.equal(app.current().id, "old2", "실패한 표시는 current 를 바꾸지 않는다");
  assert.match(app.state.titles.at(-1), /old2.odpad/);
  assert.equal(app.get("regions").children.length, 1);
});

test("Enter 확정은 doc_apply 한 번이고 이어진 blur 가 다시 보내지 않는다", async () => {
  const app = boot({ rpc: { doc_apply: () => update(["r1"], { changed: [region("r1", "y")], results: { r1: { text: "5000 mm" } } }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  const input = app.row("r1").input;
  input.value = "y";
  const e = app.keyIn(input, "Enter");
  assert.equal(e.defaultPrevented, true, "Enter 는 줄바꿈 대신 확정");
  app.blur(input); // 응답 전에 blur 가 와도
  await settle();
  const applies = app.cmds("doc_apply");
  assert.equal(applies.length, 1);
  assert.deepEqual(applies[0].args, { id: "d1", op: { op: "set_source", region: "r1", source: "y" } });
  assert.equal(app.row("r1").view.source, "y");
  assert.equal(app.row("r1").out.textContent, "5000 mm", "결과는 영역 옆에");
  assert.match(app.state.titles.at(-1), /^● .*a\.odpad/, "창 제목에 저장 안 함 표시와 파일 이름(탭 줄 표시는 browser_smoke 가 본다)");

  // 바뀐 게 없으면 Enter·blur 모두 보내지 않는다. Shift+Enter·한글 조합 중 Enter 도 확정이 아니다.
  app.blur(input);
  app.keyIn(input, "Enter");
  input.value = "z";
  assert.equal(app.keyIn(input, "Enter", { shiftKey: true }).defaultPrevented, false);
  assert.equal(app.keyIn(input, "Enter", { isComposing: true }).defaultPrevented, false);
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1);
  app.blur(input); // 이제 blur 로 확정
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
});

test("미확정 입력 중 Ctrl+Z 는 IPC 를 부르지 않고, 없으면 Rust undo/redo 를 부른다", async () => {
  const app = boot({ rpc: { doc_undo: () => update(["r1"]), doc_redo: () => update(["r1"]) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  const input = app.row("r1").input;
  input.focus();
  input.value = "치는 중"; // 확정 안 된 글
  const pending = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(pending.defaultPrevented, false, "입력 자체의 되돌리기에 맡긴다");
  assert.equal(app.calls.filter((c) => c.cmd.startsWith("doc_") && c.cmd !== "doc_take_pending").length, 0, "IPC 없음");

  input.value = "x"; // 확정된 글과 같다 = 미확정 글 없음
  assert.equal(app.docKey("z", { ctrlKey: true }).defaultPrevented, true);
  await settle();
  assert.equal(app.cmds("doc_undo").length, 1);
  app.docKey("y", { ctrlKey: true });
  app.docKey("z", { ctrlKey: true, shiftKey: true });
  await settle();
  assert.equal(app.cmds("doc_redo").length, 2);
  app.docKey("z"); // Ctrl 없이는 아무 일도 없다
  await settle();
  assert.equal(app.cmds("doc_undo").length, 1);
  assert.equal(app.cmds("doc_apply").length, 0);
});

test("복구 질문: 복구는 doc_recover 로 열고 버림은 doc_discard 로 지운다", async () => {
  const q = { journal: "C:/a.odpad.journal", path: "C:/a.odpad", applied: 3, warnings: [] };
  const app = boot({
    pending: [{ recover: q }],
    rpc: { doc_recover: () => summary("d5", "C:/a.odpad", [region("r1")], { dirty: true, warnings: ["3개 복구"] }) },
  });
  await settle();
  assert.equal(app.get("ask").hidden, false, "앱 안 질문이 뜬다");
  assert.match(app.get("ask-text").textContent, /3개/);
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["복구", "버림"]);
  assert.equal(app.current(), null, "답하기 전에는 열지 않는다");
  app.pick("복구").onclick();
  await settle();
  assert.deepEqual(app.cmds("doc_recover")[0].args, { journal: q.journal });
  assert.equal(app.get("ask").hidden, true);
  assert.equal(app.current().id, "d5");
  assert.match(app.state.titles.at(-1), /^● /, "복구한 문서는 저장 안 함");
  assert.equal(app.note().textContent, "3개 복구", "복구 경고를 보인다");

  const app2 = boot({
    pending: [{ recover: q }],
    rpc: { doc_discard: () => summary("d6", "C:/a.odpad", [region("r1")]) },
  });
  await settle();
  app2.pick("버림").onclick();
  await settle();
  assert.deepEqual(app2.cmds("doc_discard")[0].args, { journal: q.journal });
  assert.equal(app2.cmds("doc_recover").length, 0);
  assert.equal(app2.current().id, "d6", "버린 뒤에는 저장본이 열린다");

  // 경로 없는 새 문서의 저널은 discard 가 null 을 돌려준다: 아무 문서도 열리지 않는다.
  const app3 = boot({ pending: [{ recover: { ...q, path: null } }] });
  await settle();
  assert.match(app3.get("ask-text").textContent, /저장 안 한 새 계산서/);
  app3.pick("버림").onclick();
  await settle();
  assert.equal(app3.current(), null);
});

test("복구 질문: 편집 수가 0 이거나 없으면 개수 없이 묻는다(복구한 뒤 저널은 바탕이 합쳐져 op 가 0개다)", async () => {
  for (const extra of [{ applied: 0 }, {}]) {
    const q = { journal: "C:/a.odpad.journal", path: "C:/a.odpad", warnings: [], ...extra };
    const app = boot({ pending: [{ recover: q }] });
    await settle();
    const text = app.get("ask-text").textContent;
    assert.match(text, /저장 안 한 편집이 남아 있습니다.*복구할까요\?/s);
    assert.doesNotMatch(text, /0개|undefined/);
  }
});

test("열기가 복구 질문을 돌려주면 같은 질문을 띄우고 복구하면 그 문서를 보인다", async () => {
  const q = { journal: "C:/b.odpad.journal", path: "C:/b.odpad", broken: "머리 줄이 끊겼습니다" };
  const app = boot({ openTo: "C:/b.odpad", rpc: { doc_open: () => ({ recover: q }), doc_recover: () => summary("d7", "C:/b.odpad", [], { dirty: true }) } });
  await settle();
  app.get("open").onclick();
  await settle();
  assert.deepEqual(app.cmds("doc_open")[0].args, { path: "C:/b.odpad" });
  assert.match(app.get("ask-text").textContent, /읽을 수 없습니다/);
  assert.equal(app.current(), null);
  app.pick("복구").onclick();
  await settle();
  assert.equal(app.current().id, "d7");
});

test("열기 대화상자가 {path, notice} 를 주면(폰: 같은 내용의 문서가 이미 있음) 그 문서를 열고 알림을 띄운다", async () => {
  const app = boot({ openTo: { path: "C:/b.odpad", notice: "이미 있는 'b.odpad' 을 열었어요" }, rpc: { doc_open: () => summary("d8", "C:/b.odpad", []) } });
  await settle();
  app.get("open").onclick();
  await settle();
  assert.deepEqual(app.cmds("doc_open")[0].args, { path: "C:/b.odpad" }); // 웹은 경로 글만 넘긴다
  assert.equal(app.current().id, "d8");
  assert.match(app.note().textContent, /이미 있는 .b.odpad. 을 열었어요/);
});

test("저장 안 한 문서를 떠날 때 저장/버림/취소를 묻는다", async () => {
  // 취소: 아무 명령도 부르지 않는다.
  let app = boot({ rpc: { doc_new: () => summary("d2") } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  app.get("new").onclick();
  await settle();
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
  app.pick("취소").onclick();
  await settle();
  assert.equal(app.cmds("doc_new").length, 0);
  assert.equal(app.current().id, "d1");

  // 버림: 새 문서로 가고 옛 문서를 닫는다(저널 삭제).
  app = boot({ rpc: { doc_new: () => summary("d2") } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  app.get("new").onclick();
  await settle();
  app.pick("버림").onclick();
  await settle();
  assert.equal(app.current().id, "d2");
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d1"]);
  assert.equal(app.cmds("doc_save").length, 0);

  // 저장: 저장한 뒤에 간다.
  app = boot({ rpc: { doc_new: () => summary("d2"), doc_save: () => summary("d1", "C:/a.odpad", [], { dirty: false }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  app.get("new").onclick();
  await settle();
  app.pick("저장").onclick();
  await settle();
  assert.equal(app.cmds("doc_save").length, 1);
  assert.equal(app.current().id, "d2");

  // 깨끗한 문서는 묻지 않는다.
  app = boot({ rpc: { doc_new: () => summary("d2") } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  app.get("new").onclick();
  await settle();
  assert.equal(app.current().id, "d2");
  assert.equal(app.get("ask-buttons").children.length, 0);
});

test("트레이 끝내기: 저장 안 한 변경이 있으면 묻고 취소하면 앱이 남는다", async () => {
  let app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  let closing = app.quitWindow();
  await settle();
  assert.equal(app.state.destroyed, 0, "묻는 동안 닫히지 않는다");
  app.pick("취소").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0);

  closing = app.quitWindow();
  await settle();
  app.pick("버림").onclick();
  await closing;
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d1"]);
  assert.equal(app.state.destroyed, 1);

  // 깨끗하면 묻지 않고 문서를 닫은 뒤 창을 닫는다.
  app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  await app.quitWindow();
  assert.equal(app.cmds("doc_close").length, 1);
  assert.equal(app.state.destroyed, 1);
});

test("트레이: 창 닫기(X)는 앱을 끄지 않고 숨기기만 한다 — 저장 질문·문서 닫기 없이 편집 내용이 그대로다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  const e = await app.closeWindow();
  await settle();
  assert.equal(e.prevented, true);
  assert.equal(app.state.hidden, 1);
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0);
  assert.equal(app.get("ask-buttons").children.length, 0, "묻지 않는다");
  assert.equal(app.current().id, "d1");
  assert.equal(app.state.shown, 0, "방해받지 않으면 다시 보이지 않는다");
});

test("묶음 트레이: 창을 숨긴 뒤 Rust 에 tray_sync 를 한 번 알린다(런처 메뉴의 보임/숨김 표시)", async () => {
  const app = boot();
  await settle();
  const before = app.cmds("tray_sync").length;
  await app.closeWindow();
  await settle();
  assert.equal(app.cmds("tray_sync").length - before, 1);
});

test("트레이: 숨기는 사이 창을 다시 보이라는 요청(app-activate)이 오면 늦은 hide 가 창을 가린 채 두지 않는다", async () => {
  const app = boot();
  await settle();
  let release;
  app.state.hideGate = new Promise((r) => (release = r));
  const closing = app.closeWindow();
  await settle();
  app.emit("app-activate", null);
  release();
  await closing;
  assert.equal(app.state.hidden, 1);
  assert.equal(app.state.shown, 1);
});

test("트레이: 숨은 창에서 끝내기를 시작해 저장 질문이 뜨면 창을 보이고, 그 사이 창을 다시 부르면 끝내지 않는다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  const quitting = app.quitWindow();
  await settle();
  assert.ok(app.cmds("reveal_main").length >= 1, "질문이 숨은 창에서 안 보이면 안 된다");
  assert.equal(app.cmds("reveal_main").length, 1, "질문 하나에 한 번");
  app.emit("app-activate", null);
  app.pick("버림").onclick();
  await quitting;
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0, "문서도 닫지 않는다");
});

test("트레이: 끝내기 질문 대기 중 X 로 숨긴 뒤 '끝내기'를 다시 누르면 새 흐름 없이 그 질문이 있는 창을 보인다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  const quitting = app.quitWindow();
  await settle();
  const before = app.cmds("reveal_main").length;
  await app.closeWindow(); // 질문이 떠 있는 채 X 로 숨김
  await app.quitWindow(); // 트레이 '끝내기' 재선택
  assert.ok(app.cmds("reveal_main").length > before, "숨은 질문을 보여야 한다");
  app.pick("버림").onclick();
  await quitting;
  assert.equal(app.state.destroyed, 1);
});

test("트레이: 숨은 창에서 끝내기 중 입력 확정이 실패하면 오류 글을 쓰기 전에 창을 보인다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: () => new Error("수식을 패드 글로 바꾸지 못했습니다: 목록 밖") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  app.typed(row.field);
  await app.quitWindow();
  assert.equal(app.note().className, "error");
  assert.ok(app.cmds("reveal_main").length >= 1, "오류가 숨은 창에 갇히면 안 된다");
  assert.equal(app.state.destroyed, 0);
});

test("트레이: 늦은 hide 응답은 마지막 요청이 보이기일 때만 창을 되돌린다 — 마지막이 X 면 숨긴 채 둔다", async () => {
  const app = boot();
  await settle();
  let release;
  app.state.hideGate = new Promise((r) => (release = r));
  const first = app.closeWindow(); // X1: 응답 지연
  await settle();
  app.emit("app-activate", null);
  app.state.hideGate = undefined;
  await app.closeWindow(); // X2: 바로 숨김
  release();
  await first;
  assert.equal(app.state.hidden, 2);
  assert.equal(app.state.shown, 0, "마지막 요청이 숨김이면 늦은 응답이 창을 되살리지 않는다");
});

test("트레이: 깨끗하면 끝내기는 숨은 창을 보이지 않고 문서를 닫은 뒤 창을 없앤다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  await app.quitWindow();
  assert.equal(app.state.shown, 0);
  assert.equal(app.cmds("reveal_main").length, 0, "저장할 것이 없으면 창을 보이지 않고 끝난다");
  assert.equal(app.cmds("doc_close").length, 1);
  assert.equal(app.state.destroyed, 1);
});

test("영역 단추: 뒤에 넣기·지우기·위/아래 이동은 같은 구역 안에서 doc_apply 로 간다", async () => {
  const app = boot({ rpc: { doc_apply: () => update(["r1", "r2", "r3", "q1"]) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1"), region("r2"), region("r3"), region("q1", "x", "other")]));
  const ops = () => app.cmds("doc_apply").map((c) => c.args.op);
  app.click(app.tool("r1", "add"));
  app.click(app.tool("r2", "del"));
  app.click(app.tool("r1", "down"));
  app.click(app.tool("r3", "up"));
  app.click(app.tool("r2", "up"));
  app.click(app.tool("r1", "up")); // 맨 위는 올릴 데가 없다
  app.click(app.tool("r3", "down")); // 구역 맨 끝은 내릴 데가 없다
  app.click(app.tool("q1", "down")); // 다른 구역의 유일한 영역
  await settle();
  assert.deepEqual(ops(), [
    { op: "insert_region", after: "r1" },
    { op: "delete_region", region: "r2" },
    { op: "move_region", region: "r1", after: "r2" },
    { op: "move_region", region: "r3", after: "r1" },
    { op: "move_region", region: "r2", after: null },
  ]);
  app.get("add").onclick();
  await settle();
  assert.deepEqual(ops().at(-1), { op: "insert_region", after: "q1" }, "문서 끝에 추가");
});

test("응답은 바뀐 영역만 고치고 순서가 그대로면 행을 다시 붙이지 않는다", async () => {
  let reply;
  const app = boot({ rpc: { doc_apply: () => reply } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1"), region("r2")]));
  const [first, second] = [app.row("r1"), app.row("r2")];
  const before = app.state.replaced;
  reply = update(["r1", "r2"], { changed: [region("r2", "새")], results: { r2: { error: "정의 없음", origin: "r1" } } });
  app.click(app.tool("r2", "up"));
  await settle();
  assert.equal(app.state.replaced, before, "순서가 그대로면 목록을 다시 만들지 않는다");
  assert.equal(app.row("r1"), first);
  assert.equal(app.row("r2"), second, "행 객체는 유지");
  assert.equal(second.input.value, "새");
  assert.equal(second.out.className, "result error", "오류는 빨간 글");
  assert.match(second.out.textContent, /정의 없음.*원인 영역 r1/);

  // 삽입(새 행 + 포커스) · 이동(순서 바뀜) · 삭제.
  reply = update(["r1", "r3", "r2"], { changed: [region("r3", "")], results: { r2: null }, focus: "r3" });
  app.click(app.tool("r1", "add"));
  await settle();
  assert.deepEqual(app.rows().map((el) => el), [first.el, app.row("r3").el, second.el]);
  assert.equal(app.state.active, app.row("r3").input, "새 영역에 포커스");
  assert.equal(second.out.textContent, "");
  reply = update(["r1", "r2"]);
  app.click(app.tool("r3", "del"));
  await settle();
  assert.equal(app.rows().length, 2);
  assert.equal(app.current().rows.has("r3"), false);
});

test("편집이 실패하면 오류를 보이고 같은 글을 다시 확정할 수 있다", async () => {
  let fail = true;
  const app = boot({ rpc: { doc_apply: () => (fail ? new Error("저널에 쓰지 못해 편집을 취소했습니다: 디스크 오류") : update(["r1"], { changed: [region("r1", "y")] })) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")]));
  const input = app.row("r1").input;
  input.value = "y";
  app.keyIn(input, "Enter");
  await settle();
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /저널에 쓰지 못해/);
  assert.equal(app.row("r1").view.source, "x", "문서는 그대로");
  assert.equal(input.value, "y", "친 글은 남아 다시 확정할 수 있다");
  fail = false;
  app.keyIn(input, "Enter");
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
  assert.equal(app.row("r1").view.source, "y");
  assert.equal(app.toasts.length, 1, "다시 확정이 성공해도 새 알림은 없다(앞 오류 알림은 사용자가 닫는다)");
});

test("수식이 아닌 영역도 옮기고 지울 수 있다(입력칸 없음)", async () => {
  const app = boot({ rpc: { doc_apply: () => update(["r1", "t1"]) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1"), { section: "s", id: "t1", kind: "text", source: "" }]));
  assert.equal(app.row("t1").input, null);
  app.click(app.tool("t1", "del"));
  await settle();
  assert.deepEqual(app.cmds("doc_apply")[0].args.op, { op: "delete_region", region: "t1" });
});

// 아래는 Codex 반대 검토 1차(briefs/p1-edit-review.out) 5건의 재현을 고친 뒤 통과하는 시험으로 옮긴 것이다.
test("떠나기 전에 Enter·blur 전 입력을 확정하고, 확정되어 저장 안 함이 되면 묻는다(외부 열기·창 닫기)", async () => {
  const rpc = { doc_apply: () => update(["r1"], { changed: [region("r1", "draft")] }) };
  const app = boot({ rpc });
  await settle();
  app.show(summary("d1", "C:/A.odpad", [region("r1", "x")]));
  app.row("r1").input.value = "draft"; // Enter·blur 없음
  app.queue.push({ opened: summary("d2", "C:/B.odpad") });
  app.notify();
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1, "입력을 먼저 확정한다");
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
  assert.equal(app.current().id, "d1");
  assert.equal(app.cmds("doc_close").length, 0);
  app.pick("취소").onclick();
  await settle();
  assert.equal(app.current().id, "d1");
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d2"], "새로 열린 문서만 닫는다");

  const win = boot({ rpc });
  await settle();
  win.show(summary("d1", "C:/A.odpad", [region("r1", "x")]));
  win.row("r1").input.value = "draft";
  const closing = win.quitWindow();
  await settle();
  assert.equal(win.cmds("doc_apply").length, 1);
  assert.equal(win.state.destroyed, 0, "묻는 동안 창은 그대로");
  assert.equal(win.get("ask-buttons").children.length, 3);
  win.pick("취소").onclick();
  await closing;
  assert.equal(win.state.destroyed, 0);
});

test("같은 영역의 연속 확정 응답이 더 최근 입력을 덮지 않는다", async () => {
  const done = [];
  const app = boot({ rpc: { doc_apply: () => new Promise((r) => done.push(r)) } });
  await settle();
  app.show(summary("d1", "C:/A.odpad", [region("r1", "x")]));
  const input = app.row("r1").input;
  input.value = "y";
  app.keyIn(input, "Enter");
  await settle();
  input.value = "z";
  app.keyIn(input, "Enter");
  input.value = "draft";
  done[0](update(["r1"], { changed: [region("r1", "y")] }));
  await settle();
  assert.equal(input.value, "draft", "옛 응답은 입력칸을 건드리지 않는다");
  done[1](update(["r1"], { changed: [region("r1", "z")] }));
  await settle();
  assert.equal(input.value, "draft", "마지막 응답도 그 뒤 더 친 글을 덮지 않는다");
  assert.equal(app.row("r1").view.source, "z");
  assert.equal(app.row("r1").inflight, 0);
});

test("이탈 직전 확정이 실패하면 떠나지 않고 오류와 입력 글을 남긴다", async () => {
  const app = boot({ rpc: { doc_apply: () => new Error("journal denied"), doc_new: () => summary("d2") } });
  await settle();
  app.show(summary("d1", "C:/A.odpad", [region("r1", "x")]));
  app.row("r1").input.value = "draft";
  app.blur(app.row("r1").input);
  await app.get("new").onclick();
  await settle();
  assert.equal(app.current().id, "d1");
  assert.equal(app.cmds("doc_new").length, 0);
  assert.equal(app.cmds("doc_close").length, 0);
  assert.equal(app.row("r1").input.value, "draft");
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /journal denied/);
});

test("복구 질문 중에는 Ctrl+Z 가 앞 문서를 바꾸지 않고, 그 사이 바뀌었으면 복구 전에 다시 묻는다", async () => {
  const q = { journal: "C:/B.odpad.journal", path: "C:/B.odpad", applied: 1, warnings: [] };
  const rpc = {
    doc_open: () => ({ recover: q }),
    doc_recover: () => summary("d2", q.path, [], { dirty: true }),
    doc_undo: () => update(["r1"], { changed: [region("r1", "unsaved undo")] }),
    doc_apply: () => update(["r1"]),
  };
  const open = async () => {
    const app = boot({ openTo: q.path, rpc });
    await settle();
    app.show(summary("d1", "C:/A.odpad", [region("r1", "saved")], { can_undo: true }));
    const opening = app.get("open").onclick();
    await settle();
    return { app, opening };
  };

  let { app, opening } = await open();
  app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(app.cmds("doc_undo").length, 0, "질문에 답하기 전 단축키는 문서를 바꾸지 않는다");
  app.pick("복구").onclick();
  await opening;
  await settle();
  assert.equal(app.current().id, "d2");
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d1"]);

  // 단축키 말고 다른 길로 앞 문서가 바뀐 경우: 복구하기 전에 저장/버림/취소를 묻는다.
  ({ app, opening } = await open());
  app.click(app.tool("r1", "add"));
  await settle();
  assert.equal(app.current().dirty, true);
  app.pick("복구").onclick();
  await settle();
  assert.equal(app.cmds("doc_recover").length, 0);
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
  app.pick("취소").onclick();
  await opening;
  await settle();
  assert.equal(app.current().id, "d1");
  assert.equal(app.cmds("doc_recover").length, 0, "취소하면 저널은 그대로");
  assert.equal(app.cmds("doc_close").length, 0);
});

test("창 닫기에서 저장이 실패하면 창을 닫지 않고 오류를 보인다", async () => {
  let fail = true;
  const app = boot({ rpc: { doc_save: () => (fail ? new Error("save denied") : summary("d1", "C:/A.odpad", [], { dirty: false })) } });
  await settle();
  app.show(summary("d1", "C:/A.odpad", [region("r1", "unsaved")], { dirty: true }));
  let closing = app.quitWindow();
  await settle();
  app.pick("저장").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0);
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /save denied/);

  fail = false; // 다시 시도하면 닫힌다
  closing = app.quitWindow();
  await settle();
  app.pick("저장").onclick();
  await closing;
  assert.equal(app.state.destroyed, 1);
});

// 아래 두 시험은 Codex 2차 반대 검토(briefs/p1-edit-review2.out) 회귀 2건의 재현을 고친 뒤 통과하는 시험으로 옮긴 것이다.
test("Undo 응답을 기다리는 동안 확정한 입력을 undo 응답이 덮지 않고 옛값을 다시 보내지 않는다", async () => {
  let finishUndo;
  const app = boot({
    rpc: {
      doc_undo: () => new Promise((r) => (finishUndo = r)),
      doc_apply: ({ op }) => update(["r1"], { changed: [region("r1", op.source)] }),
    },
  });
  await settle();
  app.show(summary("d1", "C:/A.odpad", [region("r1", "2")], { can_undo: true }));
  app.docKey("z", { ctrlKey: true });
  await settle();
  const input = app.row("r1").input;
  input.value = "3";
  app.keyIn(input, "Enter");
  finishUndo(update(["r1"], { changed: [region("r1", "1")] }));
  await settle();
  assert.equal(input.value, "3", "응답 전에 확정한 글이 남는다");
  assert.equal(app.row("r1").view.source, "3");
  app.blur(input);
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.source), ["3"], "옛값 1 을 새 편집으로 보내지 않는다");
});

test("떠나기 질문에 버림으로 답한 문서는 복구 질문 뒤 다시 묻지 않고, 새 변경이 생기면 다시 묻는다", async () => {
  const q = { journal: "C:/B.odpad.journal", path: "C:/B.odpad", applied: 1, warnings: [] };
  const boot2 = async () => {
    const app = boot({ openTo: q.path, rpc: { doc_open: () => ({ recover: q }), doc_recover: () => summary("d2", q.path, [], { dirty: true }), doc_apply: () => update(["r1"]) } });
    await settle();
    app.show(summary("d1", "C:/A.odpad", [region("r1")], { dirty: true }));
    app.get("open").onclick();
    await settle();
    return app;
  };
  const app = await boot2();
  app.pick("버림").onclick();
  await settle();
  app.pick("복구").onclick();
  await settle();
  assert.equal(app.current().id, "d2", "복구 뒤 바로 이동");
  assert.equal(app.cmds("doc_recover").length, 1);
  assert.equal(app.get("ask").hidden, true, "저장 질문을 되풀이하지 않는다");

  // 버림으로 답한 뒤 질문 중 새 변경이 생기면(앞 문서가 바뀌면) 복구 전에 다시 묻는다.
  const again = await boot2();
  again.pick("버림").onclick();
  await settle();
  again.click(again.tool("r1", "add"));
  await settle();
  again.pick("복구").onclick();
  await settle();
  assert.equal(again.cmds("doc_recover").length, 0);
  assert.deepEqual(again.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
});

// ---- 편집 화면 2단계: 수식 영역 MathLive(가짜 수식칸). 수식칸의 값(.value)은 LaTeX, 정본은 패드 글이다. ----
const mview = (id, source, latex) => ({ section: "s", id, kind: "math", source, latex });
const rpcs = (extra = {}) => ({
  doc_latex_to_text: ({ latex }) => `T(${latex})`, // 변환기 흉내: 패드 글은 T(LaTeX)
  doc_apply: (a) => update(["r1"], { changed: [mview("r1", a.op.source, "L" + a.op.source)] }),
  ...extra,
});
const ipc = (app) => app.calls.filter((c) => c.cmd.startsWith("doc_") && c.cmd !== "doc_take_pending");

test("수식 영역: 포커스 없으면 정적 렌더, 포커스하면 수식칸, 바꾼 게 없으면 떠나도 IPC 가 없다", async () => {
  const app = boot({ withMath: true });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "F := m a", "F=ma"), mview("r2", "", "")]));
  const row = app.row("r1");
  assert.equal(row.mode, "static");
  assert.equal(row.stat.innerHTML, "<m>F=ma</m>", "포커스 없는 영역은 정적 마크업");
  assert.equal(row.body.children[0], row.stat);
  assert.equal(row.input, null, "글 입력칸은 원문 보기 때만");
  assert.match(app.row("r2").stat.textContent, /눌러서 입력/, "빈 식도 누를 자리가 있다");
  assert.equal(app.fields().length, 0, "수식칸은 포커스한 영역에만");

  app.focusIn(row.stat);
  assert.equal(row.mode, "field");
  assert.equal(app.fields().length, 1);
  assert.equal(row.field.value, "F=ma");
  assert.equal(row.body.children[0], row.field);
  assert.equal(app.state.active, row.field, "수식칸에 포커스");
  app.leave(row.field);
  assert.equal(row.mode, "static", "포커스를 잃으면 다시 정적");
  assert.equal(ipc(app).length, 0);

  app.focusIn(row.stat);
  assert.equal(app.fields().length, 2, "포커스마다 새 수식칸(MathLive 안쪽 되돌리기 기록을 비운다)");
  assert.notEqual(row.field, app.fields()[0]);
});

test("키워드 숨김 영역은 정적 렌더에 latex_shown 을, 수식칸에는 편집용 latex 를 쓴다(S7)", async () => {
  const app = boot({ withMath: true });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [{ ...mview("r1", "x -> solve", "x \\to solve"), latex_shown: "x\\scriptstyle\\to", label: "x -> solve" }]));
  const row = app.row("r1");
  assert.equal(row.stat.innerHTML, "<m>x\\scriptstyle\\to</m>", "접은 식을 그린다");
  assert.match(row.stat.attrs["aria-label"], /x -> solve/, "낭독 이름에는 키워드가 남는다");
  app.focusIn(row.stat);
  assert.equal(row.field.value, "x \\to solve", "편집 중에는 키워드가 보인다");
});

test("수식 표시 상태(줄나눔·라벨)는 영역마다 수식칸과 정적 렌더가 나눠 쓰고 복사는 앱의 변환 호출을 쓴다(X7b)", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "a", "a"), mview("r2", "b", "b")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  assert.equal(row.field.options.display, row.mathDisplay, "수식칸이 영역의 표시 상태를 받는다");
  assert.notEqual(row.mathDisplay, app.row("r2").mathDisplay, "영역마다 따로");
  assert.equal(await row.field.options.getSource("a+b"), "T(a+b)", "복사 변환은 앱의 doc_latex_to_text 호출");
  row.mathDisplay.wrap = true; // 편집기에서 줄나눔을 켠 것처럼
  row.field.value = "a";
  app.keyIn(row.field, "Escape");
  assert.match(row.stat.innerHTML, /^<m wrap>/, "정적 렌더로 돌아와도 표시 상태가 이어진다");
});

test("수식칸 확정 한 번 = 변환 한 번 + doc_apply(set_source) 한 번이고 이어진 blur 가 다시 보내지 않는다", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "a+b";
  const e = app.keyIn(row.field, "Enter");
  assert.equal(e.defaultPrevented, true);
  assert.equal(e.stopped, true, "MathLive 가 Enter 를 또 처리하지 않게");
  assert.equal(app.state.active, null, "Enter 는 수식칸을 닫는다");
  await settle();
  assert.deepEqual(ipc(app).map((c) => c.cmd), ["doc_latex_to_text", "doc_apply"]);
  assert.deepEqual(ipc(app)[0].args, { latex: "a+b" });
  assert.deepEqual(ipc(app)[1].args, { id: "d1", op: { op: "set_source", region: "r1", source: "T(a+b)" } });
  assert.equal(row.view.source, "T(a+b)");
  assert.equal(row.mode, "static", "응답이 오면 정적 렌더로");
  assert.equal(row.stat.innerHTML, "<m>LT(a+b)</m>", "Rust 가 돌려준 latex 로 다시 그린다");

  // blur 로 확정(Enter 없이)해도 한 번.
  app.focusIn(row.stat);
  row.field.value = "c";
  app.leave(row.field);
  app.blur(row.field); // 겹친 focusout 도 다시 보내지 않는다
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
  assert.equal(app.cmds("doc_latex_to_text").length, 2);
});

test("LaTeX 가 패드 글로 안 바뀌면 확정하지 않고 빨간 밑줄과 오류 글을 남기며 입력은 그대로다", async () => {
  let ok = false;
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: ({ latex }) => (ok ? `T(${latex})` : new Error("수식을 패드 글로 바꾸지 못했습니다: 목록 밖")), doc_new: () => summary("d2") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  app.keyIn(row.field, "Enter");
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0, "변환 실패면 문서에 보내지 않는다");
  assert.equal(row.field.value, "bad", "입력을 잃지 않는다");
  assert.equal(row.mode, "field", "닫히지 않고 고칠 수 있다");
  assert.equal(row.field.className, "bad", "빨간 밑줄");
  assert.equal(row.note.hidden, false);
  assert.match(row.note.textContent, /목록 밖/);
  assert.equal(row.inflight, 0);
  assert.equal(app.note().className, "error");

  await app.get("new").onclick(); // 떠나기 전 확정이 안 되면 떠나지 않는다
  await settle();
  assert.equal(app.cmds("doc_new").length, 0);
  assert.equal(app.current().id, "d1");

  row.field.value = "good";
  app.typed(row.field);
  assert.equal(row.field.className, "", "고치기 시작하면 밑줄을 지운다");
  assert.equal(row.note.hidden, true);
  ok = true;
  app.keyIn(row.field, "Enter");
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1);
  assert.equal(row.view.source, "T(good)");
});

test("Esc: 정상 수식은 Enter 처럼 확정하고 닫는다(입력을 말없이 잃지 않는다) — Codex 1차 1번", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_new: () => summary("d2") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "x+1";
  const e = app.keyIn(row.field, "Escape");
  assert.equal(e.defaultPrevented, true);
  assert.equal(e.stopped, true);
  assert.equal(app.state.active, null, "Esc 는 수식칸을 닫는다");
  await settle();
  assert.deepEqual(ipc(app).map((c) => c.cmd), ["doc_latex_to_text", "doc_apply"], "doc_apply 하나");
  assert.deepEqual(ipc(app)[1].args.op, { op: "set_source", region: "r1", source: "T(x+1)" });
  assert.equal(row.mode, "static");
  assert.equal(row.stat.innerHTML, "<m>LT(x+1)</m>");
  app.get("new").onclick(); // 확정된 변경이라 떠날 때 저장 질문이 뜬다(말없이 사라지지 않는다)
  await settle();
  assert.equal(app.current().id, "d1");
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
  app.pick("취소").onclick();
  await settle();
});

test("Esc 두 단계: 변환 실패 표시 뒤 값이 그대로일 때만 두 번째 Esc 가 Rust 판으로 되돌린다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: () => new Error("목록 밖") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  app.keyIn(row.field, "Escape"); // 첫 Esc = 확정 시도 — 실패 표시만 남고 버리지 않는다
  await settle();
  assert.equal(row.field.className, "bad");
  assert.equal(row.mode, "field");
  assert.equal(row.field.value, "bad", "첫 Esc 는 입력을 지키다");
  assert.equal(app.cmds("doc_apply").length, 0);

  app.focusIn(row.field); // 닫힌 칸을 다시 눌러 고치려 한다
  row.field.value = "bad2";
  app.typed(row.field); // 고치면 밑줄이 지워지므로 다음 Esc 는 다시 확정 시도다
  app.keyIn(row.field, "Escape");
  await settle();
  assert.equal(row.mode, "field", "값이 바뀌었으니 버리지 않는다");
  assert.equal(row.field.className, "bad");

  app.focusIn(row.field);
  const e = app.keyIn(row.field, "Escape"); // 실패를 본 뒤 값이 그대로인 두 번째 Esc
  assert.equal(e.defaultPrevented, true);
  await settle();
  assert.equal(row.mode, "static");
  assert.equal(row.stat.innerHTML, "<m>x</m>");
  assert.equal(app.cmds("doc_apply").length, 0);
  assert.equal(row.note.hidden, true);
});

test("두 번째 Esc 로 버릴 때 떼이는 옛 칸의 focusout 이 버리려던 글을 다시 확정하지 않는다(연기 시험 4a)", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: () => new Error("목록 밖") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  app.keyIn(row.field, "Escape");
  await settle();
  assert.equal(ipc(app).length, 1, "첫 Esc 의 변환 시도 하나");
  app.focusIn(row.field);
  app.keyIn(row.field, "Escape");
  await settle();
  assert.equal(ipc(app).length, 1, "버림은 IPC 를 더 내지 않는다");
  assert.equal(row.mode, "static");
  assert.equal(row.inflight, 0);
  assert.equal(row.stat.innerHTML, "<m>x</m>");
});

test("응답 전에 같은 칸에서 더 친 뒤 응답이 오면, Ctrl+Z 로 확정한 값에 닿는 순간 Rust undo 로 넘어가고 blur 가 옛값을 새 편집으로 보내지 않는다 — Codex 1차 2번", async () => {
  let done;
  const app = boot({ withMath: true, rpc: rpcs({
    doc_apply: () => new Promise((r) => (done = r)),
    doc_undo: () => update(["r1"], { changed: [mview("r1", "T(x)", "Lx")] }),
  }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")], { can_undo: true }));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "y";
  app.leave(row.field); // blur 확정 — 응답은 아직
  await settle();
  app.focusIn(row.field);
  row.field.value = "z"; // 응답 전에 더 친다
  done(update(["r1"], { changed: [mview("r1", "T(y)", "y")] }));
  await settle();
  assert.equal(row.field.value, "z");
  const first = app.docKey("z", { ctrlKey: true });
  assert.equal(first.defaultPrevented, false, "z 는 미확정 — MathLive 가 되돌린다");
  row.field.value = "y"; // MathLive 안쪽 되돌리기가 확정한 값으로 돌렸다
  const second = app.docKey("z", { ctrlKey: true });
  assert.equal(second.defaultPrevented, true, "Rust 판과 같아졌으니 Rust undo");
  await settle();
  assert.equal(app.cmds("doc_undo").length, 1);
  app.leave(row.field);
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.source), ["T(y)"], "옛값 x 를 새 set_source 로 보내지 않는다");
});

test("남의 응답(undo)으로 base 를 모르게 돼도 칸 값이 Rust 판 latex 와 같으면 미확정이 아니다", async () => {
  const app = boot({ withMath: true, rpc: { doc_undo: () => update(["r1"], { changed: [mview("r1", "x", "x")] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "y", "y")], { can_undo: true }));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "z";
  app.get("undo").onclick(); // 칸에 미확정 글(z)이 있는 채 undo 응답이 온다
  await settle();
  assert.equal(row.field.value, "z", "더 친 글을 덮지 않는다");
  assert.equal(row.base, null, "남의 응답이라 base 를 모른다");
  row.field.value = "x"; // Rust 판 latex 와 같아졌다
  app.leave(row.field);
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0, "보낼 것 없음");
  assert.equal(row.mode, "static");
});

test("수식칸: 미확정 입력 중 Ctrl+Z 는 IPC 없이 MathLive 에, 없으면 Rust undo 로 한 번만", async () => {
  const app = boot({ withMath: true, rpc: { doc_undo: () => update(["r1"], { changed: [mview("r1", "x", "x")] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "x+1"; // 확정 안 된 입력
  const mine = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(mine.defaultPrevented, false, "MathLive 안쪽 되돌리기에 맡긴다");
  assert.equal(mine.stopped, false);
  assert.equal(ipc(app).length, 0, "IPC 없음");

  row.field.value = "x"; // MathLive 가 되돌려 미확정 글이 없어졌다
  const rust = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(rust.defaultPrevented, true);
  assert.equal(rust.stopped, true, "전파를 끊어 MathLive 가 같은 키로 또 되돌리지 않는다");
  assert.equal(app.cmds("doc_undo").length, 1);
});

test("수식칸도 같은 규칙: 응답은 그 뒤에 더 친 LaTeX 를 덮지 않고, 마지막 응답이 오면 칸을 Rust 판으로 맞춘다", async () => {
  const done = [];
  const app = boot({ withMath: true, rpc: rpcs({ doc_apply: () => new Promise((r) => done.push(r)) }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "y";
  app.keyIn(row.field, "Enter");
  await settle();
  assert.equal(row.mode, "field", "응답을 기다리는 동안 칸을 바꾸지 않는다");
  row.field.value = "y2"; // 응답 전에 더 친 글
  done[0](update(["r1"], { changed: [mview("r1", "T(y)", "Ly")] }));
  await settle();
  assert.equal(row.field.value, "y2", "옛 응답이 더 친 글을 덮지 않는다");
  assert.equal(row.mode, "field");
  assert.equal(row.view.source, "T(y)");

  app.leave(row.field); // 남긴 글은 blur 때 새 확정으로 간다
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
  done[1](update(["r1"], { changed: [mview("r1", "T(y2)", "Ly2")] }));
  await settle();
  assert.equal(row.mode, "static");
  assert.equal(row.stat.innerHTML, "<m>Ly2</m>");
  assert.equal(row.inflight, 0);
});

test("원문 보기: 영역별로 바꿔 글을 직접 고치고, 확정은 변환 없이 set_source 한 번이다", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "q := 1", "q=1"), mview("r2", "w", "w")]));
  const row = app.row("r1");
  assert.ok(app.tool("r1", "raw"), "수식 영역에는 원문 단추가 있다");
  app.click(app.tool("r1", "raw"));
  await settle();
  assert.equal(row.mode, "raw");
  assert.equal(row.input.value, "q := 1");
  assert.equal(row.body.children[0], row.input);
  assert.equal(app.state.active, row.input);
  assert.equal(app.row("r2").mode, "static", "다른 영역은 그대로");

  row.input.value = "q := 2";
  app.keyIn(row.input, "Enter");
  await settle();
  assert.equal(app.cmds("doc_latex_to_text").length, 0, "원문은 변환을 거치지 않는다");
  assert.deepEqual(app.cmds("doc_apply")[0].args.op, { op: "set_source", region: "r1", source: "q := 2" });
  assert.equal(row.mode, "raw", "원문 보기는 응답이 와도 정적으로 돌아가지 않는다");

  app.leave(row.input);
  app.click(app.tool("r1", "raw")); // 다시 누르면 수식으로
  await settle();
  assert.equal(row.mode, "static");
  assert.equal(row.stat.innerHTML, "<m>Lq := 2</m>");
});

test("원문 보기 전환은 미확정 수식칸 글을 먼저 확정하고, 못 하면 전환하지 않는다", async () => {
  let ok = true;
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: ({ latex }) => (ok ? `T(${latex})` : new Error("목록 밖")) }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "n";
  app.click(app.tool("r1", "raw"));
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1, "전환 전에 확정");
  assert.equal(row.mode, "raw");
  assert.equal(row.input.value, "T(n)");

  app.leave(row.input);
  app.click(app.tool("r1", "raw")); // 수식으로
  await settle();
  app.focusIn(row.stat);
  ok = false;
  row.field.value = "bad";
  app.click(app.tool("r1", "raw"));
  await settle();
  assert.equal(row.mode, "field", "확정 못 한 글이 있으면 전환하지 않는다");
  assert.equal(row.field.value, "bad");
  assert.equal(row.pinRaw, false);
});

test("수식으로 못 바꾸는 식은 글 입력칸이고, 응답으로 바뀌면 그에 따라 정적/글 입력칸이 된다", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "a\nb", null), { section: "s", id: "t1", kind: "text", source: "", latex: null }]));
  const row = app.row("r1");
  assert.equal(row.mode, "raw");
  assert.equal(row.input.value, "a\nb");
  assert.equal(app.row("t1").input, null);
  assert.equal(app.tool("t1", "raw"), undefined, "글 영역에는 원문 단추가 없다");

  // 다른 곳(되돌리기 등)의 응답이 이 영역을 수식으로 보이게 하면 정적, 못 바꾸게 하면 글 입력칸.
  const reply = [update(["r1", "t1"], { changed: [mview("r1", "a", "a")] }), update(["r1", "t1"], { changed: [mview("r1", "a b\nc", null)] })];
  const app2 = boot({ withMath: true, rpc: { doc_undo: () => reply.shift() } });
  await settle();
  app2.show(summary("d1", "C:/a.odpad", [mview("r1", "a\nb", null)]));
  app2.get("undo").onclick();
  await settle();
  assert.equal(app2.row("r1").mode, "static");
  assert.equal(app2.row("r1").stat.innerHTML, "<m>a</m>");
  app2.get("undo").onclick();
  await settle();
  assert.equal(app2.row("r1").mode, "raw");
  assert.equal(app2.row("r1").input.value, "a b\nc");
});

test("정적 영역은 Rust 응답이 바꾼 latex 로 다시 그려진다", async () => {
  const app = boot({ withMath: true, rpc: { doc_undo: () => update(["r1"], { changed: [mview("r1", "k", "kk")] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "j", "jj")]));
  const row = app.row("r1");
  app.get("undo").onclick();
  await settle();
  assert.equal(row.stat.innerHTML, "<m>kk</m>");
  assert.equal(app.fields().length, 0);
});

test("새로 넣은 수식 영역에는 수식칸이 열려 포커스가 간다", async () => {
  const app = boot({ withMath: true, rpc: { doc_apply: () => update(["r1", "r2"], { changed: [mview("r2", "", "")], focus: "r2" }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  app.click(app.tool("r1", "add"));
  await settle();
  const row = app.row("r2");
  assert.equal(row.mode, "field");
  assert.equal(app.state.active, row.field);
  assert.equal(row.field.value, "");
});

test("떠나기 전에 열려 있는 수식칸의 미확정 글도 먼저 확정한다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_apply: (a) => update(["r1"], { dirty: true, changed: [mview("r1", a.op.source, "L")] }), doc_new: () => summary("d2") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "typed";
  app.get("new").onclick();
  await settle();
  assert.deepEqual(ipc(app).map((c) => c.cmd), ["doc_latex_to_text", "doc_apply"]);
  assert.equal(app.get("ask").hidden, false, "확정되어 저장 안 함이 되었으니 묻는다");
});

test("겹친 확정 중 첫 값으로 되돌아온 입력도 확정한다: 첫 응답이 와도 뒤 확정이 대기 중이면 칸 값을 기준으로 삼지 않는다(Codex 2차)", async () => {
  const v = (s) => ({ ...region("r1", s), latex: s });
  const done = [];
  let stored = "x";
  const ack = (s) => {
    stored = s;
    return update(["r1"], { changed: [v(s)] });
  };
  const app = boot({
    withMath: true,
    rpc: {
      doc_latex_to_text: ({ latex }) => latex,
      doc_apply: ({ op }) => (done.length < 2 ? new Promise((r) => done.push(() => r(ack(op.source)))) : ack(op.source)),
      doc_save: () => summary("d1", "C:/a.odpad", [v(stored)], { dirty: false }),
    },
  });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [v("x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  const f = row.field;
  const type = (s) => {
    f.value = s;
    app.typed(f);
  };
  type("y");
  app.leave(f);
  await settle();
  f.focus();
  type("z");
  app.leave(f);
  await settle();
  f.focus();
  type("y");
  done[0]();
  await settle();
  app.leave(f);
  const saving = app.get("save").onclick();
  done[1]();
  await saving;
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.source), ["y", "z", "y"], "마지막 y 도 보낸다");
  assert.equal(stored, "y");
  assert.equal(f.value, "y");
});

test("대기 결과 묶음에서 앞 문서 그리기가 실패해도 뒤 문서와 오류는 보인다", async () => {
  const app = boot({
    pending: [
      { opened: summary("broken", "C:/broken.odpad", [region("r1"), null]) },
      { opened: summary("d2", "C:/B.odpad") },
      { error: "열 수 없음" },
    ],
  });
  await settle();
  assert.equal(app.current().id, "d2", "앞 항목이 실패해도 다음 문서가 열린다");
  assert.equal(app.note().textContent, "열 수 없음", "마지막 오류도 보인다");
  assert.equal(app.note().className, "error");
  assert.equal(app.queue.length, 0, "Rust 대기열은 비었다");
});

// ---- 용지 방향(띠의 용지 방향 단추) ----
const page = (orientation) => ({ size: "A4", orientation, width_mm: orientation === "landscape" ? 297 : 210, height_mm: orientation === "landscape" ? 210 : 297 });

test("용지: 문서를 열면 방향대로 단추 이름·편집 폭 표지가 서고, 문서가 없으면 꺼진다", async () => {
  const app = boot();
  await settle();
  assert.equal(app.get("page").disabled, true);
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { page: page("portrait") }));
  assert.equal(app.get("page").disabled, false);
  assert.equal(app.get("page").attrs["aria-label"], "용지 방향 바꾸기 (지금 세로)");
  assert.equal(app.get("regions").dataset.orient, "portrait");
  app.show(summary("d2", "C:/b.odpad", [region("r2")], { page: page("landscape") }));
  assert.equal(app.get("page").attrs["aria-label"], "용지 방향 바꾸기 (지금 가로)");
  assert.equal(app.get("regions").dataset.orient, "landscape", "탭(문서)을 바꾸면 그 문서의 방향");
  app.show(summary("d3", "C:/c.odpad", [region("r3")])); // 방향 칸이 없는 요약은 세로
  assert.equal(app.get("regions").dataset.orient, "portrait");
});

test("용지: 단추는 set_page 편집 하나를 보내고 응답의 방향으로 바뀌며, 되돌리기 응답도 방향을 따른다", async () => {
  let now = "portrait";
  const app = boot({
    rpc: {
      doc_apply: (a) => ((now = a.op.orientation), update(["r1"], { page: page(now) })),
      doc_undo: () => ((now = "portrait"), update(["r1"], { page: page(now), can_undo: false })),
    },
  });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { page: page("portrait") }));
  await app.get("page").onclick();
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op), [{ op: "set_page", orientation: "landscape" }]);
  assert.equal(app.get("page").attrs["aria-label"], "용지 방향 바꾸기 (지금 가로)");
  assert.equal(app.get("regions").dataset.orient, "landscape");
  assert.equal(app.current().dirty, true, "문서 편집이라 저장 안 함 표시가 켜진다");
  await app.get("page").onclick();
  await settle();
  assert.equal(app.cmds("doc_apply").at(-1).args.op.orientation, "portrait", "가로에서 누르면 세로로");
  await app.get("page").onclick();
  await settle();
  app.get("undo").onclick();
  await settle();
  assert.equal(app.get("regions").dataset.orient, "portrait", "되돌리기가 방향도 되돌린다");
  assert.equal(app.get("page").attrs["aria-label"], "용지 방향 바꾸기 (지금 세로)");
});

test("용지: 편집이 실패하면 방향 표시는 그대로고 오류 글이 보인다", async () => {
  const app = boot({ rpc: { doc_apply: () => new Error("저널에 쓰지 못해 편집을 취소했습니다") } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { page: page("portrait") }));
  await app.get("page").onclick();
  await settle();
  assert.equal(app.get("regions").dataset.orient, "portrait");
  assert.equal(app.note().className, "error");
});

test("대입값 보이기: 단추는 켜기·끄기 op 를 보내고, 켠 영역은 결과 앞에 대입값 줄을 보인다(꺼지면 숨김)", async () => {
  let on = false;
  const steps = "(2 kg)*(3 m/s^2)";
  const app = boot({ rpc: { doc_apply: () => update(["r1"], { changed: [{ ...region("r1"), show_steps: on }], results: { r1: on ? { text: "6", steps } : { text: "6" } } }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [{ ...region("r1"), show_steps: false }], { results: { r1: { text: "6" } } }));
  const row = app.row("r1");
  assert.equal(row.stepsEl.hidden, true, "옛 문서·꺼진 영역은 줄이 없다");
  assert.equal(app.tool("r1", "steps").attrs["aria-pressed"], "false");
  on = true;
  app.click(app.tool("r1", "steps"));
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op), [{ op: "set_show_steps", region: "r1", on: true }]);
  assert.equal(row.stepsEl.textContent, steps);
  assert.equal(row.stepsEl.hidden, false);
  assert.equal(app.tool("r1", "steps").attrs["aria-pressed"], "true");
  assert.equal(row.out.textContent, "6", "결과 글은 그대로");
  on = false;
  app.click(app.tool("r1", "steps"));
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op).at(-1), { op: "set_show_steps", region: "r1", on: false });
  assert.equal(row.stepsEl.hidden, true);
  assert.equal(app.tool("r1", "steps").attrs["aria-pressed"], "false");
});

test("대입값 보이기: 글 영역에는 단추와 줄이 없고, 오류 결과에는 줄을 그리지 않는다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad", [{ ...region("r1"), show_steps: true }, { section: "s", id: "t1", kind: "text", source: "", body: null }], { results: { r1: { error: "정의되지 않은 이름", code: "undefined_name", origin: "r1", steps: "(1 m)" } } }));
  assert.equal(app.row("r1").stepsEl.hidden, true, "오류에는 줄이 없다");
  assert.equal(app.row("t1").stepsEl, undefined);
  assert.equal(app.tool("t1", "steps"), undefined);
});

// ---- 선정기 팩(띠의 팩 가져오기·팩 목록) ----
const PACK_TOOL = { id: "thk_x", title: "THK X", maker: "THK", status: "검증 완료", inputs: [{ key: "a", kind: "num", label: "a" }] };
const line = (extra = {}) => ({ file: "thk.odpack", name: "thk", title: "THK", version: "1.0", status: "installed", tools: 2, replaced: false, superseded: [], ...extra });
const batchDone = (lines, removed = []) => ({ lines, removed, counts: { installed: lines.filter((l) => l.status === "installed").length, unchanged: lines.filter((l) => l.status === "unchanged").length, failed: lines.filter((l) => l.status === "failed").length, removed: removed.length } });

test("팩: 계산기 팩(입력 칸 없는 도구)만 있으면 선택기에는 쓸 수 있는 선정기가 없고 팩을 권하지 않는다", async () => {
  const app = boot();
  await settle();
  app.fn("useTools", [{ id: "lm_calc", title: "LM 가이드 계산기", status: "검증 중", inputs: [] }]);
  assert.deepEqual(app.get("pick-tool").children.map((o) => o.textContent), ["쓸 수 있는 선정기 없음"]);
});

test("팩: 가져오기 단추는 pack_import_many 만 부르고(mode 만, 경로 인자 없음) 끝나면 도구 목록을 다시 받아 선택기를 채운다", async () => {
  let tools = [];
  const app = boot({ rpc: { selector_tools: () => tools, pack_import_many: () => ((tools = [PACK_TOOL]), batchDone([line()])) } });
  await settle();
  assert.deepEqual(app.get("pick-tool").children.map((o) => o.textContent), ["쓸 수 있는 선정기 없음"], "팩이 없으면 빈 목록 안내");
  await app.get("pack-import").onclick();
  await settle();
  assert.deepEqual(app.cmds("pack_import_many").map((c) => c.args), [{ mode: "files" }]);
  assert.deepEqual(app.get("pick-tool").children.map((o) => [o.value, o.textContent]), [["", "선정기 영역 넣기…"], ["thk_x", "THK X (THK)"]]);
  assert.equal(app.note().textContent, "팩 1개를 넣었습니다");
});

test("팩: 여러 개를 한 번에 넣으면 개수와 실패·옛 팩 뺌을 한 줄로 알린다", async () => {
  const app = boot({ rpc: { pack_import_many: () => batchDone([line(), line({ file: "nsk.odpack", name: "nsk", title: "NSK" }), line({ file: "bad.odpack", name: null, status: "failed", reason: "서명이 맞지 않음" })], [{ name: "PARTS", title: "부품", tools: 30 }]) } });
  await settle();
  await app.get("pack-import").onclick();
  await settle();
  assert.equal(app.note().textContent, "팩 2개를 넣었습니다 · 1개는 넣지 못했습니다 · 옛 팩 1개를 뺐습니다");
});

test("팩: 취소는 아무 일도 없고, 넣을 것이 없으면 오류 글로 보이며 도구 목록을 다시 받지 않는다", async () => {
  let give = null;
  const app = boot({ rpc: { pack_import_many: () => give } });
  await settle();
  const before = app.cmds("selector_tools").length;
  await app.get("pack-import").onclick();
  await settle();
  assert.equal(app.note().textContent, "");
  give = { lines: [], removed: [], counts: { installed: 0, unchanged: 0, failed: 0, removed: 0 }, empty: true };
  await app.get("pack-import").onclick();
  await settle();
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /\.odpack 팩 파일이 없습니다/);
  assert.equal(app.cmds("selector_tools").length, before);
});

test("팩: 파일이 모두 실패해도 도구 목록은 다시 받지 않고 실패 알림만 나온다", async () => {
  const app = boot({ rpc: { pack_import_many: () => batchDone([line({ status: "failed", reason: "서명이 맞지 않음" })]) } });
  await settle();
  const before = app.cmds("selector_tools").length;
  await app.get("pack-import").onclick();
  await settle();
  assert.equal(app.note().textContent, "팩 0개를 넣었습니다 · 1개는 넣지 못했습니다");
  assert.equal(app.cmds("selector_tools").length, before);
});

test("팩: 더 보기로 연 목록은 닫으면 보이는 단추로 초점이 돌아온다", async () => {
  const app = boot({ rpc: { pack_list: () => [] } });
  await settle();
  app.get("pack-list").className = "ribbon-btn";
  app.get("pack-list").hidden = true;
  const p = app.get("pack-list").onclick();
  await settle();
  app.pick("닫기").onclick();
  await p;
  assert.equal(app.state.active, app.get("ribbon-more"));
  assert.equal(app.get("pack-list").attrs["aria-expanded"], "false");
});

test("팩: 목록이 비면 안내만, 있으면 팩마다 한 줄이고 지우기는 확인 뒤에만 pack_remove(이름) 후 도구 목록 갱신", async () => {
  let packs = [];
  let tools = [PACK_TOOL];
  const app = boot({ rpc: { selector_tools: () => tools, pack_list: () => packs, pack_remove: () => ((packs = []), (tools = [])) } });
  await settle();
  let p = app.get("pack-list").onclick();
  await settle();
  assert.match(app.get("ask-text").textContent, /넣은 팩이 없습니다/);
  app.pick("닫기").onclick();
  await p;
  packs = [{ name: "thk", title: "THK", version: "1.0", tools: ["thk_x"], state: "정상", signer: "오디세이" }];
  p = app.get("pack-list").onclick();
  await settle();
  assert.match(app.get("ask-text").textContent, /THK 1\.0 · 1개 계산 항목 · 정상 · 오디세이/);
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["THK 지우기", "닫기"]);
  app.pick("THK 지우기").onclick();
  await settle();
  assert.match(app.get("ask-text").textContent, /THK 팩을 지울까요/);
  assert.equal(app.cmds("pack_remove").length, 0, "확인 전에는 지우지 않는다");
  app.pick("지우기").onclick();
  await p;
  await settle();
  assert.deepEqual(app.cmds("pack_remove").map((c) => c.args), [{ name: "thk" }]);
  assert.deepEqual(app.get("pick-tool").children.map((o) => o.textContent), ["쓸 수 있는 선정기 없음"]);
  assert.equal(app.note().textContent, "THK 팩을 지웠습니다");
});

test("팩: 지우기 확인에서 취소하면 pack_remove 를 부르지 않는다", async () => {
  const app = boot({ rpc: { pack_list: () => [{ name: "thk", title: "THK", version: "1.0", tools: [], state: "손상: 파일이 다름", signer: "개인 ab12" }] } });
  await settle();
  const p = app.get("pack-list").onclick();
  await settle();
  app.pick("THK 지우기").onclick();
  await settle();
  app.pick("취소").onclick();
  await p;
  assert.equal(app.cmds("pack_remove").length, 0);
});

test("질문: 팩 단추 6개 순서·세로 묶음, Esc 는 닫기·초점 복귀, 일반 질문은 줄바꿈 묶음", async () => {
  const packs = Array.from({ length: 5 }, (_, i) => ({ name: `p${i}`, title: `팩 ${i}`, tools: [], version: "1", state: "정상", signer: "시험" }));
  const app = boot({ rpc: { pack_list: () => packs } });
  await settle();
  const p = app.get("pack-list").onclick();
  await settle();
  assert.equal(app.get("ask-buttons").className, "stacked");
  assert.deepEqual(app.get("ask-buttons").children.map(b => b.textContent), [...packs.map(p => `${p.title} 지우기`), "닫기"]);
  app.docKey("Escape");
  await p;
  assert.equal(app.get("ask").hidden, true);
  assert.equal(app.state.active, app.get("pack-list"));
  assert.equal(app.cmds("pack_remove").length, 0);
  const q = app.fn("ask", "확인", ["실행", "취소"]);
  await settle();
  assert.equal(app.get("ask-buttons").className, "");
  app.docKey("Escape");
  assert.equal(await q, "취소");
  const recovery = app.fn("ask", "복구할까요?", ["복구", "버림"]);
  await settle();
  app.docKey("Escape");
  assert.equal(app.get("ask").hidden, false, "Esc 로 복구 내용을 버리지 않는다");
  app.pick("복구").onclick();
  assert.equal(await recovery, "복구");
});

test("질문 회귀: 글·가림막 클릭 뒤 초점 유지, 문서 캡처에서 밖의 입력·Tab·Esc 차단과 해제", async () => {
  const app = boot();
  await settle();
  const q = app.fn("ask", "확인", ["실행", "취소"]);
  await settle();
  const buttons = app.get("ask-buttons").children;
  for (const target of [app.get("ask-text"), app.get("ask")]) {
    const e = { target, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; } };
    app.get("ask").onpointerdown?.(e);
    assert.equal(e.defaultPrevented, true, "글·가림막을 눌러도 단추 초점을 잃지 않는다");
    assert.equal(app.state.active, buttons[0]);
  }
  app.state.active = null; // BODY 로 초점이 빠진 경우도 문서 캡처에서 처리한다.
  const input = app.docKey("x");
  assert.equal(input.defaultPrevented, true);
  assert.equal(input.stopped, true);
  assert.equal(app.state.active, buttons[0]);
  app.state.active = null;
  assert.equal(app.docKey("Tab").defaultPrevented, true);
  assert.ok(buttons.includes(app.state.active));
  buttons[0].focus();
  app.docKey("Tab", { shiftKey: true });
  assert.equal(app.state.active, buttons[1]);
  app.docKey("Tab");
  assert.equal(app.state.active, buttons[0]);
  app.state.active = null;
  assert.equal(app.docKey("Escape").stopped, true);
  assert.equal(await q, "취소");
  assert.equal(app.docKey("x").defaultPrevented, false, "닫은 뒤에는 입력을 막지 않는다");
});

test("팩 회귀: 제목이 같아도 두 번째 지우기 단추는 두 번째 name 만 지운다", async () => {
  const packs = ["first", "second"].map(name => ({ name, title: "같은 제목", version: "1", tools: [], state: "정상", signer: "시험" }));
  const app = boot({ rpc: { pack_list: () => packs } });
  await settle();
  const p = app.get("pack-list").onclick();
  await settle();
  app.get("ask-buttons").children[1].onclick();
  await settle();
  app.pick("지우기").onclick();
  await p;
  assert.deepEqual(app.cmds("pack_remove").map(c => c.args), [{ name: "second" }]);
});

test("팩 회귀: 목록은 닫기 강조·초점, 삭제 확인은 취소 강조·초점으로 Enter 연타 삭제 방지", async () => {
  const app = boot({ rpc: { pack_list: () => [{ name: "p", title: "팩", version: "1", tools: [], state: "정상", signer: "시험" }] } });
  await settle();
  let p = app.get("pack-list").onclick();
  await settle();
  assert.equal(app.state.active, app.pick("닫기"));
  assert.equal(app.pick("닫기").className, "primary");
  app.state.active.onclick(); // Enter 의 기본 단추 클릭
  await p;
  p = app.get("pack-list").onclick();
  await settle();
  app.pick("팩 지우기").onclick();
  await settle();
  assert.equal(app.state.active, app.pick("취소"));
  assert.equal(app.pick("취소").className, "primary");
  app.state.active.onclick();
  await p;
  assert.equal(app.cmds("pack_remove").length, 0);
});

// Codex pad-an1w 1차 3번: row.call 응답은 편집 대기열 밖이라 편집 응답보다 늦게 와도 오른다. Rust 응답 번호(seq)로 낡은 update 를 알아본다.
test("종류 명령 응답이 더 최신 편집(영역 삭제)보다 늦게 와도 지운 영역을 되살리지 않고, 순서대로 오면 그대로 반영한다", async () => {
  const view = (extra = {}) => ({ section: "s", id: "a1", kind: "include", spec: { kind: "beam" }, stale: false, ...extra });
  let release;
  const held = new Promise((r) => (release = r));
  const app = boot({
    rpc: {
      doc_kind: () => held,
      doc_apply: () => update(["r1"], { seq: 4 }), // 종류 update(seq 3) 뒤에 Rust 가 처리한 영역 삭제
      doc_summary: () => summary("d1", null, [region("r1")], { seq: 4, dirty: true }),
    },
  });
  await settle();
  app.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  app.show(summary("d1", null, [region("r1"), view()], { seq: 2 }));
  const call = app.row("a1").call("refresh");
  await app.run(`edit({ op: "delete_region", region: "a1" })`);
  assert.deepEqual(app.current().order, ["r1"]);
  release({ status: "completed", message: "", update: update(["r1", "a1"], { seq: 3, changed: [view({ stale: true })] }) });
  await call;
  assert.deepEqual(app.current().order, ["r1"], "낡은 update 의 순서가 지운 영역을 되살렸다");
  assert.equal(app.current().rows.has("a1"), false);
  assert.equal(app.cmds("doc_summary").length, 1, "낡은 update 는 버리고 Rust 요약으로 맞춘다");
  assert.equal(app.current().seq, 4);

  // 순서대로 온 응답(번호가 더 큼)은 그대로 반영한다.
  const ok = boot({ rpc: { doc_kind: () => ({ status: "completed", message: "", update: update(["a1"], { seq: 5, changed: [view({ stale: true })] }) }) } });
  await settle();
  ok.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  ok.show(summary("d1", null, [view()], { seq: 4, dirty: false }));
  await ok.row("a1").call("refresh");
  assert.equal(ok.row("a1").view.stale, true);
  assert.equal(ok.cmds("doc_summary").length, 0);
  assert.equal(ok.current().seq, 5);
});

// 저장 때 바깥 변경 묻기(사용자 2026-11-13): Rust 가 "changed_on_disk" 로 거절하면 덮어쓰기/다른 이름으로 저장/취소, 기본은 취소.
const settle3 = async () => { for (let i = 0; i < 5; i++) await settle(); };
const CHANGED = "changed_on_disk: C:/a.odpad — 다른 프로그램이 이 파일을 바꿨습니다";

test("바깥 변경 질문: 세 단추·기본 취소는 저장하지 않고 닫기도 멈춘다", async () => {
  const app = boot({ rpc: { doc_save: () => new Error(CHANGED) } });
  await settle3();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  const closing = app.quitWindow();
  await settle3();
  app.pick("저장").onclick();
  await settle3();
  const buttons = app.get("ask-buttons").children;
  assert.deepEqual(buttons.map((b) => b.textContent), ["덮어쓰기", "다른 이름으로 저장", "취소"]);
  assert.equal(buttons.find((b) => b.className === "primary").textContent, "취소", "기본 단추는 취소");
  assert.match(app.get("ask-text").textContent, /다른 프로그램이 이 파일을 바꿨습니다/);
  app.pick("취소").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0, "취소하면 끝내기도 멈춘다");
  assert.equal(app.cmds("doc_close").length, 0);
  assert.deepEqual(app.cmds("doc_save").map((c) => c.args.force), [false]);
  assert.equal(app.note().className, "", "취소는 오류가 아니다");
});

test("바깥 변경 질문: 덮어쓰기는 force 로 다시 저장한다", async () => {
  const app = boot({ rpc: { doc_save: (a) => (a.force ? summary("d1", "C:/a.odpad", [], { dirty: false }) : new Error(CHANGED)) } });
  await settle3();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  const saving = app.get("save").onclick();
  await settle3();
  app.pick("덮어쓰기").onclick();
  await saving;
  assert.deepEqual(app.cmds("doc_save").map((c) => c.args.force), [false, true]);
  assert.equal(app.current().dirty, false);
});

test("바깥 변경 질문: 다른 이름으로 저장은 저장 대화상자 경로로 doc_save_as 를 부르고, 대화상자 취소는 저장하지 않는다", async () => {
  let app = boot({ saveTo: "C:/b.odpad", rpc: { doc_save: () => new Error(CHANGED), doc_save_as: () => summary("d1", "C:/b.odpad", [], { dirty: false }) } });
  await settle3();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  let saving = app.get("save").onclick();
  await settle3();
  app.pick("다른 이름으로 저장").onclick();
  await saving;
  assert.deepEqual(app.cmds("doc_save_as").map((c) => c.args), [{ id: "d1", path: "C:/b.odpad" }]);
  assert.equal(app.current().path, "C:/b.odpad");

  app = boot({ saveTo: null, rpc: { doc_save: () => new Error(CHANGED) } });
  await settle3();
  app.show(summary("d1", "C:/a.odpad", [region("r1")], { dirty: true }));
  saving = app.get("save").onclick();
  await settle3();
  app.pick("다른 이름으로 저장").onclick();
  await saving;
  assert.equal(app.cmds("doc_save_as").length, 0);
  assert.equal(app.current().dirty, true);
});

// Codex w6-int 1차 1번: 영역의 편집 호출은 그 영역이 속한 문서로 간다(호출 순간의 current 가 아니라). 늦은 응답은 다른 탭 문서를 바꾸지 않고 화면도 갱신하지 않는다.
test("regression: include 새로고침 응답이 늦게 와도 편집은 영역이 속한 문서(d1)로 가고, 지금 문서(d2)는 갱신하지 않는다", async () => {
  const INCLUDE_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "regions", "include.js"), "utf8");
  const inc = (p) => ({ section: "s", id: "n1", kind: "include", spec: { path: p, mode: "defs" } });
  let release;
  const held = new Promise((r) => (release = r));
  const app = boot({
    rpc: {
      doc_kind: (a) => (a.name === "refresh" ? held : { status: "no_cache" }),
      doc_apply: (a) => update(["n1"], { id: a.id, changed: [inc("zz.odpad")] }),
    },
  });
  await settle();
  app.run("window.document = { createElement: () => Object.assign(document.createElement(), { style: {} }) }"); // include.js 가 요소마다 style 을 만진다
  app.run(INCLUDE_SRC);
  app.show(summary("d1", "C:/a.odpad", [inc("b.odpad")]));
  await settle();
  const refreshing = app.run(`window.padInclude.states.get(current.rows.get("n1")).refresh.listeners.click({})`);
  await settle();
  app.show(summary("d2", "C:/other.odpad", [inc("other.odpad")])); // 탭 전환: 같은 영역 id n1 을 가진 다른 문서
  release({ status: "ok", mode: "defs", lines: ["x := 1"], spec: { path: "b.odpad", mode: "defs", cached_at: { at: "T", values: {} } } });
  await refreshing;
  await settle();
  const applies = app.cmds("doc_apply");
  assert.equal(applies.length, 1);
  assert.equal(applies[0].args.id, "d1", "저장은 영역이 속한 문서로");
  assert.equal(app.current().id, "d2");
  assert.equal(app.row("n1").view.spec.path, "other.odpad", "지금 문서 화면은 d1 의 응답으로 갱신하지 않는다");
});

// Codex w6-int 1차 3번: defs include 의 첫 읽기는 그리기에 매지 않는다 — 아직 안 그린(화면 밖) include 도 문서를 열 때 읽고, 전체 다시 계산 때는 그려진 것까지 모두 다시 읽는다.
test("regression: 안 그린 defs include 는 문서를 열 때 읽고(그려진 것·values 는 건너뜀), 전체 다시 읽기는 그려진 것도 읽는다", async () => {
  const inc = (id, mode) => ({ section: "s", id, kind: "include", spec: { path: `${id}.odpad`, mode } });
  const app = boot({ rpc: { doc_kind: (a) => ({ status: "ok", mode: "defs", lines: [], update: update(["n1", "n2", "n3", "y"], { results: { y: { text: "6 m" } } }) }) } });
  await settle();
  app.show(summary("d1", null, [inc("n1", "defs"), inc("n2", "defs"), inc("n3", "values"), { ...region("y", "y := x * 2"), }]));
  await settle();
  assert.equal(app.cmds("doc_kind").length, 0, "그려진 영역은 include.js 가 스스로 읽는다(여기서는 종류 화면이 없어 읽지 않음)");
  app.row("n1").materialized = false; // 가상화로 아직 안 그린 영역
  app.row("n3").materialized = false;
  await app.fn("readIncludes", app.current());
  assert.deepEqual(app.cmds("doc_kind").map((c) => [c.args.id, c.args.name, c.args.args.region]), [["d1", "load", "n1"]], "안 그린 defs 만, 그 문서 id 로");
  assert.equal(app.current().rows.get("y").result?.text, "6 m", "읽기 응답의 update 가 화면에 닿는다");
  await app.run("window.padReadIncludes()");
  assert.deepEqual(app.cmds("doc_kind").slice(1).map((c) => c.args.args.region), ["n1", "n2"], "전체 다시 읽기는 그려진 defs 도 읽고 values 는 읽지 않는다");
});

// Codex w6-int 2차 1번: 다른 탭에서 A 로 돌아오는 요약과 A 로 간 늦은 편집이 엇갈려도 A 화면은 마지막 저장값을 보이고, '적용'이 옛 저장값을 되돌려 쓰지 않는다.
test("regression: A 로 돌아오는 요약이 늦은 편집보다 먼저 만들어져도 A 화면·적용 뒤 저장값은 새 캐시(2)", async () => {
  const INCLUDE_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "regions", "include.js"), "utf8");
  const spec = (x) => ({ path: "b.odpad", mode: "values", cached_at: { at: "T", values: { x } } });
  const inc = (s) => ({ section: "s", id: "n1", kind: "include", spec: s });
  const stored = { d1: spec("1") };
  let releaseRefresh, releaseSummary;
  const refreshHeld = new Promise((r) => (releaseRefresh = r));
  const summaryHeld = new Promise((r) => (releaseSummary = r));
  const app = boot({
    rpc: {
      doc_kind: (a) => (a.name === "refresh" ? refreshHeld : { status: "no_cache" }),
      doc_apply: (a) => ((stored[a.id] = a.op.spec), update(["n1"], { id: a.id, changed: [inc(a.op.spec)] })),
      doc_summary: (a) => {
        const snap = stored[a.id]; // 요약은 요청을 받은 순간의 저장값
        return summaryHeld.then(() => summary(a.id, "C:/a.odpad", [inc(snap)]));
      },
    },
  });
  await settle();
  app.run("window.document = { createElement: () => Object.assign(document.createElement(), { style: {} }) }");
  app.run(INCLUDE_SRC);
  app.show(summary("d1", "C:/a.odpad", [inc(stored.d1)]));
  await settle();
  const refreshing = app.run(`window.padInclude.states.get(current.rows.get("n1")).refresh.listeners.click({})`);
  await settle();
  app.show(summary("d2", "C:/other.odpad", [{ section: "s", id: "z", kind: "math", source: "z" }]));
  const back = app.fn("switchTo", "d1"); // 1) B → A: 요약 요청
  await settle();
  releaseRefresh({ status: "ok", mode: "values", values: [], spec: spec("2") }); // 2) 새로고침 성공 → A 로 저장(캐시 2)
  await settle();
  releaseSummary(); // 3) 옛 판(캐시 1) 요약이 이제 돌아온다
  await back;
  await refreshing;
  await settle();
  assert.equal(app.current().id, "d1");
  assert.equal(stored.d1.cached_at.values.x, "2", "A 저장값");
  assert.equal(app.row("n1").view.spec.cached_at.values.x, "2", "A 화면도 마지막 저장값");
  app.run(`window.padInclude.states.get(current.rows.get("n1")).apply.listeners.click({})`);
  await settle();
  assert.equal(stored.d1.cached_at.values.x, "2", "적용이 옛 캐시(1)를 되돌려 쓰지 않는다");
});

// W7-11 XR1: 이벤트 xref-changed — 그려진 영역은 기존 새로고침 길(auto)로 읽고, 그려지기 전(다른 문서)에 온 알림은 그 영역이 그려질 때 가져간다.
test("regression: xref-changed 는 그려진 include 영역에 자동 새로고침을 시키고, 다른 문서에 온 알림은 그 문서가 그려질 때 쓴다", async () => {
  const INCLUDE_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "regions", "include.js"), "utf8");
  const inc = { section: "s", id: "n1", kind: "include", spec: { path: "b.odpad", mode: "values", xref: { watch: true } } };
  const app = boot({ rpc: { doc_kind: (a) => (a.name === "refresh" ? { status: "ok", mode: "values", unchanged: true } : { status: "no_cache" }) } });
  await settle();
  app.run("window.document = { createElement: () => Object.assign(document.createElement(), { style: {} }) }");
  app.run(INCLUDE_SRC);
  app.run("window.padInclude.connect(includeHost)"); // 이 시험은 app.js 가 올라온 뒤 include.js 를 올린다 — 연결을 직접 건다
  app.show(summary("d1", "C:/a.odpad", [inc]));
  await settle();
  const refreshes = () => app.cmds("doc_kind").filter((c) => c.args.name === "refresh").map((c) => [c.args.id, c.args.args]);
  assert.deepEqual(refreshes(), []);
  app.emit("xref-changed", { changes: [{ id: "d1", region: "n1", state: "changed" }, { id: "d9", region: "n1", state: "changed" }, { id: "d1", region: "zz", state: "changed" }] });
  await settle();
  assert.deepEqual(refreshes(), [["d1", { region: "n1", auto: true }]], "그려진 영역만 읽는다(감시를 켠 영역)");
  assert.equal(app.cmds("doc_apply").length, 0, "내용이 같으면 편집 없음");
  app.show(summary("d9", "C:/other.odpad", [inc])); // 알림이 먼저 와 있던 다른 문서
  await settle();
  assert.deepEqual(refreshes().at(-1), ["d9", { region: "n1", auto: true }], "그려질 때 첫 읽기는 자동 새로고침");
  app.show(summary("d9", "C:/other.odpad", [inc]));
  await settle();
  assert.equal(refreshes().length, 2, "알림은 한 번만 쓴다");
});

// Codex w6-int 2차 2번: 화면 밖 자동 읽기(readIncludes)가 도는 중에 그 영역이 그려져도 두 번째 load 를 부르지 않고 도는 읽기에 합류한다.
// 읽기가 끝난 뒤 다시 그려질 때와 수동 새로고침은 새로 읽는다.
test("regression: 화면 밖 읽기가 도는 중 영역이 그려져도 load 는 한 번이고 그 한 번의 결과를 쓴다", async () => {
  const INCLUDE_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "regions", "include.js"), "utf8");
  const inc = { section: "s", id: "n1", kind: "include", spec: { path: "b.odpad", mode: "defs" } };
  let gate = null;
  const app = boot({ rpc: { doc_kind: () => gate ?? { status: "no_cache" } } });
  await settle();
  app.run("window.document = { createElement: () => Object.assign(document.createElement(), { style: {} }) }");
  app.run(INCLUDE_SRC);
  app.show(summary("d1", "C:/a.odpad", [inc]));
  await settle();
  const loads = () => app.cmds("doc_kind").filter((c) => c.args.name === "load").length;
  const base = loads();
  let release;
  gate = new Promise((r) => (release = r));
  app.row("n1").materialized = false; // 가상화로 안 그린 영역
  const reading = app.fn("readIncludes", app.current());
  await settle();
  app.run(`makeRow(current.rows.get("n1").view, current.rows.get("n1"))`); // 스크롤로 실체화 — include 화면이 첫 읽기를 부른다
  await settle();
  assert.equal(loads() - base, 1, "진행 중인 읽기에 합류");
  release({ status: "ok", mode: "defs", lines: ["x := 3", "y := 4"] });
  await reading;
  await settle();
  assert.equal(loads() - base, 1);
  assert.match(app.run(`window.padInclude.states.get(current.rows.get("n1")).status.textContent`), /정의 2줄/, "화면은 그 한 번의 읽기 결과");
  gate = null;
  app.run(`makeRow(current.rows.get("n1").view, current.rows.get("n1"))`); // 읽기가 끝난 뒤 다시 그려질 때는 지금처럼 읽는다
  await settle();
  assert.equal(loads() - base, 2);
  app.run(`window.padInclude.states.get(current.rows.get("n1")).refresh.listeners.click({})`);
  await settle();
  assert.equal(app.cmds("doc_kind").filter((c) => c.args.name === "refresh").length, 1, "수동 새로고침은 새로 읽는다");
});

// W7-10 X4b: 스타일은 문서의 meta.styles 에서 읽고 set_styles 편집 하나로 쓴다(localStorage 를 쓰지 않는다). styles.js 는 대역 — 연결만 본다.
const stylesStub = () => {
  const applied = [];
  return {
    applied,
    parse: (raw) => ({ raw, text: raw ? [{ name: "강조" }] : [] }),
    apply: (_d, m) => applied.push(m.raw),
    styleFor: (m, v) => (m.raw && v.kind === "math" ? "강조" : null),
    manager: () => ({ el: { remove() {}, setAttribute() {}, removeAttribute() {} }, save: () => '{"text":[{"name":"새"}]}' }),
  };
};
const RAW = '{"text":[{"name":"강조"}]}';

test("regression: 문서를 그릴 때 그 문서의 meta_styles 를 쓰고 줄에 data-pst 를 건다(문서마다 다름)", async () => {
  const stub = stylesStub();
  const app = boot({ withStyles: stub });
  await settle();
  app.show(summary("d1", null, [region("r1")], { meta_styles: RAW }));
  assert.equal(app.row("r1").el.dataset.pst, "강조");
  assert.deepEqual(stub.applied.slice(-1), [RAW]);
  app.show(summary("d2", null, [region("r1")], { meta_styles: "" })); // 스타일 없는 문서
  assert.equal(app.row("r1").el.dataset.pst, undefined, "다른 문서의 스타일을 끌고 오지 않는다");
  assert.deepEqual(stub.applied.slice(-1), [""]);
});

test("regression: 편집·되돌리기 응답의 meta_styles 가 바뀌면 화면 스타일과 줄이 맞춰지고, 같으면 다시 적용하지 않는다", async () => {
  const stub = stylesStub();
  const app = boot({ withStyles: stub });
  await settle();
  app.show(summary("d1", null, [region("r1")], { meta_styles: "" }));
  const before = stub.applied.length;
  app.run(`patch(${JSON.stringify(update(["r1"], { meta_styles: RAW }))})`);
  assert.equal(app.row("r1").el.dataset.pst, "강조");
  assert.equal(stub.applied.length, before + 1);
  app.run(`patch(${JSON.stringify(update(["r1"], { meta_styles: RAW }))})`);
  assert.equal(stub.applied.length, before + 1, "같은 원문은 다시 적용하지 않는다");
  app.run(`patch(${JSON.stringify(update(["r1"], { meta_styles: "" }))})`); // 되돌리기
  assert.equal(app.row("r1").el.dataset.pst, undefined);
});

test("regression: 스타일 관리자의 저장은 set_styles 편집 하나(같은 원문이면 보내지 않음)", async () => {
  const stub = stylesStub();
  const app = boot({ withStyles: stub, rpc: { doc_apply: (a) => update(["r1"], { meta_styles: a.op.styles }) } });
  await settle();
  app.show(summary("d1", null, [region("r1")], { meta_styles: "" }));
  const done = app.run("openStyles()");
  await settle();
  app.pick("저장").onclick();
  await done;
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op), [{ op: "set_styles", styles: '{"text":[{"name":"새"}]}' }]);
  assert.deepEqual(stub.applied.slice(-1), ['{"text":[{"name":"새"}]}'], "응답의 원문으로 화면이 맞는다");
});

test("regression: 파일 함수 문서를 열면 파일 갱신 뒤에도 열기 경고가 남는다", async () => {
  for (const stale of [false, true]) {
    const source = 'readtext("a.txt")';
    const warning = "저장 안 한 편집 2개를 저널에서 복구했습니다";
    const app = boot({ rpc: {
      files_sync: () => fileReply([], [update(["r1"], { seq: 1 })]),
      doc_summary: () => summary("d1", null, [region("r1", source)], { seq: 4 }),
    } });
    await settle();
    app.show(summary("d1", null, [region("r1", source)], { seq: stale ? 3 : 0, warnings: [warning] }));
    await settle();
    assert.equal(app.note().textContent, warning);
    assert.equal(app.note().className, "");
    assert.equal(app.cmds("doc_summary").length, stale ? 1 : 0);
  }
});

test("edge: 파일 갱신은 say 의 오류 알림을 남기고 일반 patch 는 알림을 더하지 않는다", async () => {
  let release;
  const app = boot({ rpc: { files_sync: () => new Promise((resolve) => { release = resolve; }) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readtext("a.txt")')]));
  await settle();
  app.fn("say", "편집 실패", true);
  release(fileReply([], [update(["r1"], { seq: 1 })]));
  await settle();
  assert.equal(app.note().textContent, "편집 실패");
  assert.equal(app.note().className, "error");
  const before = app.toasts.length;
  app.fn("patch", update(["r1"], { seq: 2 }));
  assert.equal(app.toasts.length, before, "일반 patch 는 새 알림을 내지 않는다");
});

test("regression: 파일 함수 식 편집·되돌리기·다시 하기마다 files_sync 한 번", async () => {
  const app = boot({ rpc: {
    files_sync: () => fileReply(),
    doc_apply: (a) => update(["r1"], { changed: [region("r1", a.op.source)], seq: 5 }),
    doc_undo: () => update(["r1"], { changed: [region("r1", 'readcsv("a.csv")')], seq: 6 }),
    doc_redo: () => update(["r1"], { changed: [region("r1", 'readcsv("b.csv")')], seq: 7 }),
  } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readcsv("a.csv")')]));
  await settle();
  assert.equal(app.cmds("files_sync").length, 1);
  app.row("r1").input.value = 'readcsv("b.csv")';
  app.fn("commit", app.row("r1"));
  await settle();
  assert.equal(app.cmds("files_sync").length, 2);
  await app.get("undo").onclick();
  await settle();
  assert.equal(app.row("r1").view.source, 'readcsv("a.csv")');
  assert.equal(app.cmds("files_sync").length, 3);
  await app.get("redo").onclick();
  await settle();
  assert.equal(app.row("r1").view.source, 'readcsv("b.csv")');
  assert.equal(app.cmds("files_sync").length, 4);
});

for (const status of ["written", "approval_needed", "error"]) {
  test(`regression: ${status} 영역의 결과가 들어온 다른 영역 편집은 쓰기 상태를 새로 읽는다`, async () => {
    let count = 0;
    const app = boot({ rpc: {
      files_sync: () => fileReply([fileWrite(++count === 1 ? status : "approval_needed")]),
      doc_apply: (a) => update(["r1", "r2"], { changed: [region(a.op.region, a.op.source)], results: { r1: { error: "쓰기 승인 필요: out.txt" } } }),
    } });
    await settle();
    app.show(summary("d1", null, [region("r1", 'writetext("out.txt", x)'), region("r2", "x := 1")]));
    await settle();
    if (status === "written") assert.match(fileText(fileBox(app)), /파일에 썼습니다/);
    app.row("r2").input.value = "x := 2";
    app.fn("commit", app.row("r2"));
    await settle();
    assert.equal(app.cmds("files_sync").length, 2);
    assert.doesNotMatch(fileText(fileBox(app)), /파일에 썼습니다/);
    assert.match(fileText(fileBox(app)), /쓰기 승인 필요: out.txt/);
    assert.equal(fileBox(app).children[1].children[0].children[1].disabled, false);
  });

  test(`edge: ${status} 상태를 기억한 영역이 바뀐 목록에만 있어도 새로 읽는다`, async () => {
    const app = boot({ rpc: {
      files_sync: () => fileReply([fileWrite(status)]),
      doc_apply: (a) => update(["r1", "r2"], { changed: [region(a.op.region, a.op.source)] }),
    } });
    await settle();
    app.show(summary("d1", null, [region("r1", 'writetext("out.txt", x)'), region("r2", 'readtext("a.txt")')]));
    await settle();
    app.row("r1").input.value = "x := 2";
    app.fn("commit", app.row("r1"));
    await settle();
    assert.equal(app.cmds("files_sync").length, 2);
  });
}

test("regression: 같은 경로를 두 영역이 쓰면 두 상태 줄에 충돌 글만 있고 승인 단추는 없다", async () => {
  const app = boot({ rpc: { files_sync: () => fileReply([fileWrite(), { ...fileWrite(), region: "r2" }]) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'writetext("out.txt", "가")'), region("r2", 'writetext("out.txt", "나")')]));
  await settle();
  for (const id of ["r1", "r2"]) {
    const status = fileBox(app, id).children[1];
    assert.equal(fileText(status), "같은 경로를 두 영역이 씁니다 — 한 영역만 쓰게 고치세요: out.txt");
    assert.equal(status.children.length, 1);
    assert.equal(status.children[0].children.length, 0, "승인 단추 없음");
  }
  assert.equal(app.cmds("files_approve_write").length, 0);
});

test("edge: 충돌은 쓰기 상태와 무관하고 해소 뒤 같은 영역의 반복 경로는 승인할 수 있다", async () => {
  let writes = [fileWrite("written"), { ...fileWrite("error"), region: "r2" }];
  const app = boot({ rpc: { files_sync: () => fileReply(writes) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'writetext("out.txt", "가")'), region("r2", 'writetext("out.txt", "나")')]));
  await settle();
  for (const id of ["r1", "r2"]) assert.match(fileText(fileBox(app, id)), /같은 경로를 두 영역이 씁니다/);
  writes = [fileWrite(), fileWrite(), { ...fileWrite(), region: "r2", path: "other.txt" }];
  await fileBox(app).children[0].listeners.click();
  for (const id of ["r1", "r2"]) {
    assert.doesNotMatch(fileText(fileBox(app, id)), /같은 경로/);
    assert.equal(fileBox(app, id).children[1].children[0].children[1].disabled, false);
  }
});

test("edge: 파일 함수가 없는 문서는 편집·되돌리기·다시 하기 뒤에도 files_sync 0번", async () => {
  const app = boot({ rpc: {
    doc_apply: () => update(["r1"], { changed: [region("r1", "x := 2")] }),
    doc_undo: () => update(["r1"], { changed: [region("r1", "x := 1")] }),
    doc_redo: () => update(["r1"], { changed: [region("r1", "x := 2")] }),
  } });
  await settle();
  app.show(summary("d1", null, [region("r1", "x := 1")]));
  app.row("r1").input.value = "x := 2";
  app.fn("commit", app.row("r1"));
  await settle();
  await app.get("undo").onclick();
  await app.get("redo").onclick();
  await settle();
  assert.equal(app.cmds("files_sync").length, 0);
});

test("edge: 파일 갱신 반영은 edited 를 다시 부르지 않아 files_sync 고리가 없다", async () => {
  const source = 'readcsv("a.csv")';
  const app = boot({ rpc: { files_sync: () => fileReply([fileWrite("written")], [update(["r1"], {
    seq: 1, changed: [region("r1", source)], results: { r1: { text: "값" } },
  })]) } });
  await settle();
  app.run('fileIO.edited = () => { throw Error("파일 갱신에서 edited 를 부름"); }');
  app.show(summary("d1", null, [region("r1", source)]));
  for (let i = 0; i < 5; i++) await settle();
  assert.equal(app.cmds("files_sync").length, 1);
  assert.equal(app.note().textContent, "");
  assert.equal(app.row("r1").result.text, "값");
});

test("regression: 문서를 보일 때 파일 함수 식이 있으면 한 번, 없으면 files_sync 0번", async () => {
  const app = boot({ rpc: { files_sync: () => fileReply([], [update(["r1", "r2"], { results: { r1: { text: "읽은 값" } } })]) } });
  await settle();
  app.show(summary("d1", null, [region("r1", "x := 1")]));
  await settle();
  assert.equal(app.cmds("files_sync").length, 0);
  await app.run("window.padReadIncludes()");
  assert.equal(app.cmds("files_sync").length, 0, "전체 다시 계산도 파일 없는 문서는 안 읽는다");
  app.show(summary("d1", null, [region("r1", 'readcsv("a.csv")'), region("r2", 'lib("표", "행")')]));
  await settle();
  assert.deepEqual(app.cmds("files_sync").map((c) => c.args), [{ id: "d1" }]);
  assert.equal(app.row("r1").result.text, "읽은 값");
});

test("regression: 파일 없는 영역 편집은 0번, 파일 함수 식 편집 확정 뒤에는 한 번", async () => {
  const app = boot({ rpc: {
    files_sync: () => fileReply(),
    doc_apply: (a) => update(["r1", "r2"], { changed: [region(a.op.region, a.op.source)] }),
  } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readtext("a.txt")'), region("r2", "x := 1")]));
  await settle();
  const before = app.cmds("files_sync").length;
  app.row("r2").input.value = "x := 2";
  app.fn("commit", app.row("r2"));
  await settle();
  assert.equal(app.cmds("files_sync").length, before);
  app.row("r1").input.value = 'readjson("b.json")';
  app.fn("commit", app.row("r1"));
  await settle();
  assert.equal(app.row("r1").view.source, 'readjson("b.json")');
  assert.equal(app.cmds("files_sync").length, before + 1);
});

test("regression: 전체 다시 계산은 include 를 다 읽은 뒤 files_sync 를 부른다", async () => {
  let release;
  const app = boot({ rpc: { files_sync: () => fileReply(), doc_kind: () => new Promise((resolve) => { release = resolve; }) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readtext("a.txt")'), { id: "n1", kind: "include", spec: { mode: "defs" } }]));
  await settle();
  const before = app.cmds("files_sync").length;
  const pending = app.run("window.padReadIncludes()");
  await settle();
  assert.equal(app.cmds("files_sync").length, before);
  release({ status: "ok" });
  await pending;
  assert.equal(app.cmds("files_sync").length, before + 1);
});

test("regression: 파일 다시 읽기 요청 두 번은 진행 뒤 한 번으로 합친다", async () => {
  let release;
  let count = 0;
  const app = boot({ rpc: { files_sync: () => ++count === 1 ? new Promise((resolve) => { release = resolve; }) : fileReply() } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readwav("a.wav")')]));
  await settle();
  const refresh = fileBox(app).children[0];
  const pending = refresh.listeners.click();
  refresh.listeners.click();
  assert.equal(count, 1);
  release(fileReply());
  await pending;
  assert.equal(count, 2);
});

test("edge: untrusted 응답은 화면·결과·전역 상태를 바꾸지 않는다", async () => {
  const app = boot({ rpc: { files_sync: () => ({ status: "untrusted", updates: [update(["r1"], { results: { r1: { text: "잘못된 값" } } })] }) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readimage("a.png")')], { results: { r1: { text: "이전 값" } }, warnings: ["신뢰 머리띠"] }));
  const replaced = app.state.replaced;
  await settle();
  assert.equal(app.state.replaced, replaced);
  assert.equal(app.row("r1").result.text, "이전 값");
  assert.equal(app.note().textContent, "신뢰 머리띠");
});

test("regression: approval_needed 단추에서만 승인하고 승인 뒤 새로 읽어 쓴 결과를 보인다", async () => {
  let approved = false;
  const app = boot({ withMath: true, rpc: {
    files_sync: () => fileReply([fileWrite(approved ? "written" : "approval_needed")]),
    files_approve_write: () => { approved = true; return "C:/out.txt"; },
  } });
  await settle();
  app.show(summary("d1", null, [{ ...region("r1", 'writetext("out.txt", "값")'), latex: "x" }]));
  await settle();
  assert.equal(app.cmds("files_approve_write").length, 0);
  app.fn("openField", app.row("r1"));
  assert.ok(fileBox(app), "수식 편집기로 전환해도 단추가 남는다");
  const status = fileBox(app).children[1];
  assert.equal(status.attrs.role, "status");
  await status.children[0].children[1].listeners.click();
  assert.deepEqual(app.cmds("files_approve_write")[0].args, { id: "d1", path: "out.txt" });
  assert.equal(app.cmds("files_sync").length, 2);
  assert.match(fileText(fileBox(app)), /파일에 썼습니다: out.txt/);
});

test("edge: 쓰기 승인 취소 null 은 새로고침을 부르지 않는다", async () => {
  const app = boot({ rpc: { files_sync: () => fileReply([fileWrite()]), files_approve_write: () => null } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'writecsv("out.txt", x)')]));
  await settle();
  await fileBox(app).children[1].children[0].children[1].listeners.click();
  assert.equal(app.cmds("files_sync").length, 1);
  assert.match(fileText(fileBox(app)), /쓰기 승인 필요: out.txt/);
});

test("edge: 다른 문서로 넘어간 뒤 온 파일 응답은 버린다", async () => {
  let release;
  const app = boot({ rpc: { files_sync: () => new Promise((resolve) => { release = resolve; }) } });
  await settle();
  app.show(summary("d1", null, [region("r1", 'readtext("a.txt")')]));
  await settle();
  app.show(summary("d2", null, [region("r1", "x := 2")]));
  release(fileReply([fileWrite()], [update(["r1"], { changed: [region("r1", "낡은 식")], results: { r1: { text: "낡은 값" } } })]));
  await settle();
  assert.equal(app.current().id, "d2");
  assert.equal(app.row("r1").view.source, "x := 2");
  assert.equal(fileBox(app), undefined);
  assert.equal(app.cmds("doc_summary").length, 0);
});

test("regression: 영역 id 없는 낡은 파일 갱신도 새 요약으로 결과·식을 맞춘다", async () => {
  const source = 'readtext("a.txt")';
  const app = boot({ rpc: {
    files_sync: () => fileReply([], [update(["r1"], { seq: 1, results: { r1: { text: "낡은 값" } } })]),
    doc_summary: () => summary("d1", null, [region("r1", source)], { seq: 4, results: { r1: { text: "최신 값" } } }),
  } });
  await settle();
  app.show(summary("d1", null, [region("r1", source)], { seq: 3 }));
  await settle();
  assert.equal(app.cmds("doc_summary").length, 1);
  assert.equal(app.row("r1").result.text, "최신 값");
  assert.equal(app.current().seq, 4);
});

test("regression: 가상화로 안 그린 식도 파일을 읽고 나중에 그릴 때 문서별 쓰기 상태를 보인다", async () => {
  const app = boot({ withVirtual: { create: ({ getDoc, mount }) => ({
    prepare: (row) => row, sync() {}, invalidate() {},
    reveal: (id) => { const row = getDoc().rows.get(id); if (!row.materialized) mount(row); return row; },
  }) }, rpc: { files_sync: (a) => fileReply([fileWrite(a.id === "d1" ? "approval_needed" : "written")]) } });
  await settle();
  const views = [region("r1", 'writetext("out.txt", "값")')];
  app.show(summary("d1", null, views));
  await settle();
  assert.equal(app.row("r1").materialized, false);
  assert.equal(fileBox(app), undefined);
  app.run('window.padRevealRegion("r1")');
  assert.match(fileText(fileBox(app)), /쓰기 승인 필요: out.txt/);
  app.show(summary("d2", null, views));
  await settle();
  app.run('window.padRevealRegion("r1")');
  assert.match(fileText(fileBox(app)), /파일에 썼습니다: out.txt/);
  assert.doesNotMatch(fileText(fileBox(app)), /승인 필요/);
});

test("regression: 수식칸 확정은 LaTeX 가 아닌 변환된 source 의 파일 함수만 보고 새로 읽는다", async () => {
  const source = 'readcsv("a.csv")';
  const app = boot({ withMath: true, rpc: {
    doc_latex_to_text: () => source,
    doc_apply: () => update(["r1"], { changed: [{ ...region("r1", source), latex: "파일 식" }] }),
    files_sync: () => fileReply(),
  } });
  await settle();
  app.show(summary("d1", null, [{ ...region("r1", "x"), latex: "x" }]));
  app.fn("openField", app.row("r1"));
  app.row("r1").field.value = "파일 식";
  app.fn("commit", app.row("r1"));
  await settle();
  assert.equal(app.row("r1").view.source, source);
  assert.equal(app.cmds("files_sync").length, 1);
});

// 아래 격자 연결 시험은 파일 끝에 둔다. 앞부분을 잘라 쓰는 다른 시험의 boot 계약을 지킨다.
function gridApp(kind, options = {}) {
  const app = boot(options);
  app.run(`
    window.document = document;
    window.TextEncoder = class { encode(text) { return new Uint8Array(unescape(encodeURIComponent(text)).length); } };
    const createGridElement = document.createElement;
    document.createElement = (tag) => {
      const el = createGridElement(tag);
      el.tagName = tag; el.ownerDocument = document; el.style = {};
      el.getContext = () => null;
      el.matches = (selector) => selector.split(", ").some((s) => s === "." + el.className);
      return el;
    };
  `);
  // 실제 종류 스크립트가 기대하는 전역만 시험 VM에 공급한다(앱 전역은 추가하지 않는다).
  app.run('const TextEncoder = window.TextEncoder;');
  for (const file of ["table", "sheet"]) app.run(fs.readFileSync(path.join(__dirname, `../web/regions/${file}.js`), "utf8"));
  const spec = kind === "sheet" ? { cells: { A1: "1" } } : { columns: [{ name: "값" }], cells: [["1"]] };
  app.show(summary("d1", "C:/grid.odpad", [{ id: "g1", kind, spec }]));
  const row = app.row("g1"), grid = row[kind];
  if (kind === "table") grid.open(2, 0); else grid.open();
  return { app, row, grid };
}

for (const kind of ["sheet", "table"]) {
  test(`regression: H2 ${kind} pending·저장 flush는 실제 row.edit op 응답 뒤 저장`, async () => {
    let release;
    const { app, grid } = gridApp(kind, { rpc: { doc_apply: () => new Promise((r) => { release = r; }) } });
    await settle(); grid.input.value = "초안";
    assert.equal(app.run('pending(current.rows.get("g1"))'), true);
    const saving = app.get("save").onclick(); await settle();
    assert.equal(app.cmds("doc_apply").length, 1); assert.equal(app.cmds("doc_save").length, 0);
    const op = app.cmds("doc_apply")[0].args.op;
    assert.equal(op.kind, kind); assert.equal(op.region, "g1");
    release(update(["g1"], { changed: [{ id: "g1", kind, spec: op.spec }] }));
    await saving; assert.equal(app.cmds("doc_save").length, 1); assert.equal(app.run('pending(current.rows.get("g1"))'), false);
  });

  test(`edge: H2 ${kind} flush 거절은 저장·닫기·문서 되돌리기를 막고 초안 보존`, async () => {
    const { app, grid } = gridApp(kind, { rpc: { doc_apply: () => new Error("잠긴 격자") } });
    await settle(); grid.input.value = "보존";
    assert.equal(await app.fn("flush"), false); assert.equal(app.run('pending(current.rows.get("g1"))'), true);
    await app.get("save").onclick(); assert.equal(app.cmds("doc_save").length, 0);
    await app.get("undo").onclick(); await settle(); assert.equal(app.cmds("doc_undo").length, 0);
    assert.equal(await app.fn("switchTo", "d2"), false); assert.equal(app.cmds("doc_summary").length, 0);
    await app.fn("closeCurrent"); assert.equal(app.current().id, "d1"); assert.equal(app.state.destroyed, 0);
    assert.equal(app.cmds("doc_close").length, 0); assert.equal(grid.input.value, "보존");
  });

  test(`regression: M2 ${kind} 입력 중 Ctrl+Z·Y·Shift+Z는 입력칸의 기본 undo`, async () => {
    const { app, grid } = gridApp(kind); await settle(); grid.input.focus();
    for (const text of ["1", "초안"]) for (const [key, shiftKey] of [["z", false], ["y", false], ["z", true]]) for (const modifier of ["ctrlKey", "metaKey"]) {
      grid.input.value = text;
      const e = app.docKey(key, { [modifier]: true, shiftKey });
      assert.equal(e.defaultPrevented, false); assert.equal(e.stopped, false);
      // 실제 전파 순서: 문서 캡처 다음 입력칸 처리기. 기본 동작은 막지 않고 버블만 멈춘다.
      grid.input.listeners.keydown(e); assert.equal(e.stopped, true); assert.equal(e.defaultPrevented, false);
    }
    await settle(); assert.equal(app.cmds("doc_undo").length, 0); assert.equal(app.cmds("doc_redo").length, 0);
  });

  test(`regression: H2 ${kind} 문서 undo는 초안 확정 응답 뒤에 전송`, async () => {
    let release;
    const { app, grid } = gridApp(kind, { rpc: {
      doc_apply: () => new Promise((r) => { release = r; }),
      doc_undo: () => update(["g1"]),
    } });
    await settle(); grid.input.value = "2";
    const undoing = app.get("undo").onclick(); await settle();
    assert.equal(app.cmds("doc_apply").length, 1); assert.equal(app.cmds("doc_undo").length, 0);
    const op = app.cmds("doc_apply")[0].args.op;
    release(update(["g1"], { changed: [{ id: "g1", kind, spec: op.spec }] })); await undoing;
    assert.equal(app.cmds("doc_undo").length, 1);
  });

  test(`regression: H2 ${kind} 탭 전환은 초안 확정 응답 뒤 요약을 읽음`, async () => {
    let release;
    const { app, grid } = gridApp(kind, { rpc: {
      doc_apply: () => new Promise((r) => { release = r; }),
      doc_summary: () => summary("d2", "C:/other.odpad"),
    } });
    await settle(); grid.input.value = "옮기기 전";
    const switching = app.fn("switchTo", "d2"); await settle();
    assert.equal(app.cmds("doc_summary").length, 0); assert.equal(app.current().id, "d1");
    const op = app.cmds("doc_apply")[0].args.op;
    release(update(["g1"], { changed: [{ id: "g1", kind, spec: op.spec }] }));
    assert.equal(await switching, true); assert.equal(app.current().id, "d2");
    assert.equal(app.cmds("doc_summary").length, 1);
  });
}

// P6: 계산 제어(calc_ctl.js)를 앱에 붙였다 — F5 전체(끝나면 include 를 모두 다시 읽음)·F9 지금 계산·계산 중 Esc 중지. 응답은 doc_apply 와 같은 patch 로 그린다.
test("regression: F5 는 calc_now(full)+include 전체 다시 읽기, F9 는 calc_now(full 아님)만, 계산 중 Esc 는 calc_cancel", async () => {
  const inc = { section: "s", id: "n1", kind: "include", spec: { path: "n1.odpad", mode: "defs" } };
  let release;
  const app = boot({ withCalc: true, rpc: {
    calc_now: () => new Promise((r) => { release = () => r(update(["n1", "y"], { results: { y: { text: "9 m" } }, calc: { auto: true, stale: false } })); }),
    doc_kind: () => ({ status: "ok", mode: "defs", lines: [] }),
  } });
  await settle();
  app.show(summary("d1", null, [inc, region("y", "y := 9 m")]));
  await settle();
  const f9 = app.docKey("F9");
  assert.equal(f9.defaultPrevented, true);
  await settle();
  assert.deepEqual(app.cmds("calc_now").map((c) => c.args), [{ id: "d1", full: false }], "F9: 지금 문서·full 아님");
  app.docKey("Escape");
  assert.equal(app.cmds("calc_cancel").length, 1, "계산 중 Esc 는 편집 대기열을 거치지 않고 중지를 보낸다");
  release();
  await settle(); await settle();
  assert.equal(app.row("y").result?.text, "9 m", "응답이 화면에 닿는다");
  assert.equal(app.cmds("doc_kind").length, 0, "F9 는 include 를 다시 읽지 않는다");
  app.docKey("F5");
  await settle();
  release();
  await settle(); await settle();
  assert.deepEqual(app.cmds("calc_now").map((c) => c.args.full), [false, true]);
  assert.deepEqual(app.cmds("doc_kind").map((c) => c.args.args.region), ["n1"], "F5 가 끝나면 padReadIncludes 가 include 를 읽는다");
  app.docKey("F9", { ctrlKey: true });
  await settle();
  assert.equal(app.cmds("calc_now").length, 2, "Ctrl+F9 는 받지 않는다");
});

test("키워드 숨김: 스위치 단추(aria-checked)는 켜기·끄기 op 하나씩만 보내고 응답의 hide_keywords 로 상태를 읽는다, 글 영역에는 없다", async () => {
  let on = false;
  const app = boot({ rpc: { doc_apply: () => update(["r1", "t1"], { changed: [{ ...region("r1"), hide_keywords: on }] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [{ ...region("r1"), hide_keywords: false }, { section: "s", id: "t1", kind: "text", source: "", body: null }]));
  assert.equal(app.tool("r1", "hidekw").attrs.role, "switch");
  assert.equal(app.tool("r1", "hidekw").attrs["aria-checked"], "false");
  assert.equal(app.tool("t1", "hidekw"), undefined, "수식 영역만");
  on = true;
  app.click(app.tool("r1", "hidekw"));
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op), [{ op: "set_hide_keywords", region: "r1", on: true }]);
  assert.equal(app.tool("r1", "hidekw").attrs["aria-checked"], "true");
  on = false;
  app.click(app.tool("r1", "hidekw"));
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op).at(-1), { op: "set_hide_keywords", region: "r1", on: false });
  assert.equal(app.cmds("doc_apply").length, 2, "누를 때마다 편집 하나");
  assert.equal(app.tool("r1", "hidekw").attrs["aria-checked"], "false");
});

test("값 고정: 수식 영역 단추를 누르면 calc_capture 를 그 영역 id 로 한 번 보내고 응답을 그린다, 글 영역에는 없고 오류는 알린다", async () => {
  let fail = null;
  const app = boot({ rpc: { calc_capture: () => fail ?? update(["r1", "t1"], { changed: [{ ...region("r1"), source: "x := 2" }] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1"), { section: "s", id: "t1", kind: "text", source: "", body: null }]));
  assert.equal(app.tool("t1", "capture"), undefined, "수식 영역만");
  assert.match(app.tool("r1", "capture").attrs["aria-label"], /값 고정/);
  app.click(app.tool("r1", "capture"));
  await settle();
  assert.deepEqual(app.cmds("calc_capture").map((c) => c.args), [{ id: "d1", region: "r1" }]);
  assert.equal(app.row("r1").view.source, "x := 2", "응답의 편집이 화면에 반영된다");
  fail = new Error("실수 스칼라 결과만 고정할 수 있습니다");
  app.click(app.tool("r1", "capture"));
  await settle();
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /실수 스칼라/);
});

test("값 고정: 미확정 입력의 확정이 실패하면 calc_capture 를 부르지 않고 그 오류를 그대로 둔다", async () => {
  const app = boot({ rpc: { doc_apply: () => Promise.reject("문법 오류"), calc_capture: () => update(["r1"], { changed: [{ ...region("r1"), source: "x := 2" }] }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1", "x := 2")]));
  app.row("r1").input.value = "x := 3+3";
  app.click(app.tool("r1", "capture"));
  await settle(); await settle();
  assert.equal(app.cmds("calc_capture").length, 0, "확정 실패면 고정하지 않는다");
  assert.equal(app.note().className, "error");
  assert.match(app.note().textContent, /문법 오류/);
});

// Codex p6a-rv1(P6 고침): F5 는 질문이 떠 있어도 막고, F9 는 고치던 칸을 먼저 확정하고, 전체 계산은 시작한 문서의 include 를 읽고, 숨김 단추는 빠른 두 번을 모두 반영한다.
test("regression: 질문(대화상자)이 떠 있어도 F5 는 새로고침이 막히고 계산은 시작하지 않는다", async () => {
  const app = boot({ withCalc: true });
  await settle();
  app.show(summary("d1", null, [region("y", "y := 9 m")]));
  await settle();
  void app.run("ask('질문', ['닫기'])");
  await settle();
  const e = app.docKey("F5");
  assert.equal(e.defaultPrevented, true);
  await settle();
  assert.equal(app.cmds("calc_now").length, 0);
});

test("regression: F9 는 고치던 칸을 기존 확정 길로 먼저 확정한 뒤 계산하고, 확정이 실패하면 계산하지 않는다", async () => {
  let fail = false;
  const app = boot({ withCalc: true, rpc: {
    doc_apply: () => (fail ? Promise.reject("문법 오류") : update(["r1"], { changed: [region("r1", "y")] })),
    calc_now: () => update(["r1"], { calc: { auto: true, stale: false } }),
  } });
  await settle();
  app.show(summary("d1", null, [region("r1", "x")]));
  const input = app.row("r1").input;
  input.value = "y";
  app.docKey("F9");
  await settle(); await settle();
  assert.deepEqual(app.calls.map((c) => c.cmd).filter((c) => c === "doc_apply" || c === "calc_now"), ["doc_apply", "calc_now"]);
  assert.equal(app.cmds("doc_apply")[0].args.op.source, "y");
  fail = true;
  input.value = "z";
  app.docKey("F9");
  await settle(); await settle();
  assert.equal(app.cmds("calc_now").length, 1, "확정 실패면 두 번째 계산은 없다");
});

test("regression: 전체 계산 응답을 기다리는 동안 다른 문서로 바뀌면 그 문서의 include 를 읽지 않는다", async () => {
  const inc = (id) => ({ section: "s", id, kind: "include", spec: { path: `${id}.odpad`, mode: "defs" } });
  let release;
  const app = boot({ withCalc: true, rpc: {
    calc_now: () => new Promise((r) => { release = () => r(update(["n1"], { calc: { auto: true, stale: false } })); }),
    doc_kind: () => ({ status: "ok", mode: "defs", lines: [] }),
  } });
  await settle();
  app.show(summary("d1", null, [inc("n1")]));
  await settle();
  app.docKey("F5");
  await settle();
  app.show(summary("d2", null, [inc("n2")]));
  await settle();
  const before = app.cmds("doc_kind").length;
  release();
  await settle(); await settle();
  assert.equal(app.cmds("doc_kind").length, before, "d1 계산이 끝나도 지금 보이는 d2 의 include 를 다시 읽지 않는다");
});

test("regression: 숨김 단추를 응답 전에 두 번 눌러도 켜기·끄기가 차례로 나가고 끝 상태는 꺼짐", async () => {
  let on = false;
  const app = boot({ rpc: { doc_apply: (a) => { on = a.op.on; return update(["r1"], { changed: [{ ...region("r1"), hide_keywords: on }] }); } } });
  await settle();
  app.show(summary("d1", null, [{ ...region("r1"), hide_keywords: false }]));
  app.click(app.tool("r1", "hidekw"));
  app.click(app.tool("r1", "hidekw"));
  await settle(); await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.on), [true, false]);
  assert.equal(app.tool("r1", "hidekw").attrs["aria-checked"], "false");
});

test("regression: 대입값 단추를 응답 전에 두 번 눌러도 켜기·끄기가 차례로 나가고 끝 상태는 꺼짐", async () => {
  let on = false;
  const app = boot({ rpc: { doc_apply: (a) => { on = a.op.on; return update(["r1"], { changed: [{ ...region("r1"), show_steps: on }] }); } } });
  await settle();
  app.show(summary("d1", null, [{ ...region("r1"), show_steps: false }]));
  app.click(app.tool("r1", "steps"));
  app.click(app.tool("r1", "steps"));
  await settle(); await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.on), [true, false]);
  assert.equal(app.tool("r1", "steps").attrs["aria-pressed"], "false");
});

// Codex p6a-rv2 회귀 3: 응답 전에 되돌리기를 끼우면 '마지막으로 보낸 값'을 잊고 화면 값의 반대를 다시 보낸다.
test("regression: 숨김 단추를 누르고 응답 전에 되돌린 뒤 다시 누르면 켜기가 다시 나간다", async () => {
  let release;
  const held = new Promise((r) => { release = r; });
  const app = boot({ rpc: {
    doc_apply: async () => { await held; return update(["r1"]); },
    doc_undo: () => update(["r1"]),
  } });
  await settle();
  app.show(summary("d1", null, [{ ...region("r1"), hide_keywords: false }]));
  app.click(app.tool("r1", "hidekw"));
  app.docKey("z", { ctrlKey: true });
  app.click(app.tool("r1", "hidekw"));
  release();
  await settle(); await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.on), [true, true]);
});

test("회귀: 값 고정 확정을 기다리는 사이 탭이 바뀌면 바뀐 문서에는 calc_capture 를 부르지 않는다", async () => {
  let release;
  const held = new Promise((r) => (release = r));
  const app = boot({ rpc: { doc_apply: () => held, calc_capture: (a) => update(["r1"], { id: a.id }) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1", "x := 2")]));
  app.row("r1").input.value = "x := 3+3";
  app.click(app.tool("r1", "capture")); // d1 의 확정을 기다리는 중
  await settle();
  app.show(summary("d2", "C:/b.odpad", [region("r1", "x := 9")])); // 같은 영역 id r1 을 가진 다른 문서로 탭 전환
  release(update(["r1"]));
  await settle(); await settle();
  assert.equal(app.cmds("calc_capture").length, 0, "탭이 바뀌었으면 d2 의 r1 을 고정하지 않는다");
});

test("알림: say 는 공용 토스트로 가고 true=오류·문자열=그 단계·빈 글은 내지 않는다(R0721)", async () => {
  const app = boot();
  await settle();
  app.fn("say", "저장 실패", true);
  app.fn("say", "내보냈습니다", "ok");
  app.fn("say", "주의", "warn");
  app.fn("say", "안내", false);
  app.fn("say", "");
  assert.deepEqual(app.toasts, [
    { text: "저장 실패", level: "error" },
    { text: "내보냈습니다", level: "ok" },
    { text: "주의", level: "warn" },
    { text: "안내", level: "info" },
  ]);
});
