// 계산 제어(W4-8 X8): 자동 계산 켜기·끄기, 지금 계산(F9), 전체 다시 계산(F5), 계산 중지(Esc), 시스템 변수 화면.
// 엔진·명령은 Rust(calc_*)가 맡고 이 파일은 키·단추·표만 그린다. 참고처: Fluent 2(PC 프로그램 도구 창).
// 붙이는 쪽(app.js)이 할 일: create({document, invoke, getId, apply, say}) 한 번과 index.html 의 script 줄 하나.
//  - onFull(id): 전체 다시 계산(F5) 응답을 적용한 뒤, 계산을 시작한 문서 id 로 부르는 함수(선택) — app.js 는 window.padReadIncludes 를 넘긴다.
//  - before: F5·F9 로 계산을 시작하기 전에 부르는 함수(선택) — 미확정 입력을 확정하고 false 를 돌려주면 계산하지 않는다.
//  - invoke: Tauri invoke, getId: 지금 문서 id(없으면 null), apply: doc_apply 응답과 같은 갱신 JSON 을 화면에 적용, say: 메시지 줄.
//  - '중지'는 명령 대기열을 거치지 않고 곧장 보낸다(계산 중에도 처리되도록 Rust 가 Docs 잠금 없이 받는다).
(function (root) {
  const KEYS = { F5: { cmd: "calc_now", args: { full: true } }, F9: { cmd: "calc_now", args: { full: false } } };

  function create({ document, invoke, getId, apply, say = () => {}, onFull = null, before = null }) {
    let running = 0;
    let state = null;
    const views = new Set();

    const refresh = () => views.forEach((view) => view());

    async function run(cmd, args = {}) {
      const id = getId();
      if (id == null) return false;
      running += 1;
      refresh();
      try {
        const update = await invoke(cmd, { id, ...args });
        apply(update);
        if (cmd === "calc_now" && args.full) await onFull?.(id); // 전체 다시 계산: 화면 밖 include 를 포함해 모두 다시 읽는다(app.js padReadIncludes)
        state = update.calc ? { ...state, ...update.calc } : state;
        return true;
      } catch (e) {
        say(String(e), true);
        return false;
      } finally {
        running -= 1;
        refresh();
      }
    }

    async function load() {
      const id = getId();
      if (id == null) return null;
      try {
        state = await invoke("calc_state", { id });
      } catch (e) {
        say(String(e), true);
      }
      refresh();
      return state;
    }

    const stop = () => (running ? invoke("calc_cancel") : Promise.resolve());

    let starting = false;
    // 캡처 단계: 대화상자·수식칸 같은 안쪽 처리기가 전파를 끊기 전에 받는다. F5(웹뷰 새로고침)는 어디서든 막는다.
    document.addEventListener("keydown", async (e) => {
      if (e.key === "Escape" && !isImeKeyEvent(e) && running) {
        e.preventDefault();
        e.stopPropagation(); // 계산 중 Esc 는 중지가 먼저 — 수식칸 편집 취소로 넘기지 않는다
        stop();
        return;
      }
      if (e.key === "Escape" && !isImeKeyEvent(e) && starting) invoke("calc_cancel"); // 확정이 부른 자동 계산도 멈춘다. Esc 는 기존 처리기로 그대로 넘긴다(확정 중 뜬 질문을 닫을 수 있게)
      const key = KEYS[e.key];
      if (!key || e.ctrlKey || e.metaKey || e.altKey) return;
      if (e.key === "F9" && e.target?.closest?.(".drawing")) return; // 도면 영역에 포커스가 있으면 F9 는 AutoCAD 뜻(격자 스냅). F5 는 어디서든 패드 몫
      e.preventDefault();
      if (running || starting) return;
      const id = getId();
      starting = true;
      try {
        if (before && (await before()) === false) return; // 확정 실패(문법 오류 등)는 그 길이 이미 보였다
      } finally {
        starting = false;
      }
      if (!running && getId() === id) run(key.cmd, key.args).then(load); // 확정을 기다리는 사이 문서가 바뀌었으면 계산하지 않는다(키를 누른 문서가 아니다)
    }, true);

    function button(label, onclick) {
      const b = document.createElement("button");
      b.className = "btn";
      b.textContent = label;
      b.onclick = onclick;
      return b;
    }

    /** 도구 창 하나: 옵션·실행 단추·상태 줄·시스템 변수 표. 문서가 바뀌면 `load()` 로 다시 채운다. */
    function panel() {
      const box = document.createElement("div");
      const auto = document.createElement("input");
      auto.type = "checkbox";
      auto.setAttribute("aria-label", "자동 계산");
      auto.onchange = () => run("calc_set_auto", { auto: auto.checked }).then(load);
      const label = document.createElement("label");
      label.append(auto, " 자동 계산");
      const now = button("지금 계산 (F9)", () => run("calc_now", { full: false }).then(load));
      const full = button("전체 다시 계산 (F5)", () => run("calc_now", { full: true }).then(load));
      const halt = button("중지 (Esc)", stop);
      const status = document.createElement("p");
      status.setAttribute("role", "status");
      const table = document.createElement("table");
      table.setAttribute("aria-label", "시스템 변수");

      views.add(() => {
        auto.checked = state ? state.auto !== false : true;
        auto.disabled = running > 0;
        now.disabled = full.disabled = running > 0;
        halt.disabled = running === 0;
        status.textContent = running ? "계산 중" : state?.stale ? "계산하지 않은 편집이 있습니다" : "";
        table.replaceChildren(
          ...(state?.vars ?? []).map((v) => {
            const row = document.createElement("tr");
            const cells = [v.name, v.region ? v.result?.text ?? v.result?.error ?? "" : v.default == null ? "정의 없음" : `${v.default} (기본값)`];
            for (const text of cells) {
              const cell = document.createElement("td");
              cell.textContent = text;
              row.append(cell);
            }
            return row;
          }),
        );
      });
      box.append(label, now, full, halt, status, table);
      refresh();
      return box;
    }

    return { run, stop, load, panel, get running() { return running > 0; } };
  }

  if (typeof module === "object" && module.exports) {
    module.exports = { create };
  } else {
    root.PadCalc = { create };
  }
})(typeof window !== "undefined" ? window : globalThis);
