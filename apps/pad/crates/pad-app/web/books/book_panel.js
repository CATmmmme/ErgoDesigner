// 교재 판(교재 팩 설계서 S2, docs/교재-팩.md 2-1·2-4·2-5·2-6): 설치된 BOOK 팩의 교재를 겹침 판의 sandbox 틀(iframe)로 읽는다.
//  · 틀 주소는 전용 체계 `ergobook`(Rust `book_serve`) — 교재 html 은 팩 서명이 덮는 파일뿐이고 응답마다 sha256 을 다시 대조한다. 틀에는 패드 명령·파일·네트워크 통로가 없다(출처 null·CSP·sandbox).
//  · 틀→부모 메시지는 `books/state.js accept` 의 검사를 통과한 것만(ready·pos), 나머지는 조용히 버린다.
//  · 멈춤 대처 세 겹: 틀을 열기 전 `opening` 표시 → `ready` 로 지움 → 5초 안에 `ready` 가 없으면 '응답이 없어요' 안내 · 지난번 열다 멈춘 장은 이번에 스크립트를 끄고 연다 · 켤 때 판을 자동으로 열지 않는다.
//  · 틀 높이: 틀 요소 height:100% + 판의 ResizeObserver 가 크기가 바뀔 때 틀 높이를 다시 적는다(열린 뒤 창 크기가 바뀌어도 아래가 비지 않게, 2-5).
//  · 색: 틀 요소는 바탕을 깔지 않고 `color-scheme` 만 앱 테마와 같게 둔다. 테마가 바뀌면 틀에 `theme` 메시지를 보내 다시 열지 않고 색만 바꾼다.
// 글은 모두 textContent 로 넣는다. 고전 스크립트: window.padBooks.
(function (root) {
  const S = root.padBookState || (typeof require === "function" ? require("./state.js") : null);
  const D = root.padCiteDialog || (typeof require === "function" ? require("./cite_dialog.js") : null);
  const P = root.padPanel || (typeof require === "function" ? require("../workbench/panel.js") : null);

  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const button = (document, cls, text, onclick) => {
    const b = ce(document, "button", cls, text);
    b.type = "button";
    if (onclick) b.addEventListener("click", onclick);
    return b;
  };

  /** 스크립트를 끈 선택은 세션 메모리만(2-4) — 판을 닫았다 열어도 이 세션 동안 유지 */
  let sessionOff = false;
  /** 지금 떠 있는 판의 핸들(없으면 null) — 시험·점검이 상태를 읽는 길 */
  let live = null;

  /**
   * 판을 연다. ctx: `{document, invoke, theme(), accent(), openPacks(), importPack(), now?, edit?(op), insertAt?(), hasDoc?()}` — theme()은 "dark"|"light", accent()는 "#rrggbb"|null. `edit` 가 있고 문서가 열려 있을 때만 [인용] 이 켜진다.
   * opts: `{returnFocus, start, anchor}`(start = 처음 열 장 키 `<팩>/<책>/<장>`, 없으면 마지막 연 장 → 첫 장. anchor = 열린 뒤 `goto` 로 보낼 인용 앵커 — [교재에서 열기]).
   * 돌려주는 핸들: `{panel, show(key, {scripts}), stats(), reload()}`.
   */
  function open(ctx, { returnFocus = null, start = null, anchor = null } = {}) {
    const document = ctx.document;
    const win = document.defaultView || root;
    const now = ctx.now || (() => Date.now());
    const panel = P.open({ document, title: "교재", label: "교재 — 목차·본문", className: "wb-ebook", returnFocus, onClose: () => { leave(); return true; } });
    const run = { index: null, state: null, list: [], key: null, frame: null, ready: false, step: null, gate: S.createGate(), loads: S.createLoadCounter(), navs: 0, navKey: null, watch: null, pending: false, plan: null, closed: false, message: "", citeReq: null, citeWait: null, dialog: null, goto: anchor, restore: null };

    // ---- 머리: 목차 단추(좁은 폭) · 스크립트 스위치 · 닫기 ----
    const tocBtn = button(document, "wb-btn wb-toc-btn", "목차", () => { work.classList.toggle("toc-open"); tocBtn.setAttribute("aria-expanded", String(work.classList.contains("toc-open"))); });
    tocBtn.setAttribute("aria-expanded", "false");
    const scriptBtn = button(document, "wb-btn eb-script", "", () => { sessionOff = !sessionOff; paintSwitch(); if (run.key) show(run.key, { scripts: !sessionOff }); });
    scriptBtn.title = "끄면 교재 안 계산 위젯이 멈춥니다 — 글·식·그림은 그대로 보입니다";
    scriptBtn.dataset.fk = "eb-script";
    const closeBtn = button(document, "wb-btn", "닫기", () => panel.close("close"));
    const citeBtn = button(document, "wb-btn eb-cite", "인용", () => openCite());
    citeBtn.dataset.fk = "eb-cite";
    citeBtn.title = "지금 보는 단계를 문서에 인용 영역으로 넣어요";
    panel.head.append(ce(document, "span", "wb-grow"), tocBtn, scriptBtn, citeBtn, closeBtn);
    const paintCite = () => {
      const can = !!(ctx.edit && (!ctx.hasDoc || ctx.hasDoc()) && run.cite && run.cite.cite);
      citeBtn.disabled = !can;
      citeBtn.title = !ctx.edit || (ctx.hasDoc && !ctx.hasDoc()) ? "문서를 연 뒤에 인용할 수 있어요" : run.cite && run.cite.cite ? "지금 보는 단계를 문서에 인용 영역으로 넣어요" : "이 장에는 인용 자료가 없어요";
    };
    const paintSwitch = () => {
      scriptBtn.textContent = sessionOff ? "스크립트 꺼짐" : "스크립트 켜짐";
      scriptBtn.setAttribute("aria-pressed", String(!sessionOff));
      paintCite();
    };
    paintSwitch();

    const work = ce(document, "div", "eb-work");
    const toc = ce(document, "nav", "eb-toc");
    toc.setAttribute("aria-label", "교재 목차");
    const main = ce(document, "div", "eb-main");
    const stage = ce(document, "div", "eb-stage");
    const foot = ce(document, "div", "eb-foot");
    const prev = button(document, "wb-btn eb-prev", "← 이전 장", () => go(-1));
    const next = button(document, "wb-btn eb-next", "다음 장 →", () => go(1));
    const where = ce(document, "span", "eb-where");
    where.setAttribute("role", "status");
    foot.append(prev, where, next);
    main.append(stage, foot);
    work.append(toc, main);
    panel.body.append(work);

    const go = (step) => { const n = S.neighbor(run.list, run.key, step); if (n) show(n.key); };
    const memo = (key) => S.memoOf(run.state, key);
    // 저장은 사슬 하나로 이어 보낸다 — 기다리지 않는 `{opening:false}` 와 기다리는 `{opening:true}` 가 async 명령에서 순서가 뒤바뀌면 정상 장이 '멈춤'으로 남는다(결함 찾기 2회차 3번).
    let saveChain = Promise.resolve();
    const save = (args) => (saveChain = saveChain.then(() => ctx.invoke("book_state_set", args)).then((s) => { if (s && s.items && !run.closed) run.state = s; }, () => { /* 진도는 편의 — 저장이 안 돼도 읽기는 계속 */ }));

    // ---- 목차 ----
    function paintToc() {
      const focused = toc.contains(document.activeElement) ? document.activeElement.dataset.fk : null; // 목차를 다시 그려도 초점이 같은 장 단추에 남게
      const kids = [];
      for (const p of run.index.packs) {
        for (const b of p.books) {
          const det = ce(document, "details", "wb-toc-part");
          const sum = ce(document, "summary", "wb-toc-h", b.title);
          det.append(sum);
          const ul = ce(document, "ul", "wb-toc-list");
          for (const c of b.chapters) {
            const key = S.keyOf(p.pack, b.id, c.id);
            const m = memo(key);
            const on = key === run.key;
            const btn = button(document, `wb-entry${on ? " on" : ""}`, "", () => { work.classList.remove("toc-open"); tocBtn.setAttribute("aria-expanded", "false"); show(key); });
            btn.dataset.fk = `chapter:${key}`;
            if (on) btn.setAttribute("aria-current", "true");
            btn.append(ce(document, "span", "wb-entry-t", c.title));
            const note = m.opening && !on ? "지난번 열다 멈춤" : key === (run.state && run.state.last) ? "마지막으로 연 장" : "";
            if (note) btn.append(ce(document, "span", "wb-entry-s", note));
            const li = ce(document, "li");
            li.append(btn);
            ul.append(li);
            if (on) det.open = true;
          }
          det.append(ul);
          kids.push(det);
        }
      }
      if (!kids.length) kids.push(ce(document, "p", "wb-dim", "목록이 비었어요"));
      if (run.index.problems.length) kids.push(ce(document, "p", "wb-dim", `읽지 못한 교재 ${run.index.problems.length}건 — 팩을 다시 가져오세요`));
      toc.replaceChildren(...kids);
      if (!toc.querySelector("details[open]")) toc.querySelector("details")?.setAttribute("open", "");
      if (focused) [...toc.querySelectorAll("[data-fk]")].find((b) => b.dataset.fk === focused)?.focus({ preventScroll: true });
    }

    function paintFoot() {
      const cur = run.list.find((c) => c.key === run.key);
      where.textContent = cur ? `${cur.bookTitle} · ${cur.title}` : "";
      prev.disabled = !S.neighbor(run.list, run.key, -1);
      next.disabled = !S.neighbor(run.list, run.key, 1);
    }

    // ---- 틀 ----
    const themeNow = () => (ctx.theme ? ctx.theme() : "dark");
    const accentNow = () => (ctx.accent ? ctx.accent() : null);
    function say(text, actions = []) {
      main.querySelector(".eb-notice")?.remove();
      if (!text) return;
      const box = ce(document, "div", "eb-notice");
      box.setAttribute("role", "status");
      box.append(ce(document, "span", "eb-notice-t", text));
      for (const [label, fn] of actions) box.append(button(document, "wb-btn", label, fn));
      main.insertBefore(box, stage); // 본문 위 띠 — 틀을 가리지 않는다(틀은 남은 높이를 채운다)
    }
    function stopWatch() { if (run.watch) { win.clearTimeout(run.watch); run.watch = null; } if (run.settle) { win.clearTimeout(run.settle); run.settle = null; } }
    /** 이 장을 떠난다(다른 장으로 가기·판 닫기): 감시를 멈추고 열다 멈춤 표시(`opening`)를 지운다 — `ready` 가 와도 지우지 않고 여기서 지워서, `ready` 를 보낸 뒤 멈춘 교재(앱을 강제로 닫게 되는 경우)도 다음에 스크립트를 끄고 열린다. 5초 감시가 이미 '응답 없음'을 낸 장(`timedOut`)은 지우지 않는다. 마지막 위치도 쓴다. */
    function leaveChapter() {
      stopWatch();
      if (!run.key) return;
      const args = { key: run.key };
      if (!run.timedOut && run.plan && run.plan.scripts) {
        args.opening = false;
        const it = run.state && run.state.items && run.state.items[run.key];
        if (it) it.opening = false; // 저장 응답이 오기 전에 같은 장을 다시 열어도 '지난번 멈춤'으로 읽지 않게
      }
      if (run.step && run.step !== memo(run.key).step) args.step = run.step;
      if (Object.keys(args).length > 1) save(args);
      run.pending = false;
    }
    function leave() { if (live && live.panel === panel) live = null; run.closed = true; run.dialog?.close(); dropCite(null); leaveChapter(); win.removeEventListener("message", onMessage); win.removeEventListener("focus", onFocus); observer?.disconnect(); watcher?.disconnect(); }

    async function show(key, { scripts } = {}) {
      const c = run.list.find((x) => x.key === key);
      if (!c || run.closed) return;
      leaveChapter();
      run.dialog?.close();
      dropCite(null);
      say("");
      const m = memo(key);
      const plan = scripts === undefined ? S.scriptPlan(m, sessionOff) : { scripts, why: null };
      if (run.navKey !== key) { run.navKey = key; run.navs = 0; }
      run.key = key; run.ready = false; run.step = null; run.timedOut = false; run.plan = plan; run.pending = plan.scripts; run.cite = c; run.loads.reset(); run.restore = m.step; if (run.openedBefore) run.goto = null; run.openedBefore = true;
      // 틀을 만들기 전에 열림을 적는다(2-4 ①) — 스크립트를 끈 채 열면 `ready` 가 없으니 표시를 켜지 않고, 지난번 멈춤 표시는 이번에 지운다.
      await save({ key, opened: now(), seen: true, opening: plan.scripts });
      if (run.closed || run.key !== key) return;
      const f = ce(document, "iframe", "eb-frame");
      f.setAttribute("sandbox", plan.scripts ? "allow-scripts" : "");
      f.setAttribute("referrerpolicy", "no-referrer");
      f.setAttribute("title", `${c.bookTitle} · ${c.title}`);
      f.tabIndex = 0;
      f.addEventListener("load", () => onFrameLoad(f, key));
      f.style.colorScheme = themeNow();
      f.src = S.frameUrl(ctx.base || run.index.base, c.pack, c.book, c.id, { scripts: plan.scripts, theme: themeNow(), accent: accentNow() });
      run.frame = f;
      stage.style.background = c.bg || "";
      stage.replaceChildren(f);
      if (plan.why === "stalled") say("지난번에 이 장을 열다 멈춰서 이번에는 스크립트를 끄고 열었어요.", [["스크립트 켜서 열기", () => { sessionOff = false; paintSwitch(); show(key, { scripts: true }); }]]);
      if (plan.scripts) {
        run.watch = win.setTimeout(() => {
          run.watch = null;
          if (run.key !== key || run.ready) return;
          run.timedOut = true;
          explainSilence(c);
        }, S.READY_MS);
      }
      fit();
      paintSwitch();
      paintToc();
      paintFoot();
    }

    /** 5초 안에 `ready` 가 없을 때: 원인을 `book_status` 로 보고 맞는 안내를 낸다(2-4 ①). 팩에서 장이 없어졌거나(404·409·413 안내 문서가 틀에 떠 있음) 파일이 바뀐 것이면 '응답 없음'이 아니라 그 사실을 말하고 열다 멈춤 표시도 지운다. */
    async function explainSilence(c) {
      const key = c.key;
      let st = null;
      try { st = await ctx.invoke("book_status", { pack: c.pack, book: c.book, chapter: c.id, sha256: c.sha256 || null }); } catch { /* 판정 못 하면 일반 안내 */ }
      if (run.closed || run.key !== key || run.ready) return;
      if (st && (st.state === "missing" || st.state === "changed")) {
        save({ key, opening: false });
        run.timedOut = false;
        say(st.state === "missing" ? "이 장을 팩에서 찾지 못했어요 — 팩이 바뀌었거나 깨졌어요. 목록을 다시 읽어 보세요." : "교재 파일이 목록을 읽은 뒤에 바뀌었어요 — 목록을 다시 읽어 보세요.", [["목록 다시 읽기", () => load(key)]]);
        return;
      }
      say("응답이 없어요 — 교재가 시작 신호를 보내지 않았어요.", [
        ["스크립트 끄고 보기", () => { sessionOff = true; paintSwitch(); show(key, { scripts: false }); }],
        ["다시 열기", () => show(key, { scripts: true })],
      ]);
    }

    /** 틀의 load 가 두 번째로 오면 틀 안 문서가 스스로 다른 곳으로 간 것 — 메시지를 버리고 틀을 다시 연다. 같은 장에서 되풀이되면 스크립트를 끄고 연다. */
    function onFrameLoad(f, key) {
      if (run.closed || run.frame !== f || run.key !== key) return;
      if (run.loads.onLoad() !== "reopen") return;
      run.frame = null; // 이 틀의 메시지는 더 받지 않는다(onMessage 가 frame 없음으로 버림)
      run.navs += 1;
      const off = run.navs > 1;
      show(key, { scripts: off ? false : (run.plan ? run.plan.scripts : true) }).then(() => { if (!run.closed && run.key === key) say(off ? "이 교재가 스스로 다른 쪽으로 옮겨 가서 스크립트를 끄고 열었어요." : "이 교재가 스스로 다른 쪽으로 옮겨 가서 다시 열었어요.", off ? [["스크립트 켜서 열기", () => { run.navs = 0; show(key, { scripts: true }); }]] : []); });
    }

    // 틀이 판 높이를 다 채우게: CSS(position:absolute; inset:0)가 기본이고, 크기가 바뀔 때 픽셀로 다시 적는다(열린 뒤 창 크기가 바뀌는 환경 대비, 2-5).
    function fit() {
      const f = run.frame;
      if (!f || !stage.clientHeight) return;
      f.style.height = `${stage.clientHeight}px`;
      f.style.width = `${stage.clientWidth}px`;
    }
    const watcher = typeof win.ResizeObserver === "function" ? new win.ResizeObserver(() => fit()) : null;
    watcher?.observe(stage);

    // ---- 틀 → 부모 메시지 ----
    function onMessage(e) {
      if (run.closed || !run.frame) return;
      const got = S.accept(e, run.frame.contentWindow, run.gate, now(), run.citeReq);
      if (run.gate.flooded && !run.floodShown) { run.floodShown = true; say("이 교재가 메시지를 너무 많이 보내요 — 일부를 무시하고 있어요."); }
      if (!got) return;
      if (got.t === "ready" && !run.ready) {
        run.ready = true;
        run.pending = false;
        stopWatch();
        if (run.timedOut) { run.timedOut = false; say(""); } // 늦게 온 ready — '응답 없음' 안내를 걷고 아래 타이머 길을 탄다
        // 열다 멈춤 표시는 ready 로 곧장 지우지 않는다(ready 뒤 멈춘 교재 보호). 부모 타이머가 실제로 돌면(부모가 안 얼었다는 뜻) 지우고, 안 돌면 남는다 — 앱이 판을 안 닫고 끝나도 정상 교재는 멀쩡히 열린다. 떠날 때는 `leaveChapter` 가 지운다.
        if (run.plan && run.plan.scripts) {
          const key = run.key;
          run.settle = win.setTimeout(() => {
            run.settle = null;
            if (run.closed || run.key !== key) return;
            const it = run.state && run.state.items && run.state.items[key];
            if (it) it.opening = false;
            save({ key, opening: false });
          }, S.SETTLE_MS);
        }
        pushTheme(); // 열리는 사이 테마가 바뀌었을 수 있다
        restoreStep(run.key);
      } else if (got.t === "cite") {
        dropCite(got); // 요청한 답 — 기다리던 쪽(대화상자)에 넘긴다
      } else if (got.t === "pos") {
        run.step = got.step;
      } else if (got.t === "esc") {
        panel.close("esc"); // 틀 안에서 누른 Esc 는 부모에 닿지 않으므로 교재 하네스가 메시지로 넘긴다
      }
    }
    win.addEventListener("message", onMessage);

    // ---- 진도 복원·[교재에서 열기]: `ready` 뒤에만 `goto` 를 보낸다(설계서 2-6·4-5). 틀은 이 장의 step 앵커가 아니면 조용히 무시한다 — 못 따라도 부모는 잃는 것이 없다. ----
    /** 열 앵커: 부른 쪽이 정한 것(`anchor`) → 마지막 단계. 옛 id 는 `book_status` 의 `alias`(cite.json 최상위 `aliases`)로 지금 id 로 바꾼다. 앵커가 사라졌으면 보내지 않고 명시한 쪽에만 알린다. */
    async function restoreStep(key) {
      const explicit = run.goto;
      run.goto = null;
      let want = explicit || run.restore;
      if (!want || !S.gotoMessage(want)) return;
      const c = run.cite;
      if (c && c.cite && ctx.invoke) {
        try {
          const st = await ctx.invoke("book_status", { pack: c.pack, book: c.book, chapter: c.id, anchors: [want] });
          if (run.closed || run.key !== key) return;
          const a = st && st.anchors;
          if (a && a.alias && typeof a.alias[want] === "string") want = a.alias[want];
          else if (a && Array.isArray(a.missing) && a.missing.includes(want)) {
            if (explicit) say("그 단계가 교재에서 없어졌어요 — 장 맨 위에서 열었어요.");
            return;
          }
        } catch { /* 판정 못 하면 그대로 보낸다 */ }
      }
      const msg = S.gotoMessage(want);
      if (msg && run.frame && run.frame.contentWindow && !run.closed && run.key === key) run.frame.contentWindow.postMessage(msg, "*"); // 출처가 null 인 틀이라 대상 출처를 적을 수 없다 — 내용은 앵커 id 뿐
    }

    // ---- 인용: 값·그림 요청(`cite?`)과 대화상자 ----
    /** 기다리던 `cite` 답을 넘기고(없으면 null = 시간 초과·장을 떠남) 요청을 폐기한다 */
    function dropCite(got) {
      unswapTheme();
      if (run.citeWait) { win.clearTimeout(run.citeWait.timer); const r = run.citeWait.resolve; run.citeWait = null; run.citeReq = null; r(got ? { values: got.values, fig: got.fig } : null); }
      else run.citeReq = null;
    }
    function nonce() {
      const b = new Uint8Array(16);
      (win.crypto || root.crypto).getRandomValues(b);
      return Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
    }
    // 인용에 든 그림은 테마와 상관없이 흰 바탕에서 읽혀야 한다(인쇄·html 내보내기·밝은 화면 칸이 흰 종이 — F1). 하네스는 그릴 때 `getComputedStyle` 색을 SVG 에 박으므로 어둡게 테마에서 잡으면 밝은 글자가 흰 바탕에서 안 보인다.
    // 그래서 그림을 요청하는 동안만 틀에 밝게 변수(`theme`)를 먼저 보내고 `cite?`(하네스가 `__ergoRefresh` 로 다시 그린다)를 받은 뒤, 원래 테마를 다시 보내고 `cite?` 를 한 번 더 보내 틀을 원래 색으로 다시 그리게 한다(답은 요청이 없어 버려진다). 그 사이 틀은 보이지 않게 가린다.
    function swapTheme(anchors) {
      const f = run.frame;
      if (!f || !f.contentWindow || !run.index || themeNow() === "light" || (run.cite && run.cite.bg)) return false; // 이미 밝음·테마를 안 따르는 읽을거리는 그대로
      run.swapped = { frame: f, anchors, at: now() };
      f.style.visibility = "hidden";
      f.contentWindow.postMessage(S.themeMessage(S.themeVars(run.index.themes, "light", accentNow())), "*");
      return true;
    }
    function unswapTheme() {
      const sw = run.swapped;
      if (!sw) return;
      run.swapped = null;
      const f = sw.frame;
      if (f === run.frame && f.contentWindow) {
        f.contentWindow.postMessage(S.themeMessage(S.themeVars(run.index.themes, themeNow(), accentNow())), "*");
        const again = S.citeQuery(nonce(), sw.anchors); // 요청이 없어 답은 버려진다 — 하네스가 원래 색으로 다시 그리게 하는 신호일 뿐
        if (again) f.contentWindow.postMessage(again, "*");
        run.swapMs = now() - sw.at;
      }
      win.setTimeout(() => { f.style.visibility = ""; }, 120); // 다시 그릴 시간(추정 값) — 가린 시간은 swapMs 로 잰다
    }
    /** 틀에 값·그림을 묻는다. 2초 안에 맞는 답이 없으면 null. 한 번에 하나만 기다린다. */
    function requestCite(anchors, valueIds, figIds) {
      dropCite(null);
      const f = run.frame;
      const n = nonce();
      const msg = S.citeQuery(n, anchors);
      if (!f || !f.contentWindow || !run.ready || !msg) return Promise.resolve(null);
      run.citeReq = S.citeRequest(n, valueIds, figIds, now());
      if (figIds.length) swapTheme(anchors);
      return new Promise((resolve) => {
        const timer = win.setTimeout(() => dropCite(null), S.CITE_WAIT_MS);
        run.citeWait = { timer, resolve };
        f.contentWindow.postMessage(msg, "*");
      });
    }
    async function openCite() {
      const c = run.cite;
      if (run.dialog || !c || !c.cite || !ctx.edit || (ctx.hasDoc && !ctx.hasDoc())) return;
      let st;
      try { st = await ctx.invoke("book_status", { pack: c.pack, book: c.book, chapter: c.id, withCite: true, with_cite: true }); } catch (e) { say(`인용 자료를 읽지 못했어요: ${e}`); return; }
      if (run.closed || run.cite !== c) return;
      if (!st || !st.cite || !Array.isArray(st.cite.anchors)) { say(st && st.cite_error ? String(st.cite_error) : "이 장에는 인용 자료가 없어요."); return; }
      const dlg = D.open(work.parentNode || panel.body, {
        document, cite: st.cite, pos: run.step,
        chapter: { pack: c.pack, pack_version: st.version || "", book: c.book, bookTitle: c.bookTitle, id: c.id, title: c.title, sha256: st.sha256 || c.sha256 || "" },
        edit: ctx.edit, insertAt: ctx.insertAt || (() => ({})), request: requestCite,
        done: (made) => { say(["인용을 문서에 넣었어요 — 영역은 되돌리기 한 번으로 지워져요.", D.skipNote(made)].filter(Boolean).join(" ")); },
        why: () => (run.plan && !run.plan.scripts ? "scripts-off" : !run.ready ? "not-ready" : null),
        closed: () => { run.dialog = null; dropCite(null); citeBtn.focus?.({ preventScroll: true }); },
      });
      run.dialog = dlg;
    }

    // ---- 테마: 열린 채 바뀌면 틀에 theme 메시지(다시 열면 위젯 상태가 날아간다) ----
    let lastTheme = themeNow() + "|" + accentNow();
    function pushTheme() {
      const f = run.frame;
      if (!f || !f.contentWindow || !run.index) return;
      f.style.colorScheme = themeNow();
      if (run.cite && run.cite.bg) return; // 테마를 따르지 않는 읽을거리
      f.contentWindow.postMessage(S.themeMessage(S.themeVars(run.index.themes, themeNow(), accentNow())), "*"); // 출처가 null 인 틀이라 대상 출처를 적을 수 없다 — 내용은 색 값뿐
    }
    const observer = typeof win.MutationObserver === "function" ? new win.MutationObserver(() => {
      const t = themeNow() + "|" + accentNow();
      if (t === lastTheme) return;
      lastTheme = t;
      pushTheme();
    }) : null;
    observer?.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style"] });

    // ---- 처음 그리기 ----
    function paintEmpty() {
      const box = ce(document, "div", "wb-card eb-empty");
      box.append(ce(document, "h3", "wb-card-t", "교재는 설계북(BOOK) 팩에 들어 있어요"));
      box.append(ce(document, "p", "wb-card-s", run.message || "팩을 가져오면 이 판에서 물리역학·공업수학 같은 교재를 읽을 수 있어요."));
      const row = ce(document, "div", "eb-empty-row");
      row.append(button(document, "wb-btn primary", "팩 가져오기", () => ctx.importPack && ctx.importPack()), button(document, "wb-btn", "팩 목록", () => ctx.openPacks && ctx.openPacks()), button(document, "wb-btn", "다시 확인", () => load()));
      box.append(row);
      work.classList.add("eb-none");
      work.replaceChildren(box);
    }
    async function load(want) {
      let index; let state;
      try {
        [index, state] = await Promise.all([ctx.invoke("book_index"), ctx.invoke("book_state_get")]);
      } catch (e) {
        run.message = `교재 목록을 읽지 못했어요: ${e}`;
        index = { packs: [], problems: [], themes: {} };
        state = { items: {} };
      }
      if (run.closed) return;
      run.index = { problems: [], ...index };
      run.state = state && state.items ? state : { last: null, items: {} };
      run.list = S.flatten(run.index);
      if (!run.list.length) { paintEmpty(); return; }
      if (work.classList.contains("eb-none")) { work.classList.remove("eb-none"); work.replaceChildren(toc, main); }
      const key = S.startKey(run.list, run.state, want);
      run.key = null;
      paintToc();
      await show(key);
      panel.focusFirst();
    }
    // 팩 목록·가져오기 판에서 돌아오면(창이 다시 초점을 받으면) 빈 화면은 목록을 다시 읽는다
    function onFocus() { if (!run.closed && !run.list.length) load(); }
    win.addEventListener("focus", onFocus);
    const loaded = load(start);
    const handle = { panel, show, reload: load, loaded, openCite, stats: () => ({ swapMs: run.swapMs ?? null, key: run.key, ready: run.ready, scripts: run.plan ? run.plan.scripts : null, dropped: run.gate.dropped, flooded: run.gate.flooded, step: run.step, timedOut: !!run.timedOut }) };
    live = handle;
    return handle;
  }

  const api = { open, current: () => live, sessionScripts: () => !sessionOff, resetSession: () => { sessionOff = false; } };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBooks = api;
})(typeof window !== "undefined" ? window : globalThis);
