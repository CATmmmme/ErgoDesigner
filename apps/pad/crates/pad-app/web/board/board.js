// 프로젝트 보드 화면(보드 설계서 3.2·7.1): 판(옮기기·배율·고르기·끌기·크기·지우기·키보드), 카드 틀(머리·발치·근거 접힘), 영역 행 붙이기·떼기.
// 2단계(설계서 7.1 2단계 줄): 편람 줄·열 칩과 표 한 구간(selectorview 의 board 갈래로 그림), 부품 후보 표(cards.js), 근거 접힘, 선(값 선·pick 선 — SVG 한 장).
// 영역 행(row)을 만들고 Rust 응답을 반영하는 일은 지금 app.js(makeRow·applyView·patch)가 그대로 한다 — 이 파일은 그 행의 요소(row.el)를 카드 몸에 옮겨 붙일 뿐이다.
// shortcut: 설계서 3.2 는 응답 반영(applyView)을 board.js 로 옮기라 했지만 1단계는 옮기지 않는다(입력을 잃는 위험 — 설계서 7.2 다섯째 줄). 문서 화면을 걷는 5단계에서 옮긴다.
// 편집은 모두 app.js 의 편집 대기열(ctx.edit → doc_apply)로 간다: 옮기기·크기 = board_patch, 넣기 = add_card, 지우기 = remove_card(되돌리기는 0단계 op 역연산).
// 끌어 놓은 카드는 놓은 자리에 그대로 있다(전이 없음 — 응답이 올 때까지 놓은 자리를 덮어 그린다). 순수 논리는 board_model.js(window.padBoardModel).
(function (root) {
  const M = root.padBoardModel;
  const DRAG_PX = 4; // 이만큼 움직여야 끌기(누르기와 구별) — frame.js DRAG_PX 와 같은 뜻
  const KEY_STEP = 8, KEY_STEP_BIG = 40; // 화살표 한 번에 옮기는 판 px(Shift 는 큰 걸음) [AI 제안]
  const NUDGE_MS = 500; // 화살표를 이 안에 잇따라 누르면 한 번의 옮기기(되돌리기 한 번) — 결함 찾기 1회차 8 [AI 제안]
  const VIEW_SYNC_MS = 90; // 판을 움직이는 동안 '보이는 카드' 다시 재기 간격 [AI 제안]
  const VIEW_KEY = "odyssey.pad.boardView"; // 판마다 보는 자리(기기 상태 — 파일에 넣지 않는다, 설계서 2.2 끝 줄). shortcut: 설계서는 ui-state.json 이지만 탭 모델(tabs.js)에 칸이 없어 기기 localStorage 에 둔다, 5단계 탭 정리 때 옮긴다
  const VIEW_KEEP = 40; // 기억하는 판 수
  const LOOSE = "__loose"; // 카드 밖 영역 상자(파일에 없는 화면 전용 틀)
  const TAG = { handbook: "k", parts: "p", selector: "s", memo: "n", calc: "c", table: "t", sheet: "h" };
  const F = root.padBoardFilters, C = root.padBoardCards, K = root.padBoardCalc;
  const VALS_KINDS = ["calc", "selector", "handbook", "parts", "table", "sheet"]; // 값 칩 띠(.bd-vals)가 줄 밑에 붙는 카드 종류(3단계; 편람·부품은 결과에 유한한 수가 있을 때만 칩이 선다 — 결함 찾기 1회차 9)
  const SVG = "http://www.w3.org/2000/svg";
  // 안 A 배치 [사용자 2026-12-21]: 근거를 펼친 카드는 위 한 줄 [도식 | 입력칸 | 결과], 긴 것(자세히·후보 표·후보 그래프·목록 단추)은 그 아래 카드 전체 폭(board.css).
  // 도식은 접힘·펼침 모두 카드 크기를 따라 커진다 — 높이 상한 = 카드 높이 × FIG_RATIO(최소 FIG_MIN). 적용은 카드 종류로 — 모든 팩 도구의 선정기·부품 카드
  // [사용자 2026-12-21 "다른 팩에도 최근 개선사항을 모두 반영"]. 편람(책 창 도구, .sel-wrap.is-card)은 구조가 달라 넣지 않는다.
  const LAYOUT_A_KINDS = Object.freeze(["selector", "parts"]);
  const FIG_RATIO = 0.45, FIG_MIN = 72; // 시안 A 의 '카드 높이의 45%' [사용자 2026-12-21 안 A 선택] · 접힌 도식 최소 높이 [사용자 2026-12-19]
  const layoutOf = (kind) => (LAYOUT_A_KINDS.includes(kind) ? "a" : "");
  const figCap = (height) => Math.max(FIG_MIN, Math.round(height * FIG_RATIO));
  // 접힌 카드의 도식 높이(px, null = 표식으로 줄임). room = 도식 자리를 뺀 나머지 내용이 남긴 높이, max = 상한.
  // 입력칸이 도식 옆(app.css 760px '도식 옆 입력')이면 도식 높이가 카드 내용 높이를 늘리지 않으니 room 과 상관없이 상한까지 [사용자 2026-12-21 "근거를 안 누르면 그림이 여전히 작네"].
  // 쌓인 배치는 room 에 맞추고, 모자라면 선정기·부품(keepFig)은 상한 그대로 두고 본문이 스크롤된다 [사용자 2026-12-18·12-20], 그 밖은 표식.
  const foldFigH = (room, max, keepFig, beside) => (beside ? max : room >= FIG_MIN ? Math.min(max, room) : keepFig ? max : null);
  // 입력칸(.sel-form 상자)이 도식 상자 오른쪽에 있나 — 숨은 입력칸(높이 0·없음)은 아니다
  const besideOf = (fig, form) => !!form && form.height > 0 && form.left >= fig.right - 1;

  function create(ctx) {
    const { document, host } = ctx;
    const el = (tag, cls, text) => {
      const e = document.createElement(tag);
      if (cls) e.className = cls;
      if (text !== undefined) e.textContent = text;
      return e;
    };
    const btn = (cls, text, title, onclick) => {
      const b = el("button", cls, text);
      b.type = "button";
      if (title) { b.title = title; b.setAttribute("aria-label", title); }
      if (onclick) b.addEventListener("click", onclick);
      return b;
    };

    let doc = null, model = null, raw = null;
    let order = []; // 내보내기 읽는 순서의 카드 id들(Rust board::card_order) — 미리 보기 번호는 이 목록의 자리다(화면이 따로 셈하지 않는다)
    let previewOn = false; // '읽는 순서 미리 보기'(내보내기 상자가 열린 동안) — 카드 머리에 번호를 보인다
    let view = { x: 0, y: 0, scale: 1 };
    const cardEls = new Map(); // 카드 id → 요소
    const groupEls = new Map();
    const override = new Map(); // 카드 id → 응답 전 덮어 그릴 자리·크기(끌어 놓은 카드가 날아오지 않게)
    const selected = new Set();
    let gesture = null; // { kind: "pan"|"move"|"size", … }
    let viewTimer = null, saveTimer = null, lastSync = 0;
    let nudge = null; // 화살표로 옮기는 중: { ids: Set, timer } — 멈춘 뒤 NUDGE_MS 에 한 번 보낸다
    const chipOpen = new Map(); // 칩 줄 펼침(`<카드>#<표>:rows|cols`) — 화면 상태, 저장 안 함
    const hiddenOf = new Map(); // 편람 카드 id → { hidden: 표 번호 → 숨긴 줄 수, pin: 한 구간이 살아 있음 }(그리는 중에 selBoard 가 채운다)
    const parts = new Map(); // 부품 영역 id → { key, wb, error, busy } 작업대 응답(화면 전용)
    let linesTimer = 0, linesSig = ""; // 선 다시 그리기 한 프레임에 한 번 · 지난번 선 모양(같으면 DOM 그대로)

    // ---- 틀 ----
    const top = el("div", "bd-top");
    top.setAttribute("role", "toolbar");
    top.setAttribute("aria-label", "판");
    const libToggle = btn("bd-btn bd-libbtn", "라이브러리", "라이브러리 보이기·숨기기", () => host.classList.toggle("bd-libopen"));
    libToggle.setAttribute("aria-label", "라이브러리 보이기·숨기기");
    const BARE = new Set(["memo", "calc", "table", "sheet"]); // 도구 없이 바로 넣는 카드
    const adds = el("div", "bd-adds");
    for (const [kind, label] of [["handbook", "＋ 편람"], ["parts", "＋ 부품"], ["selector", "＋ 선정기"], ["calc", "＋ 계산"], ["table", "＋ 표"], ["sheet", "＋ 시트"], ["memo", "＋ 메모"]]) {
      const b = btn(`bd-btn ${TAG[kind]}`, label, `${M.KIND_LABEL[kind]} 카드 넣기`, () => (BARE.has(kind) ? addAt({ kind }, null) : ctx.library?.open(kind)));
      b.dataset.add = kind;
      adds.append(b);
    }
    const zoomOut = btn("bd-btn bd-zbtn", "−", "작게 보기", () => zoomBy(1 / 1.25));
    const zoomText = btn("bd-btn bd-zoom", "100%", "배율 100% 로", () => setView(M.zoomAt(view, vw() / 2, vh() / 2, 1)));
    const zoomIn = btn("bd-btn bd-zbtn", "＋", "크게 보기", () => zoomBy(1.25));
    const fitBtn = btn("bd-btn", "맞춰 보기", "판 전체를 화면에 맞춰 보기", () => fit());
    const statusEl = el("span", "bd-status");
    statusEl.setAttribute("role", "status");
    const zoomBox = el("div", "bd-zooms");
    zoomBox.append(zoomOut, zoomText, zoomIn, fitBtn);
    // 보드 4단계(설계서 6절): '내보내기(근거 포함)' — 누르면 읽는 순서 번호가 카드에 붙고 형식 상자가 열린다.
    const expBtn = btn("bd-btn bd-expbtn", "내보내기(근거 포함)", "판을 읽는 순서로 내보내기 — 카드 번호가 글의 차례입니다", () => setExportOpen(!previewOn));
    expBtn.setAttribute("aria-haspopup", "true");
    expBtn.setAttribute("aria-expanded", "false");
    expBtn.dataset.export = "";
    const EXPORT_FORMATS = [["docx", "Word(docx)"], ["tex", "LaTeX(tex)"], ["md", "Markdown(md)"], ["html", "웹 문서(html)"], ["pdf", "PDF"], ["odboardz", "묶음(.odboardz)"]];
    const expPanel = el("div", "bd-exppanel");
    expPanel.hidden = true;
    expPanel.setAttribute("role", "group");
    expPanel.setAttribute("aria-label", "내보내기 형식");
    {
      const fmts = el("div", "bd-fmts");
      for (const [format, label] of EXPORT_FORMATS) {
        const b = el("button", "bd-fmt", label);
        b.type = "button";
        b.dataset.format = format;
        // 형식을 누르면 상자를 닫고 초점을 내보내기 단추로 돌려놓는다(상자가 숨으면 초점이 문서 맨 위로 날아가 키보드 사용자가 길을 잃는다 — 결함 찾기 1회차 9)
        b.addEventListener("click", () => { setExportOpen(false); expBtn.focus(); void ctx.exportAs?.(format); });
        fmts.append(b);
      }
      const close = el("button", "bd-fmtclose", "닫기");
      close.type = "button";
      close.addEventListener("click", () => { setExportOpen(false); expBtn.focus(); });
      expPanel.append(
        el("strong", "bd-exph", "내보내기(근거 포함)"),
        el("p", "bd-expnote", "카드의 번호가 글의 차례입니다(위에서 아래 띠, 띠 안은 왼쪽부터). 근거는 접지 않고, 거른 표는 본 줄만 싣습니다(PDF 도 같습니다). 선과 카드 자리는 싣지 않습니다. 묶음(.odboardz)은 저장된 판과 그림을 그대로 담습니다."),
        fmts,
        close,
      );
    }
    // Esc 는 상자가 열려 있는 동안 어디에 초점이 있든 닫는다(상자 안에서만 듣던 것을 문서로 — 결함 찾기 1회차 9). 다른 겹침(메뉴·창)이 이미 Esc 를 가져갔으면(defaultPrevented) 건드리지 않는다.
    const onEsc = (e) => {
      if (e.key !== "Escape" || e.defaultPrevented || root.isImeKeyEvent?.(e)) return;
      setExportOpen(false);
      expBtn.focus();
    };
    function setExportOpen(on) {
      const was = previewOn;
      previewOn = !!on && !!doc;
      expBtn.setAttribute("aria-expanded", String(previewOn));
      expBtn.classList.toggle("on", previewOn);
      expPanel.hidden = !previewOn;
      host.classList.toggle("bd-ordering", previewOn);
      if (was !== previewOn) document.removeEventListener("keydown", onEsc);
      if (previewOn) {
        if (was !== previewOn) document.addEventListener("keydown", onEsc);
        expPanel.querySelector(".bd-fmt")?.focus();
      }
      if (was !== previewOn && model) render(); // 번호를 보이거나 감춘다
    }
    top.append(libToggle, adds, zoomBox, expBtn, statusEl);

    const lib = el("aside", "bd-lib");
    lib.setAttribute("aria-label", "라이브러리");
    const pane = el("div", "bd-view");
    pane.dataset.pan = "";
    pane.tabIndex = 0;
    pane.setAttribute("role", "application");
    pane.setAttribute("aria-label", "판 — 빈 곳을 끌면 옮겨 보기, Ctrl+휠은 배율, 카드 머리를 끌면 카드 옮기기, Delete 는 고른 카드 지우기");
    const world = el("div", "bd-world");
    const wires = document.createElementNS(SVG, "svg");
    wires.setAttribute("class", "bd-wires");
    wires.setAttribute("aria-hidden", "true");
    const empty = el("p", "bd-empty", "빈 판입니다 — 왼쪽 라이브러리에서 끌어 놓거나 빈 곳을 두 번 누르세요.");
    const legend = el("div", "bd-legend");
    legend.hidden = true;
    legend.setAttribute("aria-label", "선 범례");
    pane.append(world, empty, legend);

    const vw = () => pane.clientWidth;
    const vh = () => pane.clientHeight;

    // ---- 보는 자리 ----
    const viewKey = () => doc && (doc.path || `id:${doc.id}`);
    function loadView() {
      try {
        const all = JSON.parse(localStorage.getItem(VIEW_KEY) || "{}");
        const v = all[viewKey()];
        if (v && [v.x, v.y, v.scale].every(Number.isFinite)) return { x: v.x, y: v.y, scale: M.clampScale(v.scale) };
      } catch { /* 못 읽으면 맞춰 보기 */ }
      return null;
    }
    function saveView() {
      clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        if (!doc?.path) return; // 경로 없는 새 판은 기억하지 않는다
        try {
          const all = JSON.parse(localStorage.getItem(VIEW_KEY) || "{}");
          delete all[doc.path];
          all[doc.path] = { x: Math.round(view.x), y: Math.round(view.y), scale: Math.round(view.scale * 1000) / 1000 };
          const keys = Object.keys(all);
          for (const k of keys.slice(0, Math.max(0, keys.length - VIEW_KEEP))) delete all[k];
          localStorage.setItem(VIEW_KEY, JSON.stringify(all));
        } catch { /* 저장 못 해도 이번 화면에는 반영 */ }
      }, 300);
    }
    function paintView() {
      world.style.transform = `translate(${-view.x * view.scale}px, ${-view.y * view.scale}px) scale(${view.scale})`;
      const g = 24 * view.scale;
      pane.style.backgroundSize = `${g}px ${g}px`;
      pane.style.backgroundPosition = `${-view.x * view.scale}px ${-view.y * view.scale}px`;
      zoomText.textContent = `${Math.round(view.scale * 100)}%`;
    }
    // 판을 움직이면 보이는 카드가 바뀐다 — 가상화(virtual.js)가 그 카드의 영역만 그리게 알린다(움직이는 동안은 간격을 두고, 멈추면 한 번 더).
    function viewMoved() {
      paintView();
      saveView();
      const now = performance.now();
      clearTimeout(viewTimer);
      if (now - lastSync >= VIEW_SYNC_MS) { lastSync = now; ctx.onView?.(); }
      viewTimer = setTimeout(() => { lastSync = performance.now(); ctx.onView?.(); }, VIEW_SYNC_MS);
    }
    function setView(v) {
      view = { x: v.x, y: v.y, scale: M.clampScale(v.scale) };
      viewMoved();
    }
    const zoomBy = (k) => setView(M.zoomAt(view, vw() / 2, vh() / 2, view.scale * k));
    function fit() {
      if (!model) return;
      setView(M.fit(boxes(), vw(), vh()));
    }
    const boxes = () => (model ? model.cards.map(geom) : []);
    // 계산기 카드는 내용 높이로 보인다(크기를 바꾸기 전까지) — 자리·맞춰 보기·빈자리도 보이는 높이로 셈한다
    const geom = (card) => {
      const g = { ...card, sized: F.sized(card.view), ...(override.get(card.id) || {}) };
      const shown = cardEls.get(card.id);
      if (!g.sized && shown?.dataset.calcdoc && shown.offsetHeight) g.height = shown.offsetHeight;
      return g;
    };
    const pointOf = (e) => {
      const r = pane.getBoundingClientRect();
      return { sx: e.clientX - r.left, sy: e.clientY - r.top };
    };

    // ---- 카드 ----
    function makeCard(id) {
      const card = el("section", "bd-card");
      card.dataset.card = id;
      card.setAttribute("role", "group");
      const head = el("header", "bd-head");
      head.tabIndex = 0;
      const tag = el("span", "bd-tag");
      const ord = el("span", "bd-ord"); // 읽는 순서 미리 보기 번호(내보내기 상자가 열린 동안만 보인다)
      ord.hidden = true;
      const title = el("span", "bd-title");
      const del = btn("bd-del", "✕", "카드 지우기 (Delete)");
      del.addEventListener("click", () => removeCards([id]));
      head.append(ord, tag, title, del);
      const body = el("div", "bd-body");
      body.addEventListener("scroll", linesSoon, { passive: true }); // 표를 굴리면 고른 줄에 댄 선 끝이 따라간다
      // 발치(시안 '▸ 근거 · n줄 숨김'): 근거 접힘 단추 · 숨긴 수·후보 수 · 선정기의 '부품 카드와 잇기'
      const foot = el("footer", "bd-foot");
      const foldBtn = btn("bd-src", "▸ 근거", "근거 펼치기", () => toggleFold(id));
      const info = el("span", "bd-info");
      const link = btn("bd-linkbtn", "", "", () => toggleLink(id));
      const all = btn("bd-allbtn", "전체 보기", "거르기를 모두 풀고 전체 보기", () => clearFilters(id));
      const addLn = btn("bd-addline", "＋ 줄", "계산 줄 더하기", () => addLine(id));
      const stepsBtn = btn("bd-stepsbtn", "", "", () => toggleSteps(id));
      foot.append(foldBtn, stepsBtn, info, all, link, addLn);
      const grip = el("div", "bd-grip");
      grip.setAttribute("aria-hidden", "true");
      grip.dataset.grip = "se"; // 오른쪽 아래 모서리(눈에 보이는 손잡이) + 나머지 일곱 방향의 얇은 띠(R0752)
      const edges = ["n", "s", "e", "w", "ne", "nw", "sw"].map((d) => { const b = el("div", `bd-edge bd-edge-${d}`); b.dataset.grip = d; b.setAttribute("aria-hidden", "true"); return b; });
      card.append(head, body, foot, grip, ...edges);
      Object.assign(card, { _head: head, _ord: ord, _tag: tag, _title: title, _body: body, _del: del, _grip: grip, _foot: foot, _fold: foldBtn, _info: info, _all: all, _link: link, _addline: addLn, _steps: stepsBtn, _panel: null, _strips: null, _tv: null, _obs: null });
      return card;
    }
    // 접힌 카드는 내용 높이만(저장된 높이가 상한) — 결론만 남은 카드가 빈 칸으로 크지 않게. 저장값은 그대로다. 접힌 채 높이를 정했으면(sized) 그 높이다.
    function place(card, g, folded = card.classList.contains("bd-folded")) {
      const s = card.style;
      s.left = `${g.x}px`;
      s.top = `${g.y}px`;
      s.width = `${g.width}px`;
      const fit = (folded || card.dataset.calcdoc) && !g.sized;
      s.height = fit ? "auto" : `${g.height}px`;
      s.maxHeight = fit && folded ? `${g.height}px` : "";
      if (card.dataset.layout === "a") s.setProperty("--fig-cap", `${figCap(g.height)}px`); // 안 A(선정기·부품) 도식 높이 상한(펼침은 board.css, 접힘은 fitFold 가 읽는다)
      else s.removeProperty("--fig-cap");
      if (folded || card._fig) fitSoon(card);
    }
    // 접힌 카드의 도식은 저장된 높이(위 상한)를 넘지 않는다 — 머리 줄·한 줄 요약·칩 띠를 먼저 두고 남은 높이에 도식을 맞춘다(비율 유지).
    // 남은 높이로 FIG_MIN 만큼도 못 그리면 도식 대신 작은 표식. 저장된 높이는 바꾸지 않고 옆 카드도 밀지 않는다 [사용자 2026-12-19]
    const FIG_MAX = 150; // 안 A 가 아닌 카드(편람 등)의 접힌 도식 높이 상한(안 A 는 카드 높이 비례 --fig-cap)
    const FIG_HOST = ".region :is(.sel-3d:not(.sel-tail), .sel-fig, .hb-fig, .hb-figs)";
    function fitFold(card) {
      card._fitQ = 0;
      const clear = () => { card.classList.remove("bd-fig-mini", "bd-fig-probe"); card.style.removeProperty("--fold-fig-h"); card._fig?.removeAttribute("data-fold-fig"); card._fig = null; };
      if (!card.classList.contains("bd-folded")) { if (card._fig) clear(); return; }
      clear();
      const host = [...card._body.querySelectorAll(FIG_HOST)].find((e) => e.offsetHeight > 0 && e.querySelector("svg, img"));
      if (!host) return;
      const lim = parseFloat(card.style.maxHeight) || parseFloat(card.style.height);
      const max = parseFloat(card.style.getPropertyValue("--fig-cap")) || FIG_MAX; // 도식 높이 상한: 안 A 는 카드 높이 비례(place), 아니면 고정
      if (!(lim > 0)) return;
      const h0 = card.style.height;
      card.style.height = "auto"; // 높이를 정한 접힌 카드도 내용 높이를 잰다
      host.setAttribute("data-fold-fig", "");
      card._fig = host;
      const media = host.querySelector("svg, img"), kx = card.getBoundingClientRect().width / (card.offsetWidth || 1) || 1;
      card.style.setProperty("--fold-fig-h", `${max}px`);
      const over = host.offsetHeight - media.getBoundingClientRect().height / kx; // 도식 둘레(표식·라벨 줄)
      const beside = besideOf(host.getBoundingClientRect(), host.closest(".sel-main")?.querySelector(".sel-form")?.getBoundingClientRect());
      card.classList.add("bd-fig-mini", "bd-fig-probe"); // 도식 자리를 표식으로 줄이고 빈 메모 띠도 접은 채 나머지 내용 높이를 잰다
      const rest = lim - (card.offsetHeight - card._body.clientHeight + card._body.scrollHeight - host.offsetHeight); // 도식 자리를 뺀 나머지 내용이 차지하고 남는 높이
      const room = Math.floor(rest - over);
      card.classList.remove("bd-fig-probe");
      // 접힌 선정기·부품 카드는 도식(상한 그대로) → 입력칸 → 요약·칩 차례를 지키고, 남은 높이가 모자라면 표식으로 줄이지 않고 카드 안(본문)에서 아래쪽이 스크롤된다 [사용자 2026-12-18·12-20]
      // (부품 카드도 입력칸이 늘 보이므로 같은 규칙 — R0752 2차)
      const keepFig = LAYOUT_A_KINDS.includes(card.dataset.kind); // 선정기·부품
      const set = (h) => { card.classList.toggle("bd-fig-mini", h == null); card.style.setProperty("--fold-fig-h", `${h ?? max}px`); };
      set(foldFigH(room, max, keepFig, beside));
      if (!beside && room >= FIG_MIN) {
        const extra = card._body.scrollHeight - card._body.clientHeight; // 잰 값과 실제가 어긋나 아직 넘치면(글 줄바꿈 등) 그만큼 더 줄인다
        if (extra > 1) set(foldFigH(room - extra, max, keepFig, false));
      }
      card.style.height = h0;
    }
    function fitSoon(card) {
      if (card._fitQ || !root.requestAnimationFrame) return;
      card._fitQ = root.requestAnimationFrame(() => fitFold(card));
      if (!card._fitObs && root.MutationObserver) { // 도식(3D 장면)이 늦게 오거나 다시 그려져도 맞춘다 — 카드 자신의 class·style 만 바꾸므로 되먹임이 없다
        card._fitObs = new root.MutationObserver(() => { if (card.classList.contains("bd-folded")) fitSoon(card); });
        card._fitObs.observe(card._body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ["class", "hidden", "open"] });
      }
      if (!card._fitRo && root.ResizeObserver) { // 카드 폭이 바뀌면(크기 끌기·배율과 무관한 레이아웃 폭) 글이 다시 줄바꿈되므로 다시 맞춘다
        card._fitW = card.offsetWidth;
        card._fitRo = new root.ResizeObserver(() => { if (card.offsetWidth !== card._fitW) { card._fitW = card.offsetWidth; if (card.classList.contains("bd-folded")) fitSoon(card); } });
        card._fitRo.observe(card);
      }
    }
    // 첫 영역이 계산기 팩의 카드(calcdoc)인 카드 — 카드 종류(파일 형식)는 그대로 두고 머리만 '계산기 이름 · 계산 이름'
    const calcView = (card) => { const v = doc?.rows.get(card.regions[0])?.view; return v?.kind === "calcdoc" ? v : null; };
    const headTitle = (card) => {
      if (card.title) return card.title;
      const calc = calcView(card);
      if (calc) return calc.spec?.title || calc.spec?.label || "계산기";
      const first = doc?.rows.get(card.regions[0]);
      const tool = first?.view?.selector?.tool_id;
      return (tool && ctx.toolTitle?.(tool)) || M.titleOf(card);
    };
    function attach(cardEl, regionIds) {
      const body = cardEl._body;
      const want = [];
      for (const id of regionIds) {
        const row = doc.rows.get(id);
        if (!row) continue;
        want.push(row.el);
        const strip = cardEl._strips?.get(id); // 줄 밑 값 칩 띠(3단계)
        if (strip) want.push(strip.el);
      }
      // 편 부품 카드의 후보 표는 영역의 맨 끝(도식 → 조건 → 결과 요약 → 후보 표 → 후보 그래프·목록 단추) — 긴 목록은 도식·입력·결과 요약 아래다 [사용자 2026-12-18]. 접힌 부품 카드(영역을 가림)와 표 카드의 칩 줄은 카드 몸 맨 위.
      const panel = cardEl._panel, first = doc.rows.get(regionIds[0]);
      const inRow = !!panel && !!first?.selOut && cardEl.dataset.kind === "parts" && !cardEl.classList.contains("bd-folded");
      if (panel && !inRow) { if (cardEl.dataset.kind === "parts" && first?.selOut) want.push(panel); else want.unshift(panel); } // 접힌 부품 카드는 도식·한 줄 요약(영역) 아래에 별표 줄만 [사용자 2026-12-19]
      for (const old of first?.selOut?.querySelectorAll(".bd-parts") ?? []) if (old !== panel) old.remove(); // 다른 카드에서 온 영역에 남은 표
      if (inRow && panel.nextSibling !== first.selTail) first.selOut.insertBefore(panel, first.selTail);
      const keep = new Set(want);
      for (const child of [...body.children]) if (!keep.has(child)) child.remove(); // 다른 카드로 간 행은 아래 insertBefore 가 옮기고, 지운 영역의 행은 여기서 뗀다
      want.forEach((rowEl, i) => { if (body.children[i] !== rowEl) body.insertBefore(rowEl, body.children[i] || null); }); // 자리가 바뀐 행만 옮긴다(포커스 유지)
      cardEl.classList.toggle("bd-nobody", want.length === 0 && !cardEl._panel);
    }
    function render() {
      if (!doc || !model) return;
      const seen = new Set();
      for (const g of model.groups) {
        let gEl = groupEls.get(g.id);
        if (!gEl) {
          gEl = el("div", "bd-group");
          gEl.append(el("span", "bd-glabel"));
          groupEls.set(g.id, gEl);
          world.prepend(gEl);
        }
        place(gEl, g);
        gEl.firstChild.textContent = g.label;
        seen.add(g.id);
      }
      for (const [id, gEl] of groupEls) if (!seen.has(id)) { gEl.remove(); groupEls.delete(id); }
      const cards = [...model.cards];
      const loose = M.loose(model, [...doc.rows.keys()]);
      if (loose.length) {
        const b = M.bounds(cards) || { x: 0, y: 0, width: 0, height: 0 };
        cards.push({ id: LOOSE, kind: "region", x: b.x, y: b.y + b.height + 48, width: 420, height: 260, regions: loose, title: `카드 밖 영역 ${loose.length}개`, raw: null });
      }
      const live = new Set();
      for (const card of cards) {
        let cEl = cardEls.get(card.id);
        if (!cEl) {
          cEl = makeCard(card.id);
          cardEls.set(card.id, cEl);
          world.append(cEl);
        }
        live.add(card.id);
        cEl.dataset.kind = card.kind;
        const layout = card.id === LOOSE ? "" : layoutOf(card.kind); // 안 A 배치 표시(place 의 --fig-cap·board.css 가 읽는다)
        if (layout) cEl.dataset.layout = layout; else delete cEl.dataset.layout;
        const folded = card.id !== LOOSE && F.folded(card.view, card.kind);
        cEl.classList.toggle("bd-folded", folded);
        const calc = calcView(card);
        if (calc) cEl.dataset.calcdoc = "1"; else delete cEl.dataset.calcdoc;
        place(cEl, geom(card), folded);
        cEl._tag.className = `bd-tag ${(calc ? "k" : TAG[card.kind]) || ""}`;
        const kindName = calc ? calc.spec?.label || "계산기" : M.KIND_LABEL[card.kind] || "카드";
        cEl._tag.textContent = kindName;
        const name = headTitle(card);
        cEl._title.textContent = name;
        cEl.setAttribute("aria-label", `${kindName} 카드 ${name}`);
        cEl._head.title = name;
        const at = card.id === LOOSE ? -1 : order.indexOf(card.id);
        cEl._ord.hidden = !previewOn || at < 0;
        cEl._ord.textContent = at < 0 ? "" : String(at + 1);
        if (at >= 0) cEl._ord.title = `내보내기 ${at + 1}번째`;
        cEl.classList.toggle("bd-sel", selected.has(card.id));
        cEl.classList.toggle("bd-loosecard", card.id === LOOSE);
        cEl._del.hidden = card.id === LOOSE;
        cEl._grip.hidden = card.id === LOOSE;
        cEl.classList.toggle("bd-nosteps", card.kind === "calc" && K.stepsFolded(card.view));
        if (card.kind === "parts" && card.id !== LOOSE) paintParts(card, cEl);
        else if (card.kind === "table" && card.id !== LOOSE) paintTable(card, cEl);
        else cEl._panel = null;
        paintVals(card, cEl);
        attach(cEl, card.regions);
        paintFoot(card, cEl);
      }
      for (const [id, cEl] of cardEls) if (!live.has(id)) { cEl._obs?.disconnect(); cEl.remove(); cardEls.delete(id); selected.delete(id); override.delete(id); }
      empty.hidden = cards.length > 0;
      linesSoon();
    }

    // ---- 2단계: 거르기·접힘·선(보드 설계서 2.4·3.3·3.4·7.1) ----
    const rowOf = (regionId) => doc?.rows.get(regionId) ?? null;
    // 편람 영역 입력의 항목(card 핀) 글 — 따옴표 꼴이 달라도 같은 항목이면 같게
    const entryOf = (inputs) => {
      const p = Array.isArray(inputs) ? inputs.find((x) => x && x.pin === "card") : null;
      if (!p) return null;
      try { return String(JSON.parse(p.text)); } catch { return String(p.text); }
    };
    const toolOfCard = (card) => rowOf(card.regions[0])?.view?.selector?.tool_id ?? null;
    // 선정기 카드가 고른 형번: 사용자가 고른 것(selection.model), 없으면 엔진이 고른 것(report.model)
    const chosenModel = (cardId) => {
      const c = cardOf(cardId);
      const row = c && rowOf(c.regions[0]);
      const sel = row?.view?.selector;
      return (sel?.selection && typeof sel.selection === "object" && sel.selection.model) || row?.result?.selector?.report?.model || null;
    };
    // 판 편집은 한 줄 대기열(app.js edit → rust 차례)로 간다. 보낼 op 는 차례가 왔을 때 그때의 판으로 만든다(결함 찾기 1회차 4):
    // 앞 편집의 응답이 반영된 뒤라 연달아 누른 칩·별표·접힘이 서로를 덮지 않고, 화살표 옮기기 묶음(edit 가 먼저 보냄)의 자리도 덮지 않는다.
    // 그 사이 다른 판으로 바뀌었으면 보내지 않는다(null).
    const later = (make) => { const d = doc; return () => (doc === d && model ? make() : null); };
    // 카드 view 바꾸기 = 노드 통째 board_patch 한 번(되돌리기 한 번, 계산 안 함). change(그때의 view) → 새 view
    function setCardView(id, change) {
      return ctx.edit(later(() => {
        const card = cardOf(id);
        const next = card && change(card.view);
        return !card || JSON.stringify(next) === JSON.stringify(card.view) ? null : M.patchCard(card, { view: next });
      }));
    }
    function toggleFold(id) {
      const card = cardOf(id);
      const cEl = cardEls.get(id);
      if (!card || !cEl || !F.hasFold(card.kind)) return;
      const next = !cEl.classList.contains("bd-folded"); // 보이는 상태의 반대(응답 전에 두 번 누르면 제자리)
      cEl.classList.toggle("bd-folded", next); // 응답 전에 바로 보인다(실패하면 render 가 판 값으로 되돌린다)
      place(cEl, geom(card), next);
      paintFoot(card, cEl, next);
      linesSoon();
      void setCardView(id, (v) => F.setFolded(v, next)).then((ok) => { if (!ok) render(); });
    }
    // 발치 '전체 보기'(결함 찾기 1회차 1): 줄·열 칩과 한 구간을 모두 푼다 — 낡은 값이 남았어도 한 번에 돌아온다
    function clearFilters(id) {
      void setCardView(id, (v) => F.clearFilters(v));
    }
    // 선정기 카드의 pick 선: 이어져 있으면 풀고, 아니면 가장 가까운 같은 도구 부품 카드와 잇는다(board_patch edges — 되돌리기 한 번)
    function toggleLink(id) {
      void ctx.edit(later(() => {
        const card = cardOf(id);
        if (!card) return null;
        const linked = M.pickLinks(model).filter((l) => l.from === id);
        if (linked.length) return M.unlinkOp(linked.map((l) => l.id));
        const [to] = M.pickTargets(model, card, toolOfCard);
        return to ? M.linkOp(model, geom(card), geom(to)) : null;
      }));
    }
    // 발치: 근거 접힘 단추 · 숨긴 수(편람)·후보 수(부품)·고른 형번(선정기) · 잇기 단추
    function paintFoot(card, cEl, folded = F.folded(card.view, card.kind)) {
      const foldable = card.id !== LOOSE && F.hasFold(card.kind);
      cEl._fold.hidden = !foldable;
      cEl._fold.textContent = folded ? "▸ 근거" : "▾ 근거";
      cEl._fold.setAttribute("aria-expanded", String(!folded));
      cEl._fold.setAttribute("aria-label", folded ? "근거 펼치기" : "근거 접기");
      cEl._fold.title = folded ? "근거 펼치기 — 출처·조건·나머지 내용(내보내기에는 늘 전부 실립니다)" : "근거 접기 — 결론만 보기";
      let info = "";
      if (card.kind === "handbook") {
        const hb = hiddenOf.get(card.id);
        const h = [...(hb?.hidden.values() ?? [])].reduce((a, b) => a + b, 0);
        info = [hb?.pin ? "한 구간" : "", h ? `${h}줄 숨김` : ""].filter(Boolean).join(" · "); // 낡은 한 구간(없는 표·못 찾는 줄)은 '한 구간' 이 아니다(결함 찾기 2회차 2)
      } else if (card.kind === "parts") {
        const wb = parts.get(card.regions[0])?.wb;
        if (wb && Number.isFinite(wb.total)) info = wb.total > wb.left ? `${wb.total - wb.left}줄 숨김 · 후보 ${wb.left}/${wb.total}` : `후보 ${wb.total}`;
      } else if (card.kind === "selector") {
        const sel = rowOf(card.regions[0])?.view?.selector;
        const own = sel?.selection && typeof sel.selection === "object" && sel.selection.model;
        const m = chosenModel(card.id);
        if (m) info = own ? `고른 것 ${m}` : `추천 ${m}`; // 사람이 아직 안 골랐으면 엔진이 앞세운 형번(영역의 '고른 것 아직 고르지 않음' 과 어긋나지 않게)
      }
      if (card.kind === "table" && cEl._tv?.hidden) info = `${cEl._tv.hidden}줄 숨김`;
      cEl._info.textContent = info;
      cEl._all.hidden = !((card.kind === "handbook" || card.kind === "parts" || card.kind === "table") && card.id !== LOOSE && F.filtered(card.view));
      // 계산 카드: '＋ 줄'(늘 보임)과 '대입값' 접힘(대입값을 켠 줄이 있거나 접어 둔 때만)
      const calc = card.kind === "calc" && card.id !== LOOSE;
      cEl._addline.hidden = !calc;
      const foldedSteps = calc && K.stepsFolded(card.view);
      const stepsN = calc ? K.stepsOn(card, rowOf) : 0;
      cEl._steps.hidden = !(foldedSteps || stepsN);
      cEl._steps.textContent = foldedSteps ? "▸ 대입값" : "▾ 대입값";
      cEl._steps.title = foldedSteps ? "대입값 보이기 — 줄마다 켠 대입값을 다시 보입니다" : "대입값 접기 — 줄마다 켠 대입값을 가립니다(켠 것은 그대로, 내보내기에는 늘 실립니다)";
      cEl._steps.setAttribute("aria-label", foldedSteps ? "대입값 펼치기" : "대입값 접기");
      cEl._steps.setAttribute("aria-expanded", String(!foldedSteps));
      const linked = card.kind === "selector" && M.pickLinks(model).some((l) => l.from === card.id);
      const can = card.kind === "selector" && !linked && M.pickTargets(model, card, toolOfCard).length > 0;
      cEl._link.hidden = !(linked || can);
      cEl._link.textContent = linked ? "잇기 풀기" : "부품 카드와 잇기";
      cEl._link.title = linked ? "부품 카드로 가는 선을 풉니다" : "같은 도구의 부품 카드에 선을 이어 고른 형번 줄을 같은 색으로 봅니다";
      cEl._link.setAttribute("aria-label", cEl._link.textContent);
      cEl._foot.hidden = !foldable && !info && cEl._link.hidden && cEl._all.hidden && cEl._addline.hidden && cEl._steps.hidden;
    }

    // 부품 카드: 작업대 응답(selector_workbench)을 영역 결과·작업대 상태가 바뀔 때만 다시 받는다(화면 전용, 저장 안 함)
    // 별표는 다시 받는 까닭이 아니다(결함 찾기 2회차 1 — 자동 계산을 끈 문서에서 별표 편집 뒤 다시 받으면 STALE_INPUT 으로 표가 사라졌다):
    // 키는 도구·결과 입력·작업대 상태뿐이고, 별표한 형번은 받을 때의 쓴 줄로 compare(16개까지)에 실어 조건 밖이어도 지금 값을 받는다(1회차 3).
    function partsState(id, row) {
      const sel = row.view.selector;
      const key = JSON.stringify([sel.tool_id, row.result?.selector?.inputs ?? null, sel.workbench ?? null]);
      let st = parts.get(id);
      if (!st) parts.set(id, (st = { key: null, want: null, wb: null, error: "", busy: false, gen: 0 }));
      st.want = key;
      if (st.key !== key && !st.busy && row.result) fetchParts(id, st);
      return st;
    }
    function fetchParts(id, st) {
      const docId = doc.id, key = st.want;
      st.busy = true;
      const compare = C.compareOf(rowOf(id)?.view?.selector?.used);
      // 못 받으면 앞서 받은 후보를 두고 까닭만 보인다(별표 줄·빼기가 막히지 않게 — 결함 찾기 2회차 1)
      Promise.resolve(ctx.invoke?.("selector_workbench", { id: docId, region: id, compare }))
        .then((res) => { const wb = res?.workbench ?? null; if (wb) st.wb = wb; st.error = wb ? "" : "작업대 응답이 비었습니다"; },
          (e) => { st.error = String(e?.message ?? e).replace(/^Error: /, ""); })
        .finally(() => {
          st.busy = false;
          st.key = key;
          st.gen += 1;
          if (doc?.id !== docId || parts.get(id) !== st) return;
          const row = rowOf(id);
          if (row && st.want !== key) { partsState(id, row); return; } // 그 사이 바뀌었다 — 다시 받는다
          const card = model?.cards.find((c) => c.regions[0] === id);
          const cEl = card && cardEls.get(card.id);
          if (cEl) { paintParts(card, cEl); attach(cEl, card.regions); paintFoot(card, cEl); }
        });
    }
    function paintParts(card, cEl) {
      const id = card.regions[0];
      const row = rowOf(id);
      const sel = row?.view?.selector;
      if (!sel) { cEl._panel = null; return; }
      const st = partsState(id, row);
      const spec = root.padWbState?.specOf(ctx.tool?.(sel.tool_id) ?? null) ?? null;
      const picked = new Set(M.pickLinks(model).filter((l) => l.to === card.id).map((l) => chosenModel(l.from)).filter(Boolean).map(String));
      const used = Array.isArray(sel.used) ? sel.used : [];
      const open = { cols: !!chipOpen.get(`${card.id}:cols`) };
      const sig = JSON.stringify([st.gen, st.error, card.view, used, [...picked], open, sel.workbench ?? null]);
      if (cEl._panel && cEl._panelSig === sig) return;
      const act = cEl._panel?.contains(document.activeElement) ? document.activeElement.dataset.mark || document.activeElement.getAttribute("aria-label") : null;
      const panel = C.partsPanel(document, st, spec, card.view, used, picked, {
        facet: (key, value) => void ctx.edit(later(() => {
          const s = rowOf(id)?.view?.selector;
          return s && root.padWbState ? { op: "set_selector", region: id, inputs: s.inputs, selection: s.selection ?? null, workbench: root.padWbState.toggleEnum(s.workbench, key, value) } : null;
        })),
        col: (key) => setCardView(card.id, (v) => F.togglePartsCol(v, F.partsColumns(spec?.facets, st.wb?.rows), key)),
        // 별표는 차례가 왔을 때의 쓴 줄에서 켜고 끈다(응답 전에 두 번 누르면 제자리)
        star: (snap) => void ctx.edit(later(() => {
          const cur = rowOf(id)?.view?.selector?.used;
          const list = Array.isArray(cur) ? cur : [];
          const rest = list.filter((u) => !C.isPartsUsed(u, snap.cells[0]));
          return { op: "set_selector_evidence", region: id, used: rest.length < list.length ? rest : [...rest, snap] };
        })),
        workbench: () => ctx.openWorkbench?.(id),
        workbenchState: () => rowOf(id)?.view?.selector?.workbench ?? null,
      }, open, (k, v) => { chipOpen.set(`${card.id}:${k}`, v); const c = cardOf(card.id); if (c) { paintParts(c, cEl); attach(cEl, c.regions); } });
      if (cEl._panel?.isConnected) cEl._panel.replaceWith(panel);
      cEl._panel = panel;
      cEl._panelSig = sig;
      if (act) [...panel.querySelectorAll("button")].find((b) => (b.dataset.mark || b.getAttribute("aria-label")) === act)?.focus({ preventScroll: true });
      linesSoon();
    }

    // 편람 카드의 표 거르기(app.js paintSel → selectorview drawCard 의 opts.board). 판에 없는 행·다른 종류 카드는 null(그리기 그대로).
    function selBoard(row) {
      const id = row?.view?.id;
      if (!doc || !model || !id || (row.docId && row.docId !== doc.id)) return null;
      const card = cardOf(model.owner.get(id));
      if (!card || card.kind !== "handbook") return null;
      const hid = { hidden: new Map(), pin: false };
      hiddenOf.set(card.id, hid);
      return {
        // tables = 그 카드의 표 전부(한 구간이 지금 살아 있는지 — 낡은 한 구간은 다른 표를 가리지 않는다)
        table(n, t, used, tables) {
          const view = card.view;
          const tv = F.tableView(view, n, t, used, tables);
          hid.hidden.set(n, tv.hidden);
          if (tv.pin === "here") hid.pin = true;
          if (tv.pin === "other" && !tv.rows.length) return { hide: true };
          const k = `${card.id}#${n}`;
          const open = { rows: !!chipOpen.get(`${k}:rows`), cols: !!chipOpen.get(`${k}:cols`) };
          const chips = C.tableChips(document, tv, t, {
            row: (v) => setCardView(card.id, (w) => F.toggleRow(w, n, t, v)),
            clearRows: () => setCardView(card.id, (w) => F.clearRows(w, n)),
            col: (i) => setCardView(card.id, (w) => F.toggleCol(w, n, t, i)),
            unpin: () => setCardView(card.id, (w) => F.unpin(w)),
          }, open, (key, v) => { chipOpen.set(`${k}:${key}`, v); ctx.repaint?.(id); });
          return { rows: new Set(tv.rows), cols: tv.cols, chips, pinAt: tv.pin === "here" ? F.pinIndex(view, n, t) : -1, onPin: (i) => setCardView(card.id, (w) => F.pinRow(w, n, t, i)) };
        },
      };
    }
    // 영역을 다시 그린 뒤(app.js paintSel 끝): 발치의 숨긴 수·고른 형번과 선 끝(표 줄 자리)을 맞춘다
    function painted(row) {
      const cardId = model?.owner.get(row?.view?.id);
      const card = cardId && cardOf(cardId), cEl = cardId && cardEls.get(cardId);
      if (card && cEl) {
        const strips = paintVals(card, cEl);
        const tbl = card.kind === "table" && paintTable(card, cEl);
        const lost = card.kind === "parts" && cEl._panel && !cEl._panel.isConnected; // 영역을 새로 만들면(가상화) 안에 든 후보 표를 다시 넣는다
        if (strips || tbl || lost) attach(cEl, card.regions);
        paintFoot(card, cEl);
      }
      if (card) for (const l of M.pickLinks(model)) if (l.from === cardId) { const p = cardOf(l.to), pe = cardEls.get(l.to); if (p && pe) paintParts(p, pe); } // 선정기가 고른 형번이 바뀌면 이은 부품 표의 색 줄도
      linesSoon();
    }

    // ---- 3단계: 계산 카드·값 칩·표 카드(보드 설계서 2.4 calc·table·3.3·3.4, 7.1 3단계 줄) ----
    // 줄 밑 띠(.bd-vals): 줄 번호(계산 줄이 둘 이상) · 그 줄이 내놓는 값 칩(손잡이) · 오류 안내. 모양이 같으면 DOM 을 그대로 둔다(끌고 있는 칩을 바꾸지 않게).
    // 반환: 띠가 바뀌었는가(바뀌었으면 호출한 쪽이 attach 로 붙인다).
    function paintVals(card, cEl) {
      if (!VALS_KINDS.includes(card.kind) || card.id === LOOSE) { const had = !!cEl._strips; cEl._strips = null; return had; }
      const where = K.whereOf(model, headTitle);
      const multi = card.kind === "calc" && card.regions.length > 1;
      const next = new Map();
      card.regions.forEach((id, i) => {
        const row = rowOf(id);
        if (!row?.view) return;
        const all = K.handlesOf({ regions: [id] }, rowOf);
        const open = !!cEl._open?.has(id) && all.length > K.MAX_HANDLES; // '+n' 을 눌러 펼친 줄(화면 상태 — 저장 안 함)
        const shown = open ? all : all.slice(0, K.MAX_HANDLES);
        const note = K.lineNote(row.result, id, card.id, where, row.result?.code === "incomplete_input" ? K.incompleteSources(row.view?.reads, rowOf, where, card.id) : []);
        const n = multi ? i + 1 : 0;
        const sig = JSON.stringify([n, shown.map((h) => [h.text, h.label, h.unit, h.incomplete ?? ""]), all.length - shown.length, open, note]);
        const old = cEl._strips?.get(id);
        if (old?.sig === sig) { next.set(id, old); return; }
        const strip = K.strip(document, { n, handles: shown, more: all.length - shown.length, open, note });
        if (strip) { strip.dataset.for = id; next.set(id, { sig, el: strip }); }
      });
      const prev = cEl._strips;
      const changed = next.size !== (prev?.size ?? 0) || [...next].some(([id, v]) => prev?.get(id) !== v);
      cEl._strips = next.size ? next : null;
      return changed;
    }
    // 계산 카드 '＋ 줄': 마지막 줄 뒤에 수식 줄 하나(같은 카드 안 — insert_region + card, 되돌리기 한 번). 새 줄이 생기면 그 줄 입력칸으로 간다.
    function addLine(id) {
      const card0 = cardOf(id);
      if (!card0 || card0.kind !== "calc") return Promise.resolve(false);
      let before = null;
      // 끝 줄은 차례가 왔을 때 정한다 — 줄 ↑↓ 가 대기 중일 때 눌러도 그 순서가 반영된 끝에 붙는다(결함 찾기 1회차, 확인 필요 항목)
      return ctx.edit(later(() => {
        const card = cardOf(id);
        if (!card || card.kind !== "calc") return null;
        before = new Set(card.regions);
        const last = card.regions[card.regions.length - 1];
        return { op: "insert_region", kind: "math", card: id, ...(last ? { after: last } : {}) };
      })).then((ok) => {
        const made = ok && before && cardOf(id)?.regions.find((r) => !before.has(r));
        if (made) ctx.focusLine?.(made);
        return ok;
      });
    }
    // 줄 위·아래 옮기기(영역 행의 ↑↓): 카드 안 순서 `regions[]` 만 바꾼다(영역 순서·계산 순서는 그대로 — 식은 의존 순서로 계산한다).
    // 카드에 든 영역이면 true(끝 줄이라 옮길 것이 없어도), 아니면 false(문서 화면의 옮기기가 한다).
    function moveLine(regionId, dir) {
      const first = cardOf(model?.owner.get(regionId));
      if (!first) return false;
      if (K.reorder(first.regions, regionId, dir)) {
        void ctx.edit(later(() => {
          const c = cardOf(first.id);
          const regions = c && K.reorder(c.regions, regionId, dir);
          return regions ? M.patchCard(c, { regions }) : null;
        }));
      }
      return true;
    }
    // 대입값 접힘(view.fold.steps): 응답 전에 바로 가리고, 판 값은 board_patch 한 번
    function toggleSteps(id) {
      const card = cardOf(id), cEl = cardEls.get(id);
      if (!card || !cEl) return;
      const next = !cEl.classList.contains("bd-nosteps");
      cEl.classList.toggle("bd-nosteps", next);
      paintFoot(card, cEl, undefined);
      void setCardView(id, (v) => K.setStepsFolded(v, next)).then((ok) => { if (!ok) render(); });
    }
    // 줄의 '대입값' 단추(app.js `.steps`): 대입값을 접어 둔 계산 카드면 펴기만 한다 — 줄의 show_steps 를 뒤집으면 켜 둔 줄이 꺼져 버린다(결함 찾기 1회차 10).
    // 누른 줄이 꺼져 있었으면 펴기와 켜기를 한 묶음(되돌리기 한 번)으로 보낸다. 접힌 카드가 아니면 false(app.js 가 평소처럼 뒤집는다).
    function stepsPress(regionId) {
      const first = cardOf(model?.owner.get(regionId));
      const cEl = first && cardEls.get(first.id);
      if (first?.kind !== "calc" || !cEl?.classList.contains("bd-nosteps")) return false; // 화면에 보이는 상태로 본다(접는 응답 전에 누를 수도 있다)
      cEl.classList.remove("bd-nosteps");
      paintFoot(first, cEl, undefined);
      void ctx.edit(later(() => {
        const card = cardOf(first.id);
        if (!card) return null;
        const patch = K.stepsFolded(card.view) ? M.patchCard(card, { view: K.setStepsFolded(card.view, false) }) : null;
        const off = !rowOf(regionId)?.view?.show_steps;
        const on = off ? { op: "set_show_steps", region: regionId, on: true } : null;
        return patch && on ? { op: "batch", ops: [patch, on] } : patch ?? on;
      })).then((ok) => { if (!ok) render(); });
      return true;
    }

    // 표 카드: 표 영역 하나 + 줄·열 칩(편람 표와 같은 filters.js 꼴, 표 번호 0). 영역 그리기는 그대로 두고 거른 줄·열만 숨긴다.
    function tableOf(card) {
      const row = rowOf(card.regions[0]);
      const spec = row?.view?.kind === "table" ? row.view.spec : null;
      if (!spec || !Array.isArray(spec.columns) || !Array.isArray(spec.cells)) return null;
      return { columns: spec.columns.map((c) => String(c?.name ?? "")), rows: spec.cells };
    }
    function hideCells(cEl) {
      const tv = cEl._tv;
      if (!tv) return;
      const rows = new Set(tv.rows), cols = new Set(tv.cols);
      const set = (e, off) => { if (off !== (e.style.display === "none")) e.style.display = off ? "none" : ""; };
      for (const c of cEl._body.querySelectorAll(".pad-table th[data-col], .pad-table td[data-col]")) {
        const r = Number(c.dataset.row);
        set(c, !cols.has(Number(c.dataset.col)));
        if (r >= 2 && c.parentElement) set(c.parentElement, !rows.has(r - 2)); // 줄: tr 째로(칸 몇 개만 가리면 줄이 빈 틀로 남는다)
      }
    }
    // 반환: 칩 줄을 새로 만들었는가
    function paintTable(card, cEl) {
      const t = tableOf(card);
      if (!t) { const had = !!cEl._panel; cEl._panel = null; cEl._tv = null; return had; }
      const tv = F.tableView(card.view, 0, t);
      cEl._tv = tv;
      if (!cEl._obs && root.MutationObserver) { // 표 영역이 다시 그려지면(칸 고침) 숨김을 다시 건다 — style 만 바꾸므로 되먹임이 없다
        cEl._obs = new root.MutationObserver(() => hideCells(cEl));
        cEl._obs.observe(cEl._body, { childList: true, subtree: true });
      }
      const open = { rows: !!chipOpen.get(`${card.id}#0:rows`), cols: !!chipOpen.get(`${card.id}#0:cols`) };
      const sig = JSON.stringify([t, card.view, open]);
      if (cEl._panelSig === sig && cEl._panelKind === "table") { hideCells(cEl); return false; }
      const chips = C.tableChips(document, tv, t, {
        row: (v) => setCardView(card.id, (w) => F.toggleRow(w, 0, t, v)),
        clearRows: () => setCardView(card.id, (w) => F.clearRows(w, 0)),
        col: (i) => setCardView(card.id, (w) => F.toggleCol(w, 0, t, i)),
        unpin: () => setCardView(card.id, (w) => F.unpin(w)),
      }, open, (key, v) => { chipOpen.set(`${card.id}#0:${key}`, v); const c = cardOf(card.id); if (c) { paintTable(c, cEl); attach(cEl, c.regions); } });
      cEl._panelSig = sig;
      cEl._panelKind = "table";
      if (chips) chips.classList.add("bd-tblchips");
      if (cEl._panel?.isConnected && chips) cEl._panel.replaceWith(chips);
      cEl._panel = chips;
      hideCells(cEl);
      linesSoon();
      return true;
    }

    // 값 칩(손잡이) 끌기: 칩을 끌어 계산 줄·셀렉터 입력칸·입력 칸에 놓으면 참조 글자를 커서 자리에 끼운다. 그냥 누르면 마지막으로 고른 칸에 끼운다.
    // 칸 찾기·끼우기는 app.js(refTarget·insertRef — 행·편집기를 아는 쪽). 눌러도 칸의 포커스·커서가 그대로이도록 mousedown 을 막는다.
    let lastEd = null; // 마지막으로 포커스한 입력 칸(칩을 누를 때 끼울 곳)
    let lastRegion = null; // 그 칸이 든 영역 id — 칸이 다시 그려져 떨어져도(수식칸이 확정되며 정적으로 돌아감) 영역으로 다시 찾는다(결함 찾기 2회차 1)
    world.addEventListener("focusin", (e) => {
      if (!ctx.refTarget?.(e.target)) return;
      lastEd = e.target;
      lastRegion = e.target.closest?.("[data-region-id]")?.dataset.regionId ?? null;
    });
    world.addEventListener("mousedown", (e) => { if (e.target.closest?.(".bd-handle")) e.preventDefault(); });
    // 칩을 마지막으로 고른 칸에 넣는다(눌림 = 끌지 않고 뗌, 또는 키보드 Enter·Space)
    function insertAtLast(text) {
      let t = lastEd?.isConnected ? ctx.refTarget?.(lastEd) : null;
      if (!t && lastRegion) t = ctx.refTarget?.(world.querySelector(`[data-region-id="${lastRegion}"]`)); // 정적으로 돌아간 수식 줄은 원문 칸으로 열어 넣는다(insertRef)
      if (t) void ctx.insertRef(t, text);
      else ctx.say?.("넣을 칸을 먼저 누르거나, 값을 계산 줄·입력 칸 위로 끌어 놓으세요", false);
    }
    // 키보드: 단추의 click 은 마우스면 detail ≥ 1(마우스는 아래 pointerdown 이 이미 처리), 키보드 Enter·Space 면 0
    world.addEventListener("click", (e) => {
      const h = e.target.closest?.(".bd-handle");
      if (h && e.detail === 0) { insertAtLast(h.dataset.ref); return; }
      const more = e.target.closest?.(".bd-more");
      if (!more) return;
      const strip = more.closest(".bd-vals"), cEl = more.closest(".bd-card");
      const id = strip?.dataset.for;
      if (!id || !cEl) return;
      (cEl._open ||= new Set()).has(id) ? cEl._open.delete(id) : cEl._open.add(id);
      const card = cardOf(cEl.dataset.card);
      if (card && paintVals(card, cEl)) attach(cEl, card.regions);
      linesSoon();
      if (e.detail === 0) { // 키보드로 눌렀으면 띠가 다시 그려져 단추가 바뀐다 — 같은 자리 단추로 초점을 돌려준다(결함 찾기 2회차 2)
        const again = cEl.querySelector(`.bd-vals[data-for="${id}"] .bd-more`) ?? cEl.querySelector(`.bd-vals[data-for="${id}"] .bd-handle`);
        again?.focus({ preventScroll: true });
      }
    });
    world.addEventListener("pointerdown", (e) => {
      const h = e.target.closest?.(".bd-handle");
      if (!h || e.button !== 0 || !doc) return;
      const text = h.dataset.ref, start = { x: e.clientX, y: e.clientY };
      let ghost = null, hot = null;
      const mark = (t) => {
        if (hot === t?.mark) return;
        hot?.classList.remove("bd-drop");
        hot = t?.mark ?? null;
        hot?.classList.add("bd-drop");
      };
      const move = (m) => {
        if (!ghost && Math.hypot(m.clientX - start.x, m.clientY - start.y) < DRAG_PX) return;
        if (!ghost) {
          ghost = el("div", "bd-ghost", text);
          ghost.setAttribute("aria-hidden", "true");
          document.body.append(ghost);
        }
        ghost.style.transform = `translate(${m.clientX + 8}px, ${m.clientY + 8}px)`;
        mark(ctx.refTarget?.(document.elementFromPoint(m.clientX, m.clientY)));
      };
      const up = (u) => {
        document.removeEventListener("pointermove", move);
        document.removeEventListener("pointerup", up);
        document.removeEventListener("pointercancel", up);
        mark(null);
        ghost?.remove();
        if (u.type === "pointercancel") return;
        if (ghost) {
          const t = ctx.refTarget?.(document.elementFromPoint(u.clientX, u.clientY));
          if (t) void ctx.insertRef(t, text);
          else ctx.say?.("여기에는 값을 놓을 수 없습니다 — 계산 줄이나 입력 칸 위에 놓으세요", false);
        } else insertAtLast(text);
      };
      document.addEventListener("pointermove", move);
      document.addEventListener("pointerup", up);
      document.addEventListener("pointercancel", up);
    });

    // 선: 값 선(영역 defines/reads — 저장 안 함)과 pick 선(board.edges). 판 좌표 SVG 한 장(카드 아래), 한 프레임에 한 번만 다시 그린다.
    function linesSoon() {
      if (!linesTimer) linesTimer = requestAnimationFrame(() => { linesTimer = 0; drawLines(); });
    }
    const svgEl = (tag, attrs) => {
      const e = document.createElementNS(SVG, tag);
      for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v));
      return e;
    };
    // 부품 카드 안 그 형번 줄의 판 y(카드 몸 밖으로 굴러 나갔으면 몸 가장자리) — 없으면 null(카드 가운데)
    function pickRowY(cardId, modelName, box) {
      const cEl = cardEls.get(cardId);
      if (!cEl?._panel || !modelName) return null;
      const tr = [...cEl._panel.querySelectorAll("tr[data-model]")].find((r) => r.dataset.model === String(modelName));
      if (!tr) return null;
      const cr = cEl.getBoundingClientRect(), rr = tr.getBoundingClientRect(), br = cEl._body.getBoundingClientRect();
      if (!rr.height) return null;
      const mid = Math.min(br.bottom, Math.max(br.top, (rr.top + rr.bottom) / 2));
      return box.y + (mid - cr.top) / view.scale;
    }
    function drawLines() {
      if (!doc || !model) { wires.replaceChildren(); legend.hidden = true; linesSig = ""; return; }
      const names = new Map();
      for (const [id, row] of doc.rows) names.set(id, { defines: row.view?.defines, reads: row.view?.reads });
      const vals = M.valueLinks(model, names), picks = M.pickLinks(model);
      const boxes = new Map();
      const boxOf = (id) => {
        if (boxes.has(id)) return boxes.get(id);
        const c = cardOf(id), cEl = cardEls.get(id);
        const g = c && geom(c);
        const b = g && cEl ? { id, x: g.x, y: g.y, width: g.width, height: cEl.classList.contains("bd-folded") ? cEl.offsetHeight || g.height : g.height } : null;
        boxes.set(id, b);
        return b;
      };
      const specs = []; // [cls, d, cx, cy, label, lx, ly] — 지난번과 같으면 DOM 을 건드리지 않는다(휠·굴리기마다 불려 배치를 더럽히지 않게)
      const r1 = (v) => Math.round(v * 10) / 10;
      const wire = (cls, p, ps, q, qs, label) => specs.push([cls, M.wirePath(p, ps, q, qs), r1(q.x), r1(q.y), label || "", Math.round((p.x + q.x) / 2), Math.round((p.y + q.y) / 2) - 5]);
      for (const l of vals) {
        const a = boxOf(l.from), b = boxOf(l.to);
        if (!a || !b) continue;
        const [sa, sb] = M.autoSides(a, b);
        const shown = l.names.filter((n) => !doc.rows.has(n)); // 영역 id(선정기 결과 r1 같은 것)는 글로 안 붙인다 — 사람이 지은 이름만
        wire("value", M.anchor(a, sa), sa, M.anchor(b, sb), sb, shown.slice(0, 2).join(", ") + (shown.length > 2 ? " …" : ""));
      }
      for (const l of picks) {
        const a = boxOf(l.from), b = boxOf(l.to);
        if (!a || !b) continue;
        const right = a.x + a.width / 2 <= b.x + b.width / 2;
        const [sa, sb] = right ? ["right", "left"] : ["left", "right"];
        wire("pick", M.anchor(a, sa), sa, M.anchor(b, sb, pickRowY(l.to, chosenModel(l.from), b)), sb, null);
      }
      const sig = JSON.stringify([specs, vals.length, picks.length]);
      if (sig === linesSig) return;
      linesSig = sig;
      wires.replaceChildren(...specs.map(([cls, d, cx, cy, label, lx, ly]) => {
        const g = svgEl("g", { class: `bd-wire ${cls}` });
        g.append(svgEl("path", { d }), svgEl("circle", { cx, cy, r: 3.5 }));
        if (label) {
          const t = svgEl("text", { x: lx, y: ly, "text-anchor": "middle" });
          t.textContent = label;
          g.append(t);
        }
        return g;
      }));
      wires.dataset.value = String(vals.length);
      wires.dataset.pick = String(picks.length);
      const kinds = [[vals.length, "value", "값 선(정의 → 읽는 카드)"], [picks.length, "pick", "고른 형번(같은 색 줄)"]].filter(([n]) => n);
      legend.replaceChildren(...kinds.map(([, cls, text]) => { const sp = el("span", `bd-lg ${cls}`); sp.append(el("i"), text); return sp; }));
      legend.hidden = !kinds.length;
    }

    // ---- 문서 연결(app.js 가 부른다) ----
    function mount(d, board, readingOrder) {
      unmount();
      ctx.library?.close?.(); // 판 찾기 상자는 body 에 붙어 있어 판이 바뀌어도 남는다 — 다른 판에 넣지 않게 닫는다(결함 찾기 1회차 9)
      doc = d;
      raw = board;
      model = M.read(board);
      host.classList.add("bd-on");
      host.setAttribute("aria-label", "판");
      order = Array.isArray(readingOrder) ? readingOrder : [];
      host.replaceChildren(top, lib, pane, expPanel);
      ctx.library?.mount(lib);
      world.append(wires);
      render();
      for (const c of model?.cards ?? []) if (c.kind === "handbook") for (const r of c.regions) ctx.repaint?.(r); // 판을 붙이기 전에 그린 편람 행은 칩 없이 그려졌다
      const saved = loadView();
      if (saved) setView(saved);
      else requestAnimationFrame(() => fit()); // 판 크기를 안 뒤에
      paintView();
      if (model?.problems.length) ctx.say?.(`판을 읽으며 고칠 것이 있었습니다: ${model.problems.slice(0, 3).join(", ")}`, "warn");
    }
    // 편집 응답 뒤: board 가 바뀌었으면(갱신에 board 가 있으면) 다시 읽고, 새로 생긴·지워진 행을 카드에 붙인다.
    function update(board, readingOrder) {
      if (!doc) return;
      if (Array.isArray(readingOrder)) order = readingOrder;
      if (board !== undefined && board !== raw) {
        const before = new Map((model?.cards ?? []).map((c) => [c.id, c]));
        raw = board;
        model = M.read(board);
        // 편람 카드의 view(칩·한 구간)가 바뀌면 그 영역을 다시 그린다 — 거른 표는 selectorview 가 그린다
        for (const c of model.cards) {
          const old = before.get(c.id);
          if (c.kind === "handbook" && (!old || JSON.stringify(old.view) !== JSON.stringify(c.view) || old.regions.join() !== c.regions.join())) for (const r of c.regions) ctx.repaint?.(r);
        }
      }
      render();
    }
    function unmount() {
      if (!doc && !host.classList.contains("bd-on")) return;
      ctx.library?.close?.();
      setExportOpen(false);
      order = [];
      if (nudge) { clearTimeout(nudge.timer); nudge = null; } // 보내지 않은 화살표 옮기기는 떠나기 전 flushPending 이 보낸다(app.js flush)
      endGesture();
      for (const cEl of cardEls.values()) cEl._body.replaceChildren(); // 행 요소는 app.js 가 다시 쓴다(다음 화면이 붙인다)
      cardEls.clear();
      groupEls.clear();
      override.clear();
      selected.clear();
      parts.clear();
      hiddenOf.clear();
      chipOpen.clear();
      if (linesTimer) cancelAnimationFrame(linesTimer);
      linesTimer = 0;
      linesSig = "";
      wires.replaceChildren();
      legend.hidden = true;
      world.replaceChildren();
      host.classList.remove("bd-on", "bd-libopen");
      host.setAttribute("aria-label", "계산서 영역");
      doc = model = raw = null;
      clearTimeout(viewTimer);
    }
    // ---- 편집 ----
    async function commitGeom(ids, op) {
      const sent = new Map(ids.map((id) => [id, override.get(id)]));
      try { return await ctx.edit(op); } finally {
        for (const id of ids) if (override.get(id) === sent.get(id)) override.delete(id); // 성공이면 판이 이미 같은 자리, 실패면 옛 자리로 돌아간다(그 사이 새로 끈 자리는 그대로)
        render();
      }
    }
    // 덮어 그린 자리 중 판과 다른 것만 board_patch 로 보낸다 — 제자리에 놓은 끌기·크기는 보내지 않는다(되돌리기 기록·저장 안 함 표시가 생기지 않게, 결함 찾기 1회차 8).
    // 보낼 자리는 지금 정하고, 노드 원본(view 등)은 차례가 왔을 때의 판에서 읽는다 — 앞서 보낸 칩·접힘을 옛 노드로 덮지 않게(결함 찾기 1회차 4).
    function commitMoves(ids) {
      const moves = ids.map((id) => ({ id, card: cardOf(id), ...override.get(id) })).filter((m) => m.card && Number.isFinite(m.x) && (m.x !== m.card.x || m.y !== m.card.y));
      if (!moves.length) { for (const id of ids) override.delete(id); render(); return Promise.resolve(true); }
      return commitGeom(ids, later(() => {
        const now = moves.map((m) => ({ ...m, card: cardOf(m.id) })).filter((m) => m.card);
        return now.length ? M.patchMoves(now) : null;
      }));
    }
    // 화살표로 옮기던 것을 지금 보낸다(되돌리기·저장·떠나기 전에 app.js 가 부른다). 보낼 것이 없으면 바로 true.
    function flushPending() {
      if (!nudge) return Promise.resolve(true);
      const ids = [...nudge.ids];
      clearTimeout(nudge.timer);
      nudge = null;
      ctx.onPending?.();
      return commitMoves(ids);
    }
    function removeCards(ids) {
      const real = ids.filter((id) => id !== LOOSE && model?.cards.some((c) => c.id === id));
      for (const id of real) { selected.delete(id); void ctx.edit({ op: "remove_card", card: id }); }
    }
    // 카드 넣기: at(판 점)이 있으면 그 자리 그대로(끌어 놓은 자리), 없으면 보이는 판 가운데 근처 빈자리.
    function addAt(item, at) {
      if (!doc) return Promise.resolve(false);
      const [w, h] = M.sizeOf(item.kind);
      const center = M.toWorld(view, vw() / 2, vh() / 2);
      const spot = at ? { x: at.x, y: at.y } : M.freeSpot(boxes(), w, h, { x: center.x - w / 2, y: center.y - h / 2 });
      let op;
      try { op = M.addCardOp(item.kind, spot, item); } catch (e) { ctx.say?.(e.message, true); return Promise.resolve(false); }
      const before = new Set(model?.cards.map((c) => c.id) ?? []);
      return ctx.edit(op).then((ok) => {
        const made = ok && model?.cards.find((c) => !before.has(c.id));
        if (made) {
          select(made.id);
          if (!at) revealCard(made.id); // 끌어 놓은 카드는 판을 움직이지 않는다(놓은 자리 그대로 보이게)
        }
        return ok;
      });
    }
    const cardOf = (id) => model?.cards.find((c) => c.id === id) || null;
    function select(id, add = false) {
      if (!add) selected.clear();
      if (id) selected.add(id);
      for (const [cid, cEl] of cardEls) cEl.classList.toggle("bd-sel", selected.has(cid));
    }
    // 화면 밖 카드로 간다(찾기·새 카드): 카드 전체가 보이게 옮긴다(배율은 그대로).
    function revealCard(id) {
      const c = cardOf(id);
      if (!c) return;
      const v = view, w = vw() / v.scale, h = vh() / v.scale;
      if (c.x >= v.x && c.y >= v.y && c.x + c.width <= v.x + w && c.y + c.height <= v.y + h) return;
      setView({ x: c.x + c.width / 2 - w / 2, y: c.y + Math.min(c.height, h) / 2 - h / 2, scale: v.scale });
    }

    // ---- 누르기·끌기 ----
    function endGesture() {
      if (gesture?.pointer !== undefined && pane.hasPointerCapture?.(gesture.pointer)) pane.releasePointerCapture(gesture.pointer);
      gesture = null;
      pane.classList.remove("bd-panning");
    }
    pane.addEventListener("pointerdown", (e) => {
      if (!doc || gesture) return;
      const middle = e.button === 1;
      if (e.button !== 0 && !middle) return;
      const cardEl = e.target.closest?.(".bd-card");
      const id = cardEl?.dataset.card;
      const p = pointOf(e);
      if (!middle && cardEl && id !== LOOSE) {
        const gripEl = e.target.closest("[data-grip]");
        if (gripEl || (e.target.closest(".bd-head") && !e.target.closest("button"))) void flushPending();
        if (gripEl) {
          const c = cardOf(id) && geom(cardOf(id));
          if (!c) return;
          e.preventDefault();
          select(id);
          const fit = (cardEl.classList.contains("bd-folded") || !!cardEl.dataset.calcdoc) && !c.sized; // 내용 높이로 보이는 카드(접힌 것·계산기 카드)는 보이는 높이에서 시작한다
          gesture = { kind: "size", dir: gripEl.dataset.grip, pointer: e.pointerId, p, ids: [id], fit, base: { x: c.x, y: c.y, width: c.width, height: fit ? Math.round(cardEl.offsetHeight) : c.height }, moved: false };
        } else if (e.target.closest(".bd-head") && !e.target.closest("button")) {
          if (!selected.has(id) || e.shiftKey) select(id, e.shiftKey);
          const ids = [...selected].filter((x) => cardOf(x));
          gesture = { kind: "move", pointer: e.pointerId, p, ids, base: new Map(ids.map((x) => [x, { x: geom(cardOf(x)).x, y: geom(cardOf(x)).y }])), moved: false };
        } else {
          if (!selected.has(id)) select(id, e.shiftKey); // 카드 몸을 누르면 고르기만(영역 편집은 그대로)
          return;
        }
        pane.setPointerCapture?.(e.pointerId);
        return;
      }
      if (cardEl && !middle) return;
      if (!e.shiftKey) select(null);
      e.preventDefault();
      pane.focus({ preventScroll: true });
      gesture = { kind: "pan", pointer: e.pointerId, p, base: { ...view }, moved: false };
      pane.setPointerCapture?.(e.pointerId);
    });
    pane.addEventListener("pointermove", (e) => {
      if (!gesture || e.pointerId !== gesture.pointer) return;
      const p = pointOf(e);
      const dx = p.sx - gesture.p.sx, dy = p.sy - gesture.p.sy;
      if (!gesture.moved && Math.hypot(dx, dy) < DRAG_PX) return;
      gesture.moved = true;
      const s = view.scale;
      if (gesture.kind === "pan") {
        pane.classList.add("bd-panning");
        view = { ...view, x: gesture.base.x - dx / s, y: gesture.base.y - dy / s };
        viewMoved();
      } else if (gesture.kind === "move") {
        for (const id of gesture.ids) {
          const b = gesture.base.get(id);
          const c = cardOf(id);
          const o = { x: Math.round(b.x + dx / s), y: Math.round(b.y + dy / s) };
          override.set(id, o);
          if (c) place(cardEls.get(id), geom(c));
          cardEls.get(id)?.classList.add("bd-dragging");
        }
        linesSoon();
      } else if (gesture.kind === "size") {
        const id = gesture.ids[0];
        const { dir, base } = gesture;
        // 왼쪽·위쪽 변은 반대쪽 변을 그 자리에 두고 위치와 크기를 함께 바꾼다(최소 크기에서 멈추면 반대쪽 변이 안 움직인다)
        const [width, height] = M.clampSize(base.width + (dir.includes("e") ? dx / s : dir.includes("w") ? -dx / s : 0), base.height + (dir.includes("s") ? dy / s : dir.includes("n") ? -dy / s : 0));
        const x = dir.includes("w") ? base.x + base.width - width : base.x;
        const y = dir.includes("n") ? base.y + base.height - height : base.y;
        const c = cardOf(id);
        const vert = /[ns]/.test(dir) && Math.round(dy / s) !== 0;
        override.set(id, !gesture.fit ? { x, y, width, height } : vert ? { x, y, width, height, sized: true } : { x, y: c?.y ?? y, width, height: c?.height ?? height }); // 접힌 카드의 폭만 바꾸면 높이는 내용 높이 그대로
        if (c) place(cardEls.get(id), geom(c));
        linesSoon();
      }
    });
    const finish = (e) => {
      if (!gesture || e.pointerId !== gesture.pointer) return;
      const g = gesture;
      endGesture();
      for (const id of g.ids ?? []) cardEls.get(id)?.classList.remove("bd-dragging");
      if (!g.moved) return;
      if (g.kind === "pan") { ctx.onView?.(); return; }
      if (e.type === "pointercancel") { for (const id of g.ids) override.delete(id); render(); return; }
      if (g.kind === "move") void commitMoves(g.ids);
      else if (g.kind === "size") {
        const c = cardOf(g.ids[0]);
        const o = override.get(g.ids[0]);
        const pin = !!o?.sized && !!c && !F.sized(c.view);
        if (c && o && (pin || o.width !== c.width || o.height !== c.height || o.x !== c.x || o.y !== c.y)) void commitGeom(g.ids, later(() => { const now = cardOf(c.id); return now ? M.patchCard(now, { x: o.x, y: o.y, width: o.width, height: o.height, ...(pin ? { view: F.setSized(now.view) } : {}) }) : null; }));
        else { override.delete(g.ids[0]); render(); }
      }
    };
    pane.addEventListener("pointerup", finish);
    pane.addEventListener("pointercancel", finish);
    pane.addEventListener("dblclick", (e) => {
      if (!doc || e.target.closest?.(".bd-card")) return;
      const p = pointOf(e);
      ctx.library?.searchAt(M.toWorld(view, p.sx, p.sy), { x: e.clientX, y: e.clientY });
    });
    // 휠: 카드 안에서 스크롤할 것이 있으면 그 칸이 먼저, 아니면 판을 옮긴다. Ctrl(맥 ⌘)+휠은 누른 점 기준 배율.
    const scrollsFurther = (target, dx, dy) => {
      for (let n = target; n && n !== pane; n = n.parentElement) {
        const cs = getComputedStyle(n);
        if (dy && /(auto|scroll)/.test(cs.overflowY) && n.scrollHeight > n.clientHeight + 1 && (dy > 0 ? n.scrollTop + n.clientHeight < n.scrollHeight - 1 : n.scrollTop > 0)) return true;
        if (dx && /(auto|scroll)/.test(cs.overflowX) && n.scrollWidth > n.clientWidth + 1 && (dx > 0 ? n.scrollLeft + n.clientWidth < n.scrollWidth - 1 : n.scrollLeft > 0)) return true;
      }
      return false;
    };
    pane.addEventListener("wheel", (e) => {
      if (!doc) return;
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const p = pointOf(e);
        setView(M.zoomAt(view, p.sx, p.sy, view.scale * Math.exp(-e.deltaY * 0.0015)));
        return;
      }
      if (scrollsFurther(e.target, e.deltaX, e.deltaY)) return;
      e.preventDefault();
      const k = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? vh() : 1;
      const [dx, dy] = e.shiftKey && !e.deltaX ? [e.deltaY, 0] : [e.deltaX, e.deltaY];
      setView({ ...view, x: view.x + (dx * k) / view.scale, y: view.y + (dy * k) / view.scale });
    }, { passive: false });
    // 키보드: 판·카드 머리에 포커스가 있을 때만(카드 몸의 입력칸은 영역 몫).
    pane.addEventListener("keydown", (e) => {
      if (!doc || e.defaultPrevented || e.target.closest?.(".bd-body") || root.isImeKeyEvent?.(e)) return; // 한글 조합 중 키는 넘긴다(ime.js)
      const headCard = e.target.closest?.(".bd-card")?.dataset.card;
      if (headCard && !selected.has(headCard)) select(headCard);
      const ids = [...selected].filter((id) => cardOf(id));
      if (e.key === "Escape") { if (selected.size && !previewOn) { select(null); e.preventDefault(); } return; } // 내보내기 상자가 열려 있으면 Esc 는 상자부터 닫는다(문서의 onEsc)
      if ((e.key === "Delete" || e.key === "Backspace") && ids.length && !e.ctrlKey && !e.altKey) {
        e.preventDefault();
        removeCards(ids);
        pane.focus({ preventScroll: true });
        return;
      }
      const dir = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
      if (dir && ids.length && !e.ctrlKey && !e.altKey && !e.metaKey) {
        e.preventDefault();
        const step = e.shiftKey ? KEY_STEP_BIG : KEY_STEP;
        if (nudge && (nudge.ids.size !== ids.length || ids.some((id) => !nudge.ids.has(id)))) void flushPending(); // 고른 카드가 바뀌면 앞 옮기기를 먼저 보낸다
        for (const id of ids) {
          const c = geom(cardOf(id));
          const o = { x: c.x + dir[0] * step, y: c.y + dir[1] * step };
          override.set(id, o);
          place(cardEls.get(id), { ...c, ...o });
        }
        linesSoon();
        clearTimeout(nudge?.timer);
        nudge = { ids: new Set(ids), timer: setTimeout(() => void flushPending(), NUDGE_MS) };
        ctx.onPending?.();
      }
    });
    // 카드 머리에 포커스가 오면 그 카드를 고른다(Tab 으로 카드를 돌며 Delete·화살표).
    pane.addEventListener("focusin", (e) => {
      const id = e.target.classList?.contains("bd-head") ? e.target.closest(".bd-card")?.dataset.card : null;
      if (id && id !== LOOSE && !selected.has(id)) select(id);
    });
    // 창 크기가 바뀌면 보이는 카드도 바뀐다.
    if (root.ResizeObserver) new root.ResizeObserver(() => { if (doc) ctx.onView?.(); }).observe(pane);

    return {
      get active() { return !!doc; },
      mount, update, unmount, fit, addAt, select, revealCard, flushPending, selBoard, painted,
      pending: () => !!nudge, // 보내지 않은 화살표 옮기기가 있다(저장 대기)
      // 편람 카드의 항목을 바꾸는 set_selector 는 그 카드의 거르기(rows·cols·pin)를 푸는 board_patch 와 한 묶음으로 보낸다(되돌리기 한 번, 결함 찾기 1회차 1 — 리더 결정).
      // 쓴 줄(used)은 영역 몫이라 그대로. app.js edit 가 차례가 왔을 때 부른다(그때의 카드 view·영역 입력으로 견준다).
      withView(op) {
        if (!doc || !model || op?.op !== "set_selector" || typeof op.region !== "string") return op;
        const card = cardOf(model.owner.get(op.region));
        if (!card || card.kind !== "handbook" || !F.filtered(card.view)) return op;
        if (entryOf(rowOf(op.region)?.view?.selector?.inputs) === entryOf(op.inputs)) return op;
        return { op: "batch", ops: [op, M.patchCard(card, { view: F.clearFilters(card.view) })] };
      },
      // 판에서 영역 넣기(결함 찾기 1회차 4): 카드에 든 영역 뒤면 그 카드에, 아니면 보이는 판 가운데 근처 빈자리의 새 카드에(board_model.routeInsert).
      routeInsert(op, kind) {
        const [w, h] = M.sizeOf(op.kind === "calcdoc" ? "calcdoc" : kind);
        const center = M.toWorld(view, vw() / 2, vh() / 2);
        return M.routeInsert(model, op, M.freeSpot(boxes(), w, h, { x: center.x - w / 2, y: center.y - h / 2 }), kind);
      },
      // 보이는 판 가운데 근처 빈자리(그 종류 카드 크기로) — csv·xlsx 가져오기가 표 카드를 놓을 자리(5단계, 설계서 15.3)
      spotFor(kind) {
        const [w, h] = M.sizeOf(kind);
        const center = M.toWorld(view, vw() / 2, vh() / 2);
        const spot = M.freeSpot(boxes(), w, h, { x: center.x - w / 2, y: center.y - h / 2 });
        return { x: Math.round(spot.x), y: Math.round(spot.y) };
      },
      moveLine, stepsPress, addLine, // 3단계: 계산 카드 줄 옮기기·대입값 접힘·줄 더하기(app.js 가 부른다)
      scale: () => (doc ? view.scale : 1),
      view: () => ({ ...view }),
      setView,
      model: () => model,
      status(text) { statusEl.textContent = text; },
      // 영역 id → 그 영역이 든 카드로 판을 옮긴다(찾기·링크)
      reveal(regionId) { const id = model?.owner.get(regionId); if (id) revealCard(id); return id ?? null; },
      // 끌어 놓기 자리: 화면 좌표(clientX/Y)가 판 위면 판 점, 아니면 null
      worldAt(clientX, clientY) {
        const r = pane.getBoundingClientRect();
        if (clientX < r.left || clientX > r.right || clientY < r.top || clientY > r.bottom) return null;
        return M.toWorld(view, clientX - r.left, clientY - r.top);
      },
    };
  }

  root.padBoard = { create, LAYOUT_A_KINDS, layoutOf, figCap, foldFigH, besideOf };
})(window);
