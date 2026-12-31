// 편집 화면: 영역을 흐름 순서로 보이고, 확정 편집(Enter·blur)은 모두 Rust(doc_apply)로 보낸다.
// 문서·undo/redo 스택·op 저널은 Rust 가 쥐고, 여기는 화면 상태(current)만 가진다.
// 수식 영역(2단계): 포커스 없으면 정적 렌더, 포커스하면 MathLive 수식칸(mathfield.js 의 window.padMath), 수식으로 못 바꾸는 식·'원문 보기'는 선형 문법 글 입력칸.
// 정본은 어디서나 패드 글이다: 수식칸 확정은 LaTeX → 패드 글(doc_latex_to_text) → set_source op 하나. padMath 가 없으면 모든 수식 영역이 글 입력칸이다.
// 글 영역(3단계): ProseMirror 편집기(texteditor.js 의 window.padText)가 문서 JSON 을 쥐고, blur 때 Rust 판과 다르면 set_body op 하나로 확정한다(Enter 는 줄바꿈이라 확정이 아니다).
// padText 가 없거나 body 를 우리 스키마로 못 읽으면 편집기를 열지 않고 '그대로 보존' 표시라 저장 때 원문이 그대로 남는다.
// 셀렉터 영역(G3): 머리띠·입력 핀 칸·항목 표(selectorview.js 의 window.padSelView). 핀을 치면 150 ms 쉰 뒤(Enter·blur 는 바로) set_selector op 하나로 확정한다. 계산은 Rust·엔진 몫이다.
const padStyles = window.padStyles; // styles.js(모듈)가 먼저 올려 둔다. 없으면 스타일 없이 동작
const padDocOpts = window.padDocOpts; // docopts.js(모듈) — 문서 설정 대화상자. 없으면 그 단추만 꺼진다
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const appWindow = window.__TAURI__.window.getCurrentWindow();
// ErgoDesigner 탭 안(R0714, host.js): 창·트레이는 껍데기가 맡는다 — 이 화면은 창 제목 바꾸기·트레이로 숨기기·끝내기 귀를 만들지 않는다.
const hosted = window.padHost?.embedded === true;
// 열기·저장 대화상자는 Rust 가 연다(웹뷰에 dialog 권한이 없다): 고른 경로만 doc_open·doc_save_as·doc_print_pdf 가 받는다. 취소는 null.
const open = () => invoke("dialog_open_doc");
// 판이면 `board: true` — 확장자 없이 이름만 고르면 `.odboard` 를 덧붙이고 `.odpad` 는 고를 수 없다(경로 없는 판 Ctrl+S 가 `.odpad` 로 저장돼 다시 못 열던 결함, 결함 찾기 1회차 1).
const save = (board) => invoke("dialog_save_doc", board ? { board: true } : {});
// [단추 class, 아이콘 이름(index.html 스프라이트), 안내글]. 영역 머리줄 오른쪽에 작게 놓인다(app.css .tools).
const TOOLS = [
  ["up", "up", "위로 옮기기"],
  ["down", "down", "아래로 옮기기"],
  ["add", "plus", "뒤에 영역 넣기"],
  ["del", "trash", "영역 지우기"],
];
const RAW_TOOL = ["raw", "src", "원문 보기 전환"];
// 대입값 보이기(format 1.2): 수식 영역마다 켜고 끄는 누름 단추. 켜면 결과 앞에 변수 자리에 값을 넣은 줄이 뜬다. 참고처: Fluent 2(토글 단추).
const STEPS_TOOL = ["steps", "steps", "대입값 보이기 켜기·끄기"];
// 기호 키워드 숨김(S7, set_hide_keywords): 수식 영역마다 켜고 끄는 스위치 단추 — 화면 전용 접기, 저장·편집 값은 그대로. [AI 제안] 이름·자리(steps 옆)
const HIDEKW_TOOL = ["hidekw", "hidekw", "키워드 숨김 켜기·끄기"];
// 영역 결과 서식(W6-5 나머지, set_result_format region): 수식 영역 머리줄 단추 → 작은 대화상자(docopts.js regionDialog). [AI 제안] 이름·자리(키워드 숨김 뒤)
const FMT_TOOL = ["resfmt", "resfmt", "결과 서식…"];
// 값 고정(Capture Values, W4-8): 정의 영역의 현재 결과를 숫자 리터럴로 바꾸는 편집 하나 — 되돌리기가 고정 풀기. 수식 영역 머리줄 단추. [AI 제안] 이름·자리(숨김 키워드 뒤)
const CAPTURE_TOOL = ["capture", "capture", "값 고정 (결과를 숫자로 바꾸기, 되돌리기로 풀기)"];
// 표 영역 머리줄 단추(P6b·W7-8): 기본 단추 뒤에 xlsx·csv 내보내기. csv 는 xlsx 와 구별되게 문서 모양 그림이다. [AI 제안] 그림·자리
const XLSX_TOOL = ["xlsx", "save", "xlsx 로 내보내기"];
const CSV_TOOL = ["csv", "doc", "csv 로 내보내기"];
// 선정기 팩 결과 설명 보이기·숨기기(R0749): 셀렉터 영역 머리줄의 눈 단추. 설정 하나(padExplain, odyssey.pad.explain)를 바꾼다 — 영역·문서별이 아니다. 눈 모양은 누르면 일어날 일: 보이는 중 = 빗금 친 눈(숨기기), 숨은 중 = 눈(보이기) — hidekw 단추와 같은 뜻.
const EXPLAIN_TIP = { true: "선정기 팩 결과의 설명(AI 제안·가정·출처·계산 사유) 숨기기 — 인쇄·내보내기도 따릅니다", false: "선정기 팩 결과의 설명(AI 제안·가정·출처·계산 사유) 보이기 — 인쇄·내보내기도 따릅니다" };
const EXPLAIN_TOOL = ["explain", "hidekw", EXPLAIN_TIP[true]]; // 처음 그릴 때는 보임 — 곧바로 paintExplainRow 가 설정에 맞춘다
const explainOn = () => window.padExplain?.on() !== false;
const icon = (n) => `<svg class="i" aria-hidden="true"><use href="#i-${n}"/></svg>`;
const math = window.padMath;
const prose = window.padText;
const selView = window.padSelView; // 선정기 영역 그리기(selectorview.js, 인쇄 화면과 같이 쓴다)
const scene3d = window.padSelector3d; // 선정기 영역의 3D 도식(regions/selector3d.js). 없으면(시험용 가짜 DOM) 도식 단추가 없다
const kinds = window.padKinds; // 영역 종류 등록표(kinds.js). math·text·selector 는 이 파일 아래 '영역 종류 등록'에서, P2 종류는 web/regions/ 가 등록한다
const kindDef = (view) => kinds.get(kinds.kindOf(view));
// 창 틀(frame.js): 문서 탭 줄·탭 모음·명령 막대·테마. 있으면 여러 문서를 탭으로 열어 두고(떠나도 문서는 닫히지 않는다), 없으면(시험용 가짜 DOM) 문서 하나만 본다.
const frame = window.padFrame;
// 내 선정기 탭(mysel/mysel.js, W7-12 L5b): 문서가 아니라서 저장·닫기 물음이 없다. 보이는 동안 current 는 null 이다. 탭 id 는 하나뿐이다.
// (노드 편집기 프로젝트 탭 .mdproj 는 5단계에서 걷었다 — 열기는 Rust 가 안내로 거절한다.)
const MYSEL_ID = "mysel";
let myselOn = false;
let ms = null;
let windowClosing = false; // 트레이 끝내기 흐름이 도는 중(ask 가 숨은 창을 보이려고도 읽는다)
const $ = (id) => document.getElementById(id);
// 셀렉터 영역(5단계): 입력 핀 편집 뒤 이 시간 쉬면 set_selector 하나로 확정한다(design-plan 5절 [사용자 2026-11-04]).
const SEL_DEBOUNCE_MS = 150;
// 묶인 셀렉터 엔진의 도구 목록(selector_tools: id·title·status·inputs[key,kind,label,unit,value]). 시작 때 한 번 받는다. 엔진이 없으면 빈 목록 — 영역 넣기가 꺼진다.
let toolList = [];
const toolOf = (id) => toolList.find((t) => t.id === id) || null;
// 계산기 팩의 화면(R0768, calc_screens): {pack, version, id, title, tool, wants, src}. 이 도구들은 영역을 만들지 않고 공용 계산 창(calc/shell.js)을 연다.
let calcScreens = [], calcButtons = [];
const screenOf = (tool) => calcScreens.find((s) => s.tool === tool) || null;
/** 계산기 도구인가: 화면이 있거나, 입력 칸이 하나도 없다(화면이 없는 옛 계산기 팩). */
const isCalcTool = (id) => !!screenOf(id) || toolOf(id)?.inputs?.length === 0;
const mk = (tag, cls, text) => {
  const e = document.createElement(tag);
  e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
// current: { id, path, title, dirty, can_undo, can_redo, order: [영역 id], rows: Map(id → 행), board: 판 JSON(판 화면일 때만, 아니면 null) }
let current = null;
// 판 화면(보드 1단계 — board/board.js). 스위치 '판(시험)'이 켜져 있고 연 문서가 판(.odboard·보드 있음)이면 영역 행을 판 위 카드에 붙인다. 아래 '프로젝트 보드' 절에서 만든다.
let boardUI = null;
const fileIO = window.padFileIO?.create({ document, invoke, getDoc: () => current, land: landFiles, say });
// 글·라벨 스타일(W7-10 X4b): 문서의 meta.styles 원문(styleRaw)을 해석한 것. 문서를 그릴 때(show)·편집 응답(patch)에서 Rust 가 준 원문으로 맞춘다.
let styleRaw = "";
let styleModel = padStyles?.parse("");
padStyles?.apply(document, styleModel);
function useStyles(raw) {
  if (!padStyles || raw === styleRaw) return false;
  styleRaw = raw;
  styleModel = padStyles.parse(raw);
  padStyles.apply(document, styleModel);
  return true;
}
window.padStyleNames = () => styleModel.text.map((t) => t.name); // 글 편집기(texteditor.js)의 스타일 고르기가 읽는다
// 영역 줄에 스타일 이름을 건다: 개별 > 종류 > 기본(스타일 없으면 뗀다).
function stylize(row) {
  const pst = padStyles?.styleFor(styleModel, row.view) ?? null;
  if (pst === null) delete row.el.dataset.pst;
  else row.el.dataset.pst = pst;
}
let findUI = null, memoUI = null;
let hoverUI = null; // W6-4: 문서 상태와 분리된 이름 관계·숫자 미리 보기
// 단추·입력칸 → 그 행. 이벤트는 #regions 에서 한 번에 받는다(영역이 많아도 행마다 처리기를 달지 않는다).
const owner = new WeakMap();
const wbDocListeners = new Set(); // 작업대 판이 문서 응답마다 부르는 함수(workbench/parts_view.js)
const busy = new Map(); // 저장·PDF 중인 문서 id → 진행 중인 수
let xlsx = null; // 영역 넣기 메뉴 'xlsx 를 표로…'·표 머리줄 'xlsx 로 내보내기'(xlsxview.js, P6b)
let mcdx = null; // 영역 넣기 메뉴 .mcdx 가져오기(mcdxreport.js, W8-5 MC2)
let printing = false; // PDF 를 만드는 중(숨은 인쇄 창은 하나씩)
const retired = new Set(); // 저장이 끝나면 닫을 문서 id

// ---- 영역 종류 등록(kinds.js 등록표): 종류마다 머리줄 단추·본문 그리기·확정 op·이름·＋ 메뉴 항목 ----
// 새 종류는 web/regions/<종류>.js 가 같은 모양으로 register 한다(이 파일을 고치지 않는다). 등록표에 없는 종류는 makeRow 가 '지원 전' 상자로 보존한다.
kinds.register("math", {
  order: 10,
  label: "수식",
  menu: { id: "add", icon: "calc", label: "영역 추가", insert: () => ({}) },
  tools: () => [...TOOLS, ...(math ? [RAW_TOOL] : []), STEPS_TOOL, HIDEKW_TOOL, FMT_TOOL, CAPTURE_TOOL],
  draw(row) {
    if (math) {
      row.note = document.createElement("div");
      row.note.className = "note";
      row.note.hidden = true;
    }
    go(row, math && typeof row.view.latex === "string" ? "static" : "raw");
  },
  after(row) {
    row.stepsEl = document.createElement("div");
    row.stepsEl.className = "steps-line";
    row.stepsEl.hidden = true;
    row.el.append(row.stepsEl);
  },
  commit: (row, text, ack) => (row.mode === "raw" ? edit({ op: "set_source", region: row.view.id, source: text }, ack) : rust("doc_apply", () => setSourceOf(row, text), ack)),
});
kinds.register("text", {
  order: 20,
  label: "글",
  menu: { id: "add-text", icon: "text", label: "글 영역 더하기", insert: () => ({ kind: "text" }) },
  keepNote: "(글 영역 — 이 화면이 못 읽는 서식이라 그대로 보존)",
  draw(row) {
    if (canonOf(row) === null) return false;
    go(row, "text");
  },
  commit: (row, text, ack) => edit({ op: "set_body", region: row.view.id, body: text }, ack),
});
kinds.register("selector", {
  order: 30,
  label: "선정기",
  // 작업대 절이 없는 도구만 여기서 고른다(작업대 도구는 '부품 넣기', 카드·메커니즘북·물리역학은 '설계북 열기' — R0716 ②-C). 도구를 고르면 고른 영역 아래에 그 도구의 셀렉터 영역을 넣고 선택기는 처음 안내글로 돌린다(useTools 가 선택지를 채운다).
  menu: [
    { id: "pick-tool", kind: "select", icon: "sel", label: "선정기 영역 넣기…", title: "묶인 선정기 엔진의 계산 항목으로 선정기 영역 넣기", enabled: (c) => !!c && toolList.length > 0, insert: (toolId) => ({ kind: "selector", tool_id: toolId }) },
  ],
  name: (row) => {
    const tool = toolOf(selSpec(row).tool_id);
    const picked = selSpec(row).selection?.model;
    return tool ? `: ${tool.title}${tool.id === "mechbook" ? " · 선정" : ""}${typeof picked === "string" && picked ? ` · ${picked} · ${verdictOf(row)}` : ""}` : ""; // 탐색 트리 이름에 고른 형번·판정(R0716 ②-C)
  },
  tools: () => [...TOOLS, ...(window.padExplain ? [EXPLAIN_TOOL] : [])],
  draw: (row) => buildSel(row),
  commit: (row, text, ack) => edit({ op: "set_selector", region: row.view.id, inputs: JSON.parse(text).map(([pin, t]) => ({ pin, text: t })), selection: selSpec(row).selection }, ack),
});

// ＋ 메뉴(#add-pop)를 등록표에서 만든다: 항목 = role=menuitem 단추 또는 선택기(label 로 감싼 select). frame.js 가 메뉴를 묶기 전에(이 파일이 올라올 때) 만든다.
// 시험용 가짜 DOM 은 모든 id 에 요소를 주므로 있으면 그것을 쓴다(진짜 index.html 에는 항목이 없다).
const addMenu = kinds.menuItems();
// 새 계산서·옛 셀렉터 작업 가져오기는 각 파일이 먼저 이 메뉴에 붙었다 — 영역 종류 항목 뒤로 옮긴다.
// 영역을 넣을 자리(R0716 ②-B 사용자 결정 — 모든 넣기): 고른(마지막으로 누르거나 포커스한) 영역이 문서에 있으면 그 아래, 없으면 문서 맨 뒤.
const chosenId = () => (current?.chosen && current.order.includes(current.chosen) ? current.chosen : null);
// 판 화면은 자리 없이 보낸다 — edit 가 보이는 판 가운데 근처 새 카드로 넣는다(결함 찾기 1회차 4, 판에는 카드 밖 영역을 만들지 않는다).
const insertAt = () => (current?.board ? {} : chosenId() ? { below: chosenId() } : { after: current.order.at(-1) ?? null });
const lateItems = [...($("add-pop").children || [])];
$("add-pop").append(
  ...[["parts-open", "sel", "부품 넣기…", "Control+Alt+P"], ["book-open", "doc", "설계북 열기…", "Control+Alt+B"], ["books-open", "doc", "교재 열기…", "Control+Alt+J"]].map(([id, icon, label, keys]) => {
    const b = Object.assign(document.createElement("button"), { id, className: "mi" });
    b.setAttribute?.("role", "menuitem");
    if (keys) b.setAttribute?.("aria-keyshortcuts", keys);
    b.innerHTML = `<svg class="i" aria-hidden="true"><use href="#i-${icon}"/></svg>`;
    b.append(mk("span", "lb", label));
    return b;
  }),
  ...addMenu.map((m) => {
    const svg = `<svg class="i" aria-hidden="true"><use href="#i-${m.icon}"/></svg>`;
    const make = (tag) => Object.assign(document.createElement(tag), { id: m.id });
    if (m.kind === "select") {
      const sel = document.getElementById(m.id) || make("select");
      sel.title = m.title || m.label;
      sel.setAttribute?.("aria-label", m.label.replace(/…$/, ""));
      sel.onchange = () => {
        const v = sel.value;
        sel.value = "";
        if (v && current) edit({ op: "insert_region", ...m.insert(v), ...insertAt() });
      };
      const wrap = document.createElement("label");
      wrap.className = "mi pick";
      wrap.innerHTML = svg;
      wrap.append(sel);
      return wrap;
    }
    const b = document.getElementById(m.id) || make("button");
    b.className = "mi";
    b.setAttribute?.("role", "menuitem");
    if (!b.firstChild) {
      b.innerHTML = svg;
      b.append(mk("span", "lb", m.label));
    }
    b.onclick = () => {
      let ins;
      try { ins = m.insert(); } catch (e) { say(e.message, true); return; }
      edit({ op: "insert_region", ...ins, ...insertAt() });
    };
    return b;
  }),
  ...lateItems,
);

// 손 시험 측정 장치(docs/manual-test.md): 환경변수 ERGO_PAD_PERF=1 일 때만 perf.js 의 키 지연 측정을 켠다. 꺼져 있으면 perf 는 null 이라 아래 어디서도 하는 일이 없다.
let perf = null;
invoke("perf_enabled")
  .then((on) => {
    if (on !== true || !window.padPerf) return;
    perf = window.padPerf.start({
      document,
      show: (t) => {
        $("perf").hidden = false;
        $("perf").textContent = t;
      },
    });
    $("perf").onclick = () => perf.reset(); // 입력 위치를 바꿀 때 글줄을 눌러 표본을 비운다
  })
  .catch(() => {});

// 창을 숨기거나 보이면 Rust 에 알려 묶음 트레이(런처 메뉴)의 보임/숨김 표시를 맞춘다. 실패해도 창 동작과 무관하다(표시만 어긋남).
function traySync() {
  if (!hosted) invoke("tray_sync").catch(() => {});
}

// 트레이에서 끝내는 중 사용자에게 보일 것(질문·오류)이 생기면 숨은·최소화된 창을 먼저 보이고 앞으로 가져온다(Rust reveal_main — 끝내기 요청을 뒤집는 app-activate 는 보내지 않는다).
function revealForQuit() {
  if (windowClosing && !hosted) invoke("reveal_main").catch(() => {});
}

// 알림 한 곳(R0721): orca-ui 공용 토스트(notify.js). level 은 true=오류, false·생략=알림, "ok"·"warn"·"error"·"info" 면 그대로. 빈 글은 낼 것이 없다.
function say(text, level) {
  if (!text) return;
  revealForQuit();
  window.padNotify?.(text, { level: level === true ? "error" : level || "info" });
}

// 빈 화면 안내 카드(R0746 가6): 열린 계산서·프로젝트·내 선정기가 없을 때만. 시작 때 탭 복원·대기열이 끝나기 전(startDone 전)에는 깜빡이지 않게 안 보인다.
let startDone = false;
let emptyHold = false; // 탭을 닫고 이웃 탭으로 넘어가는 사이(결함 찾기 1회차 5번) — 카드가 한 번 번쩍이지 않게
const emptyStart = $("empty-start") && window.padEmptyStart?.create({ document, invoke: window.__ergo ? (cmd, args) => window.__ergo.invoke(cmd, args) : null, newBoard: () => $("new").click(), open: () => $("open").click(), book: () => wbOpenBook(), say }, $("empty-start"));

function paintHeader() {
  const c = current;
  emptyStart?.sync(startDone && !emptyHold && !c && !myselOn);
  const name = c ? c.path || "(저장 안 한 새 계산서)" : "";
  frame?.track(myselOn ? { id: MYSEL_ID, path: null, title: "내 선정기", dirty: false, kind: "mysel" } : c && { id: c.id, path: c.path, title: c.title, dirty: c.dirty });
  $("save").disabled = !c;
  $("close").disabled = !(c || myselOn);
  for (const m of addMenu) $(m.id).disabled = !(m.enabled ? m.enabled(c) : c) || !!c?.board; // 판은 라이브러리로 카드를 넣는다
  $("pdf").disabled = !c || printing;
  $("docopts-open").disabled = !c || !padDocOpts;
  // 용지 방향(문서마다 저장): 화면 편집 폭(app.css #regions[data-orient])과 띠 단추의 이름이 문서의 방향을 따른다.
  const landscape = !!c && c.page?.orientation === "landscape";
  $("page").disabled = !c || !!c.board;
  $("page").title = `용지 방향 바꾸기 — 지금 A4 ${landscape ? "가로" : "세로"}, 누르면 ${landscape ? "세로" : "가로"}`;
  $("page").setAttribute("aria-label", `용지 방향 바꾸기 (지금 ${landscape ? "가로" : "세로"})`);
  $("regions").dataset.orient = landscape ? "landscape" : "portrait";
  $("undo").disabled = !(c && c.can_undo);
  $("redo").disabled = !(c && c.can_redo);
  $("find-open").disabled = !c;
  if (!c && !$("find-bar").hidden) findUI?.close();
  const title = `${c?.dirty ? "● " : ""}${name ? `${name} — ` : ""}ErgoPad`;
  document.title = title;
  if (!hosted) appWindow.setTitle(title).catch(() => {}); // 창 제목은 겉모양일 뿐이라 실패해도 편집을 막지 않는다
  findUI?.refresh();
  if (c?.board) boardStatus();
}

const errorText = (own, r) => `${r.error}${r.origin && r.origin !== own ? ` (원인 영역 ${r.origin})` : ""}`;

function setResult(row, r) {
  // 창 밖에서는 최신 결과만 보관한다. 본문을 만들 때 한 번 그린다.
  if (row.materialized === false) { row.result = r; boardUI?.painted(row); return; }
  if (row.mode === "sel") {
    row.result = r;
    // 더 새로운 확정이 기다리는 중이면 그리지 않는다(최신 요청만 반영) — 그 응답이 오면 그린다.
    if (row.inflight <= 1) paintSel(row);
    return;
  }
  row.result = r;
  paintSteps(row);
  const text = !r ? "" : r.error ? errorText(row.view.id, r) : r.text;
  // 기호 평가가 식으로 남긴 결과(S6): LaTeX 가 있으면 수식으로 보이고(없거나 수식 화면이 없으면 글), 낭독기·안내는 글과 비고를 쓴다.
  const latex = !r || r.error ? "" : r.symbolic?.latex;
  if (latex && math) {
    const html = math.markup(latex);
    if (row.out.innerHTML !== html) row.out.innerHTML = html;
  } else if (row.out.textContent !== text || row.out.childElementCount) row.out.textContent = text; // 같은 글을 다시 넣으면 낭독기가 또 읽는다 — 바뀐 영역만 읽히게
  row.out.ariaLabel = latex ? text : null;
  // 옆 파일에서 온 검증 전(stale) 기호 결과는 흐리게 보이고 이유를 안내로 단다.
  const stale = !!(r && r.stale);
  row.out.className = (r && r.error ? "result error" : "result") + (stale ? " stale" : "");
  row.out.title = stale ? "검증 전 기호 결과입니다 — 옆 파일에서 가져왔고 이 PC 에서 다시 검증하기 전까지 흐리게 보입니다" : r?.symbolic?.note || "";
  kindDef(row.view)?.update?.(row); // P2 종류 화면이 새 결과(row.result)로 다시 그린다
  boardUI?.painted(row); // 판: 줄 밑 값 칩·오류 안내(보드 3단계)
}

// 계산 응답도 현재 화면 결과부터 갱신한다. 창 밖 결과는 본문 없이 데이터만 바꾼다.
function setResults(rows, results) {
  const front = [], rest = [];
  for (const [id, result] of Object.entries(results || {})) {
    const row = rows.get(id);
    if (!row) continue;
    if (row.materialized === false) { row.result = result; boardUI?.painted(row); } // 창 밖 행: 결과만 두고 판의 값 칩·안내는 맞춘다(보드 3단계)
    else (virtual?.visible(row) ? front : rest).push([row, result]);
  }
  for (const [row, result] of [...front, ...rest]) setResult(row, result);
}

// 대입값 줄과 누름 단추 상태. 줄은 켜져 있고 결과에 steps 가 있을 때만 보인다(오류·대입할 이름이 없는 식은 줄이 없다).
function paintSteps(row) {
  if (!row.stepsEl) return;
  const on = !!row.view.show_steps;
  for (const b of row.tools.children) {
    if (b.className === "steps") b.setAttribute("aria-pressed", String(on));
    else if (b.className === "hidekw") { b.setAttribute("role", "switch"); b.setAttribute("aria-checked", String(!!row.view.hide_keywords)); }
  }
  const text = on && row.result && !row.result.error && row.result.steps ? row.result.steps : "";
  if (row.stepsEl.textContent !== text) row.stepsEl.textContent = text;
  row.stepsEl.hidden = !text;
}

// 눈 단추 모양(R0749): 모든 셀렉터 영역의 `.explain` 단추를 지금 설정에 맞춘다. 설정이 바뀌면 그린 결과를 다시 그린다(그리는 단계만 다르고 영역·문서는 안 바뀐다).
function paintExplainRow(row) {
  const on = explainOn();
  for (const b of row.tools?.children ?? []) {
    if (b.className !== "explain") continue;
    b.setAttribute("role", "switch");
    b.setAttribute("aria-checked", String(on));
    b.innerHTML = icon(on ? "hidekw" : "explain"); // 누르면 일어날 일의 그림: 보이는 중이면 빗금 친 눈(숨기기), 숨은 중이면 눈(보이기) — 키워드 숨김 단추와 같은 뜻
    b.title = EXPLAIN_TIP[on]; // 상태 따라 달라지는 이름 — 낭독 이름(aria-label)도 같은 글이다
    b.setAttribute("aria-label", row.name ? `${row.name} ${b.title}` : b.title); // 영역 이름 앞붙임은 nameRows 와 같다
  }
}
window.padExplain?.listen(() => {
  for (const row of current?.rows.values() ?? []) {
    paintExplainRow(row);
    if (row.mode === "sel" && row.result && row.materialized !== false) paintSel(row);
  }
});

// 영역마다 역할·이름(화면 낭독기가 "수식 영역 3" 으로 읽는다). 번호는 문서 순서, 셀렉터는 도구 이름을 뒤에 붙인다.
// 순서가 바뀌거나 영역이 더해질 때, 도구 목록이 오거나 편집기를 바꿀 때마다 다시 맞춘다. 이름은 row.name 에 둔다.
function nameRows(doc) {
  if (!doc) return;
  doc.order.forEach((id, i) => {
    const row = doc.rows.get(id);
    if (!row) return;
    const def = kindDef(row.view);
    row.name = `${def?.label || "지원 전"} 영역 ${i + 1}${def?.name?.(row) || ""}`;
    row.el.dataset.regionId = id;
    row.el.setAttribute("role", "group");
    row.el.setAttribute("aria-label", row.name);
    if (row.materialized === false) return;
    for (const b of row.tools.children) b.setAttribute("aria-label", `${row.name} ${b.title}`);
    row.out.setAttribute("aria-label", `${row.name} 결과`);
    if (row.stepsEl) row.stepsEl.setAttribute("aria-label", `${row.name} 대입값`);
    labelEditor(row);
  });
  memoUI?.sync();
}
// 편집기(글 입력칸·수식칸·글 영역·정적 수식)에 영역 이름을 단다. 수식칸 안 키 동작은 건드리지 않고 바깥 요소에만 단다.
// 값이 같으면 쓰지 않는다: 글 편집기(ProseMirror 뿌리)에 같은 값을 다시 써도 속성 변경 기록이 남아 ProseMirror 가 DOM 변경으로 읽고
// 본문을 다시 그리며 제목 등에 있던 초점을 잃는다(nameRows 는 가상화 때마다 불린다).
const setAttr = (el, name, value) => { if (el.getAttribute?.(name) !== value) el.setAttribute(name, value); }; // ?. 는 getAttribute 없는 시험용 모형 때문
function labelEditor(row) {
  if (!row.name) return;
  if (row.input) row.input.setAttribute("aria-label", `${row.name} 원문`);
  if (row.field) row.field.setAttribute("aria-label", `${row.name} 수식 입력`);
  if (row.text) {
    setAttr(row.text, "role", "textbox");
    setAttr(row.text, "aria-multiline", "true");
    setAttr(row.text, "aria-label", row.name);
  }
  if (row.stat) {
    row.stat.setAttribute("role", "button");
    row.stat.setAttribute("aria-label", `${row.name} 고치기: ${row.view.label || row.shown || "빈 수식"}`);
  }
}

function fitRows(row) {
  row.input.rows = Math.max(1, row.input.value.split("\n").length);
}

// 수식 영역의 편집기는 셋 중 하나(row.mode): raw = 글 입력칸(row.input), static = 정적 렌더(편집기 없음), field = 수식칸(row.field).
// 글 영역은 text = ProseMirror 편집기(row.text), keep = 편집기 없음(그대로 보존).
// 편집기의 값(.value)이 사용자가 친 아직 확정 안 된 글이고(raw 는 패드 글, field 는 LaTeX, text 는 문서 JSON), same() 은 그 값이 Rust 판과 같을 때의 값이다.
// 셀렉터 영역(mode sel)의 편집기는 입력칸들을 묶은 가짜 편집기(row.selEd)다: 값은 비지 않은 칸의 [핀, 글] 쌍 JSON 하나.
const editor = (row) => (row.mode === "raw" ? row.input : row.mode === "field" ? row.field : row.mode === "text" ? row.text : row.mode === "sel" ? row.selEd : null);
// 포커스한 요소 el 이 이 행의 편집기(또는 셀렉터 입력칸)인가.
const inEditor = (row, el) => editor(row) === el || (row.mode === "sel" && row.pins.some((p) => p.input === el));
// 글 영역 Rust 판 body 의 정규 JSON(편집기 기준). 못 읽는 body 는 null. 같은 body 는 다시 읽지 않는다.
const canonOf = (row) => {
  if (row.canonFor !== row.view.body || row.canonJson === undefined) {
    row.canonFor = row.view.body;
    row.canonJson = prose ? prose.canon(row.view.body) : null;
  }
  return row.canonJson;
};
// field 의 base: 'Rust 판과 같다고 아는 칸 값' 하나 — 칸을 Rust 판으로 채운 직후 칸이 돌려준 값(MathLive 가 LaTeX 를 다듬어 줄 수 있다)이나
// Rust 가 받았다고 답한 확정의 칸 값. 모르면 null 이고 그때는 Rust 판 latex 와 직접 비교한다.
const same = (row) => (row.mode === "raw" ? row.view.source : row.mode === "text" ? canonOf(row) : row.mode === "sel" ? JSON.stringify(selPairs(row, (p) => selTextOf(row, p.pin), true)) : (row.base ?? row.view.latex));
const pending = (row) => {
  if (kindDef(row.view)?.pending?.(row)) return true;
  const ed = editor(row);
  return !!ed && ed.value !== same(row);
};

// 빨간 밑줄(수식칸)과 오류 글(칸 아래). 빈 글이면 지운다.
function mark(row, msg) {
  if (row.field) row.field.className = msg ? "bad" : "";
  if (row.note) {
    row.note.textContent = msg;
    row.note.hidden = !msg;
  }
}

function paintStatic(row) {
  row.shown = row.view.latex_shown ?? row.view.latex; // 키워드 숨김이면 접은 식(S7), 편집 중에는 view.latex 그대로
  row.stat.className = row.shown ? "mathview" : "mathview empty";
  if (row.shown) row.stat.innerHTML = math.markup(row.shown, row.mathDisplay);
  else row.stat.textContent = "(빈 수식 — 눌러서 입력)";
  labelEditor(row);
}

// 영역의 편집기를 mode 로 바꾼다. raw·field 는 Rust 판으로 새로 채운다.
function go(row, mode) {
  let el;
  if (mode === "raw") {
    if (!row.input) {
      row.input = document.createElement("textarea");
      row.input.className = "src";
      row.input.spellcheck = false;
      owner.set(row.input, row);
    }
    row.input.value = row.view.source;
    fitRows(row);
    el = row.input;
  } else if (mode === "text") {
    row.text = prose.field(canonOf(row));
    owner.set(row.text, row);
    el = row.text;
  } else if (mode === "static") {
    row.field = null;
    if (!row.stat) {
      row.stat = document.createElement("div");
      row.stat.tabIndex = 0; // Tab·클릭으로 포커스하면 수식칸이 된다
      owner.set(row.stat, row);
    }
    paintStatic(row);
    el = row.stat;
  } else {
    // 옛 칸이 떼이며 내는 focusout 이 그 글을 다시 확정하지 않게, 붙이기 전에 행이 옛 칸을 편집기로 보지 않게 한다(editor(row) 가 null).
    row.mode = "field";
    row.field = null;
    // MathLive 칸은 화면에 붙은 뒤에야 설정을 받으므로 붙이는 일을 넘긴다
    // X7b: 줄나눔·라벨은 화면 전용 상태(row.mathDisplay, 저장 안 함)라 정적 수식으로 돌아가도 이어 보인다. 복사는 앱의 변환 호출을 쓴다.
    row.mathDisplay ??= {};
    el = math.field((f) => row.body.replaceChildren(...(row.note ? [f, row.note] : [f])), { display: row.mathDisplay, getSource: (latex) => invoke("doc_latex_to_text", { latex }) });
    row.field = el;
    row.field.value = row.view.latex;
    owner.set(row.field, row);
  }
  row.mode = mode;
  if (mode !== "field") row.body.replaceChildren(...(row.note ? [el, row.note] : [el]));
  if (mode === "field") row.base = row.field.value; // 화면에 붙은 뒤 칸이 돌려주는 값(MathLive 가 다듬을 수 있다)
  if (row.note) mark(row, "");
  labelEditor(row);
  hoverUI?.attach(row);
}

// 쉬는 영역의 편집기를 고른다: 수식으로 보일 수 있고 원문 보기가 아니면 정적(포커스 없을 때), 아니면 글 입력칸.
// 사용자 글(미확정이거나 응답 대기 중)이 든 편집기는 바꾸지 않는다.
function arrange(row) {
  if (row.view.kind !== "math") return;
  const ed = editor(row);
  if (ed && (row.inflight || pending(row))) return;
  if (!math || typeof row.view.latex !== "string" || row.pinRaw) {
    if (row.mode !== "raw") go(row, "raw");
  } else if (row.mode === "static") {
    if (row.shown !== (row.view.latex_shown ?? row.view.latex)) paintStatic(row);
  } else if (document.activeElement !== ed) {
    go(row, "static");
  }
}

function openField(row) {
  go(row, "field");
  row.field.focus();
}

// ---- 셀렉터 영역(design-plan 5절) ----
// 화면: 머리띠(도구 이름·판정 칩·validity) / 입력 핀 칸들 / 항목 표 / 주의 목록. 입력 핀을 고치면 150 ms 쉰 뒤(Enter·blur 는 바로) set_selector 하나로 확정하고,
// 응답 전까지 영역을 흐리게 둔다. 칸이 비면 그 핀은 문서에서 빠져 엔진 기본값으로 계산된다(빈 글을 보내면 엔진이 거절한다).
const selSpec = (row) => row.view.selector || { tool_id: "", inputs: [], selection: null };
const selTextOf = (row, pin) => (selSpec(row).inputs.find((i) => i.pin === pin) || { text: "" }).text;
// 선택지가 있는 입력(tool.json options)은 글 칸 대신 고르는 칸(콤보박스)으로 그린다. 보이는 글은 한국어 라벨, 저장 글은 손으로 쓸 때와 같은 패드 식 글이다:
// 글 → 패드 글 리터럴(`"any"`), 수 → `3`(단위 핀은 `90 °`), 참거짓 → 비교식 `1 < 2`·`2 < 1`(패드 식에 참거짓 리터럴이 없어 `true` 는 이름으로 읽혀 undefined_name), null → 빈 글.
// 빈 글("")은 핀을 문서에서 빼 엔진 기본값을 쓰는 것이라 첫 항목이다. null 선택지는 기본값이 null 이면 그 첫 항목과 같고, 아니면 저장할 길이 없어(빈 글 = 기본값) 항목을 두지 않는다(손으로 쓸 때도 못 보냈다).
// 저장된 글이 선택지에 없으면(식·옛 값) 그 글 그대로 항목을 더해 잃지 않는다.
const choiceText = (v, unit) => (v === null ? "" : typeof v === "boolean" ? (v ? "1 < 2" : "2 < 1") : typeof v === "string" ? JSON.stringify(v) : unit ? `${v} ${unit}` : String(v));
function fillChoices(select, options, label, def, unit) {
  select.choices = new Set([""]);
  select.setAttribute?.("aria-label", label);
  const add = (value, text) => {
    const o = document.createElement("option");
    o.value = value;
    o.textContent = text;
    select.append(o);
    select.choices.add(value);
  };
  select.addChoice = add;
  const first = options.find((o) => o.value === def) ?? options[0];
  // 빈 글(= 기본값) 항목은 기본값 이름만 — '기본' 표지는 칸 밖 작은 글(.sel-def)이라 좁은 칸에서도 고른 값 글이 잘리지 않는다(감사 2612 지적 16).
  add("", (first && (first.label ?? String(first.value))) ?? "");
  for (const o of options) {
    const text = choiceText(o.value, unit);
    if (!select.choices.has(text)) add(text, o.label ?? String(o.value));
  }
}
function setPinText(input, text) {
  if (input.choices && !input.choices.has(text)) input.addChoice(text, text);
  input.value = text;
}

// 숫자 핀(p.numUnit 이 단위 글, 숫자 핀이 아니면 null)의 맨 숫자 글에 칸 단위를 붙인다("28000" → "28000 MPa"). 작업대 칸·터치 자판과 같은 함수(workbench/fields.js unitText)
// — 맨 숫자는 단위 있는 핀에서 pad-core selector.rs pin_json 이 거절한다. 식·변수·단위 글·개수·무차원 핀은 그대로.
const numText = (p, text) => (p.numUnit == null ? text : window.padWbFields.unitText({ helpers: { unitSuffix } }, text, p.numUnit));
// 초점 있는 칸에서 친 글에 단위를 붙인 것이 문서 글과 같으면 칸 글을 그대로 둔다 — 응답이 "28" 을 "28 MPa" 로 바꿔 커서 앞에서 글이 깨지지 않게(떠날 때 문서 글로 맞춘다).
const keepTyped = (p, docText) => document.activeElement === p.input && numText(p, p.input.value.trim()) === numText(p, docText.trim());
// 칸 순서대로 [핀, 앞뒤 공백을 자른 글] 쌍. 글이 비면(공백뿐 포함) 뺀다. 계약 밖이라 보낼 수 없는 칸(bad)도 뺀다.
// 숫자 핀의 맨 숫자는 칸 단위를 붙인다(numText) — 문서에 맨 숫자로 저장된 칸도 다른 칸을 고쳐 확정할 때 단위가 붙는다. 문서 글 쪽(same, ofDoc)에도 같이 적용해 열기만 해서는 바뀐 것이 없다. 사용자가 다시 친 칸(edited)은 문서 글 그대로와 견줘, 같은 수를 다시 쳐도 단위가 붙어 나간다.
const selPairs = (row, text, ofDoc = false) => row.pins.filter((p) => !p.bad).map((p) => [p.pin, ofDoc && p.edited ? text(p).trim() : numText(p, text(p).trim())]).filter(([, t]) => t !== "");
// 칸으로 보일 핀: 도구 명세 순서, 거기 없는 문서 핀은 뒤에.
// 장(章)이 나뉜 도구(물리역학 책)는 영역이 고른 장(핀 chapter, 없으면 도구 기본)의 칸만 보인다 — 다른 장의 칸까지 백여 개를 늘어놓지 않는다.
function selPins(row) {
  const spec = selSpec(row);
  const tool = toolOf(spec.tool_id);
  let chapter = null;
  if (tool && tool.inputs.some((i) => Array.isArray(i.chapters) && i.chapters.length)) {
    const pinned = spec.inputs.find((i) => i.pin === "chapter");
    let text = pinned ? pinned.text.trim() : "";
    try { text = String(JSON.parse(text)); } catch { /* 따옴표 없는 글은 그대로 */ }
    chapter = text || String((tool.inputs.find((i) => i.key === "chapter") || {}).value ?? "") || null;
    // 편람 도구(구매품북 R0737 1b)는 장이 아니라 지금 카드가 기준이다: 카드 칸 글, 없으면 응답의 카드 id. 카드를 모르면 칸이 딸린 입력(계산 칸)은 숨긴다("" 는 어느 장에도 안 든다).
    if (chapter === null && tool.inputs.some((i) => i.key === "card")) {
      const cp = spec.inputs.find((i) => i.pin === "card");
      let ct = cp ? cp.text.trim() : "";
      try { ct = String(JSON.parse(ct)); } catch { /* 따옴표 없는 글은 그대로 */ }
      chapter = ct || String(row.result?.selector?.report?.card?.id ?? "");
    }
  }
  const keys = tool ? (window.padWbState ? window.padWbState.chapterInputs(tool.inputs, chapter) : tool.inputs).map((i) => i.key) : [];
  for (const { pin } of spec.inputs) if (!keys.includes(pin)) keys.push(pin);
  return keys;
}

// 칸 안내글(문서 영역·판 카드·작업대 칸이 같이 쓴다 — 작업대는 wbCtx helpers.placeholder): 명세의 `placeholder` 가 있으면 그것,
// 없으면 엔진 기본값("기본 100 kg", 고르기·글 입력은 따옴표 글 그대로), 기본값이 없으면 명세의 빈 칸 뜻(`empty_text`, 예 '자동(표 5 구간 상한)') — 명세에 없는 일반 문구는 지어내지 않는다.
// 범위는 위·아래가 다 있을 때만 '1~1.5' 꼴로 덧붙인다(한쪽만 있으면 툴팁 몫 — 거의 모든 칸이 '0 이상'이라 안내글을 덮지 않게). 감사 2612 지적 10.
const isNum = (v) => typeof v === "number" && Number.isFinite(v);
const unitTail = (spec) => (spec.unit ? ` ${spec.unit}` : "");
function selPlaceholder(spec) {
  if (!spec) return "";
  if (typeof spec.placeholder === "string" && spec.placeholder.trim()) return spec.placeholder;
  const base = spec.value === null || spec.value === undefined
    ? (typeof spec.empty_text === "string" ? spec.empty_text : "")
    : `기본 ${spec.kind === "number" ? `${spec.value}${unitTail(spec)}` : JSON.stringify(spec.value)}`;
  const range = isNum(spec.min) && isNum(spec.max) ? `${spec.min}~${spec.max}${unitTail(spec)}` : "";
  return [base, range].filter(Boolean).join(" · ");
}
// 칸 툴팁(감사 2612 지적 15): 원시 키 대신 이름표, 그 아래 설명(`desc`)·범위·빈 칸 뜻. 명세가 없는 칸(계약 밖 문서 핀)은 키 그대로.
function selTip(spec, pin) {
  if (!spec) return pin;
  const lines = [spec.label || pin];
  if (typeof spec.desc === "string" && spec.desc.trim()) lines.push(spec.desc);
  if (isNum(spec.min) && isNum(spec.max)) lines.push(`범위 ${spec.min}~${spec.max}${unitTail(spec)}`);
  else if (isNum(spec.min)) lines.push(`${spec.min}${unitTail(spec)} 이상`);
  else if (isNum(spec.max)) lines.push(`${spec.max}${unitTail(spec)} 이하`);
  // 빈 칸 뜻: 명세가 칸 안 글(placeholder)을 따로 주면 그 글이 같은 뜻을 이미 말하므로 툴팁에 또 적지 않는다(실린더 도구는 둘 다 지닌다 — 한 가지만 보이게).
  const ownText = typeof spec.placeholder === "string" && spec.placeholder.trim();
  if ((spec.value === null || spec.value === undefined) && typeof spec.empty_text === "string" && spec.empty_text.trim() && !ownText) lines.push(`비우면 ${spec.empty_text}`);
  return lines.join("\n");
}

// 자판 숫자 뒤에 붙일 패드 단위 글(도구 단위 글 → 패드 철자). 개수(개·회·링크·T·-)는 무차원이라 없음, 분당 횟수는 "/min"(pin_json 이 회수로 셈).
// shortcut: crates/pad-core/src/selector.rs 의 tool_unit·per_minute 별칭 표와 두 벌이다 — 그쪽 별칭이 바뀌면 같이 고친다.
function unitSuffix(unit) {
  const u = (unit || "").trim();
  if (["", "개", "회", "링크", "T", "-"].includes(u)) return "";
  if (["min⁻¹", "r/min", "RPM", "rpm", "회/min"].includes(u)) return "/min";
  const pad = { mNm: "mN*m", sec: "s", 시간: "h" }[u] ?? u.replace(/⁻¹/g, "^-1").replace(/²/g, "^2").replace(/³/g, "^3").replace(/·/g, "*").replace(/℃/g, "°C");
  return ` ${pad}`;
}

// 숫자 핀을 손가락·펜으로 누르면 숫자 자판(numpad.js, 선정기 md-number 와 같은 동작). 마우스·키보드는 칸에 바로 친다(식·단위 글도 그대로 가능).
// 확정한 글은 칸에 넣고 input 이벤트로 순번·예약을 태운 뒤 바로 확정한다(Enter 와 같은 길). 자판 값은 숫자만이라 핀 단위를 붙여 넣는다("35.5" → "35.5 N" —
// 맨 숫자는 단위 있는 핀에서 unit_mismatch 로 거절된다). 다른 단위·식 글은 마우스·키보드로.
function wireNumpad(row, pin, input, spec) {
  let touch = false;
  input.addEventListener("pointerdown", (e) => { touch = e.pointerType === "touch" || e.pointerType === "pen"; });
  input.addEventListener("click", () => {
    if (!touch || !window.padNumpad) return;
    touch = false;
    input.blur();
    const suffix = unitSuffix(spec.unit);
    const shown = input.value.trim();
    const body = suffix && shown.endsWith(suffix.trim()) ? shown.slice(0, -suffix.trim().length).trim() : shown;
    const text = /^-?\d*\.?\d*$/.test(body) ? body : "";
    const doc = current;
    window.padNumpad.open(document, {
      field: input,
      alive: () => current === doc && doc.rows.get(row.view.id) === row && row.pins.some((p) => p.input === input),
      label: spec.label || pin,
      unit: spec.unit || "",
      text,
      onCommit: (t) => {
        input.value = t + suffix;
        input.dispatchEvent(new Event("input", { bubbles: true }));
        commit(row);
      },
    });
  });
}

// 입력칸을 맞춘다. 핀 이름 순서와 도구 명세가 그대로면 칸을 다시 만들지 않는다(포커스 유지).
// 칸마다 edited = 사용자가 input 이벤트로 바꿨고 그 글을 실은 확정의 응답이 아직 반영되지 않은 상태 — 글 비교로 추측하지 않는다(끄는 곳은 applyView·commit).
// edited 칸은 어떤 응답에도 글을 두고(다음 확정에 싣는다) 꺼진 칸만 Rust 판 글로 맞춘다.
// Rust 판 핀 목록에서 빠졌어도 edited 칸은 남긴다. 도구 입력 계약 밖 키면 bad: 오류 표지를 달고 보내지 않는다.
function renderSelInputs(row) {
  const tool = toolOf(selSpec(row).tool_id);
  const keys = selPins(row);
  const pins = [...keys, ...row.pins.filter((p) => p.edited && !keys.includes(p.pin)).map((p) => p.pin)];
  const key = pins.join("\n");
  if (row.pinKey !== key || row.pinTool !== tool) {
    const old = new Map(row.pins.map((p) => [p.pin, p])); // 다시 만들 때 아직 확정 안 된 글을 잃지 않는다
    row.pinKey = key;
    row.pinTool = tool;
    row.pins = pins.map((pin) => {
      const spec = tool && tool.inputs.find((i) => i.key === pin);
      const choices = spec && Array.isArray(spec.options) && spec.options.length ? spec.options : null;
      const input = document.createElement(choices ? "select" : "input");
      input.className = "sel-in";
      const tip = selTip(spec, pin);
      input.title = tip;
      if (choices) fillChoices(input, choices, spec.label || pin, spec.value, spec.unit);
      else {
        input.spellcheck = false;
        input.placeholder = selPlaceholder(spec);
      }
      const phText = choices ? "" : input.placeholder;
      if (spec && spec.kind === "number") wireNumpad(row, pin, input, spec);
      const prev = old.get(pin);
      owner.set(input, row);
      // 숫자 칸은 값·안내글("2000 N"·"기본 100 mm")에 단위가 이미 붙으므로 옆 단위 글을 비운다(R0737 polish) — 단위가 없는 칸·고르기 칸은 그대로.
      // 안내글에 단위가 없으면(기본값·빈 칸 뜻·범위가 없는 칸 — 반복 칸 표에 흔하다) 빈 칸에서 단위를 알 길이 없으므로 옆 단위 글을 둔다(R0752).
      const unitInside = !choices && !!spec && spec.kind === "number" && !!unitSuffix(spec.unit) && phText.includes(spec.unit);
      const unit = mk("span", "sel-unit", spec && spec.unit && !unitInside ? spec.unit : "");
      const labelText = spec && spec.label ? spec.label : pin;
      const labelEl = mk("span", "sel-label", labelText);
      labelEl.title = tip; // 줄바꿈으로도 못 읽는 긴 이름은 툴팁으로 다 읽힌다
      const err = mk("span", "sel-err"); // 이 칸 때문에 계산이 거절됐을 때 칸 아래 짧은 글(markPinErrors)
      err.hidden = true;
      // 고르기 칸에서 기본값(빈 글)을 고른 동안만 보이는 칸 밖 '기본' 표지(감사 2612 지적 16 — 항목 글에서 접두를 뺐다)
      const def = choices ? mk("span", "sel-def", "기본") : null;
      const label = mk("label", choices ? "sel-field has-def" : "sel-field");
      label.append(...[labelEl, input, unit, def, err].filter(Boolean));
      const edited = !!prev && prev.edited;
      setPinText(input, edited ? prev.input.value : selTextOf(row, pin));
      // 반복 칸 표(명세 `table`: {id, title, row, col}) — 계산 칸(chapters)은 표로 묶지 않는다
      const table = spec && spec.table && !(Array.isArray(spec.chapters) && spec.chapters.length) ? spec.table : null;
      return { pin, input, label, unit, def, err, tip, table, cell: null, unitText: unit.textContent, numUnit: spec && spec.kind === "number" ? spec.unit || "" : null, ver: prev ? prev.ver : 0, edited, bad: false, off: false, errText: "" };
    });
    // 계산 칸(도구 입력에 `chapters` 가 딸린 것 = 이 카드들에만 있는 칸)은 접히는 조건 칸이 아니라 카드 위 '하중·상황' 묶음에 둔다.
    const calcOf = (p) => { const sp = tool && tool.inputs.find((i) => i.key === p.pin); return !!sp && Array.isArray(sp.chapters) && sp.chapters.length > 0; };
    row.calcPins = row.pins.filter(calcOf);
    row.selTables = selTables(row.pins.filter((p) => !calcOf(p)));
    // 칸 차례: 표는 첫 칸 자리에 표 하나로 놓고, 표 안은 줄 우선(Enter 다음 칸 차례 = 보이는 차례).
    const nodes = [];
    row.pinOrder = [];
    for (const p of row.pins) {
      if (calcOf(p)) continue;
      const t = p.table && row.selTables.get(p.table.id);
      if (!t) {
        nodes.push(p.label);
        row.pinOrder.push(p);
      } else if (!nodes.includes(t.box)) {
        nodes.push(t.box);
        row.pinOrder.push(...t.order);
      }
    }
    row.pinOrder.push(...row.calcPins);
    row.selForm.replaceChildren(...nodes);
    row.selCalc.replaceChildren(...(row.calcPins.length ? [mk("div", "sel-calc-h", "하중·상황"), ...row.calcPins.map((p) => p.label)] : []));
  }
  for (const p of row.pins) {
    if (!p.edited && !keepTyped(p, selTextOf(row, p.pin))) setPinText(p.input, selTextOf(row, p.pin));
    p.bad = !!tool && !keys.includes(p.pin);
    p.input.title = p.bad ? `${p.pin}: 이 계산 항목의 입력이 아니라 보낼 수 없음` : p.tip;
    p.unit.textContent = p.bad ? "보낼 수 없음(계산 항목 입력 아님)" : p.unitText;
  }
  markPinErrors(row);
  layoutSel(row);
}

// 반복 칸 표(감사 2612 지적 2): 명세 `table` 이 같은 id 인 칸들을 행(row 이름)×열(col 이름) 격자 하나로 묶는다 — 작업대 칸과 같은 함수(workbench/fields.js grids, R0752 2차).
// 칸은 표 안에서도 같은 입력 요소(p.input)라 확정·되돌리기·숫자 자판 길이 같다. 이름표는 열·행 머리로 대신하고, 칸의 aria-label 에 원래 이름을 둔다.
// 돌려주는 것: id → {box, order(줄 우선 칸 차례), rows, cols, err, sync}. 칸이 둘 미만인 표는 묶지 않는다(한 줄 칸 그대로).
const selTables = (pins) => window.padWbFields.grids(document, pins, {
  table: (p) => p.table,
  input: (p) => p.input,
  name: (p) => p.label.children[0].textContent,
  extra: (p) => [p.unit.textContent ? p.unit : null, p.def].filter(Boolean),
});

// 칸 보이기(감사 2612 지적 1): 도구 명세 show_when 을 작업대와 같은 판정(workbench/state.js inputVisible, 읽기만)으로 따른다.
// 고르는 작업대 도구는 작업대가 칸을 보이는 묶음의 키만(state.js docInputKeys — 계열처럼 형번이 맞추는 입력은 숨김, R0752 2차).
// 숨긴 칸도 row.pins 에 남아 글은 그대로 보낸다(selPairs) — 기준 칸을 되돌리면 적어 둔 값이 다시 보인다. 계약 밖 칸(bad)은 고칠 수 있게 늘 보인다.
// card 칸은 카드 목록이 대신할 때 숨는다(편람 도구). 고르기 칸의 '기본' 표지는 기본값(빈 글)을 고른 동안만. 표는 보이는 칸이 없는 줄·열·표 자체를 숨긴다.
function syncPins(row, card = cardResult(row.result)) {
  const tool = row.pinTool, S = window.padWbState;
  const now = row.pins.map((p) => ({ pin: p.pin, text: p.input.value }));
  const keep = S && tool ? S.docInputKeys(S.specOf(tool), selSpec(row).workbench) : null;
  for (const p of row.pins) {
    const spec = tool && tool.inputs.find((i) => i.key === p.pin);
    p.off = !p.bad && !!spec && !!S && ((!!keep && !keep.has(p.pin)) || !S.inputVisible(tool, now, spec, choiceText));
    p.label.hidden = (!!card && p.pin === "card" && !p.bad) || p.off;
    if (p.def) p.def.hidden = p.input.value !== "";
  }
  for (const t of row.selTables?.values() ?? []) t.sync((p) => p.off);
}

// 오류 글을 사람 말로(감사 2612 지적 5): "입력 <키>: …" 머리의 키와 글 속 내부 이름을 도구의 한글 이름표로 바꾼다 — 엔진·팩 글 자체는 그쪽 몫이고 패드는 이름만 바꾼다.
// 예시('— 예: 20 kg')는 바꾸지 않는다(단위 글이 이름표 키와 겹쳐도). 돌려주는 것: {pin: 이 영역의 그 칸(못 찾으면 null), text: 머리띠·실패 줄 글, short: 칸 아래 글}.
const PIN_HEAD = /^입력 ([A-Za-z_][A-Za-z0-9_]*):\s*/;
function selErrorInfo(row, raw) {
  const text = String(raw || "");
  if (!text) return null;
  const labels = selView.labelsOf(row.pinTool);
  const m = PIN_HEAD.exec(text);
  const rest = m ? text.slice(m[0].length) : text;
  const cut = rest.search(/[—(]\s*예: /);
  const body = cut < 0 ? selView.kor(rest, labels) : selView.kor(rest.slice(0, cut), labels) + rest.slice(cut);
  const key = m ? m[1] : (rest.match(/[A-Za-z_][A-Za-z0-9_]*/g) || []).find((w) => row.pins.some((p) => p.pin === w && !p.off));
  const pin = (key && row.pins.find((p) => p.pin === key)) || null;
  return { pin, text: m ? `${labels[m[1]] || m[1]}: ${body}` : body, short: body };
}
// 이 영역 자기 오류(편집 거절 row.selError, 아니면 자기가 원인인 결과 오류)를 칸에 단다: 칸 테두리(.bad)·aria-invalid·칸 아래 짧은 글(표 안 칸은 표 아래 한 줄).
const ownError = (row) => row.selError || (row.result && row.result.error && (!row.result.origin || row.result.origin === row.view.id) ? row.result.error : "");
function markPinErrors(row) {
  const info = selErrorInfo(row, ownError(row));
  for (const t of row.selTables?.values() ?? []) {
    const p = info && info.pin && t.order.includes(info.pin) ? info.pin : null;
    t.err.textContent = p ? `${p.input.getAttribute("aria-label") || p.pin}: ${info.short}` : "";
    t.err.hidden = !p;
  }
  for (const p of row.pins) {
    const on = !!info && info.pin === p;
    p.errText = on ? info.short : "";
    p.input.className = p.bad || on ? "sel-in bad" : "sel-in";
    if (on) p.input.setAttribute("aria-invalid", "true");
    else p.input.removeAttribute("aria-invalid");
    p.err.textContent = on && !p.cell ? info.short : "";
    p.err.hidden = !(on && !p.cell);
  }
}

// 영역 배치(R-sel-layout): 편람 카드 응답(report.card 가 객체)이면 머리줄(찾기·조건)과 목록|카드 두 칸, 아니면 입력|결과 두 칸. 폭에 따른 한 칸 쌓기는 CSS 컨테이너 쿼리 몫.
// card 칸은 목록이 있을 때 그것이 대신해 숨기지만 칸은 남는다(pickCard 가 쓴다). 조건 칸들은 '조건 N' 단추로 접고 펼친다 — N 은 고른 값이 '전체'가 아닌 조건 수.
const cardResult = (r) => { const c = r && r.selector && r.selector.report && r.selector.report.card; return !!c && typeof c === "object" && !Array.isArray(c); };
const condOn = (p) => {
  const o = Array.from(p.input.children || []).find((c) => c.value === p.input.value);
  const label = o ? o.textContent : p.input.value;
  return label !== "" && !/^(기본 — )?전체$/.test(label);
};
function layoutSel(row) {
  if (!row.selWrap) return;
  const card = cardResult(row.result);
  // 응답에 카드가 없어도(첫 응답 전·오류·엔진 없음) 입력에 card 칸이 있는 도구는 편람 도구다 — 배치가 응답에 따라 튀지 않게 한다.
  const book = card || row.pins.some((p) => p.pin === "card");
  // 카드 목록이 없으면(첫 응답 전·오류·엔진 없음) card 칸이 유일한 조작이라 조건을 펼쳐 바로 보이고 쓸모없는 '카드 찾기'는 숨긴다.
  const open = book && (!!row.condOpen || !card);
  row.selWrap.className = book ? "sel-wrap is-card" : "sel-wrap"; // 작업대 도구(고르기·계산·조회)도 선정기처럼 도식 → 입력칸 → 결과(증빙 줄은 결과 칸 맨 위) — R0752 2차
  row.selBar.hidden = !book;
  // 근거 없는 카드(응답 항목 bk_none)는 계산하지 않으므로 '근거 없음' 한 줄만 보이고 하중·상황 입력 칸은 숨긴다(R0737 polish).
  const noBasis = !!row.result?.selector?.report?.items?.some?.((i) => i && i.key === "bk_none");
  row.selCalc.hidden = wbOn(row) || noBasis || !(row.calcPins && row.calcPins.length);
  row.selFind.hidden = !card;
  row.selForm.hidden = book && !open;
  syncSide(row);
  syncPins(row, card);
  let n = 0;
  for (const p of row.pins) if (book && (p.pin !== "card" || !card) && !p.bad && condOn(p)) n += 1;
  row.selCondBtn.textContent = `조건 ${n} ${open ? "▴" : "▾"}`;
  row.selCondBtn.setAttribute("aria-expanded", String(open));
}

// 이 확정이 실은 칸들의 글 순번: 응답이 왔을 때 칸이 그 뒤 다시 바뀌지 않았는지 가린다.
const selVers = (row) => new Map(row.pins.map((p) => [p.pin, p.ver]));

// 영역을 흐리게: 확정 안 된 글을 기다리는 타이머가 돌거나 확정 응답을 기다리는 동안(pending), 마지막 확정이 실패해 결과가 입력과 어긋난 동안(failed, 오류 글을 영역에 보인다).
function dim(row) {
  if (row.mode !== "sel") return;
  // 영역 위에 다른 모듈이 붙인 표지는 그대로 두고 셀렉터 자기 클래스만 바꾼다.
  const foreign = row.el.className.split(" ").filter((c) => c && !["region", "sel", "pending", "failed"].includes(c));
  row.el.className = [`region sel${row.timer || row.inflight ? " pending" : ""}${row.selError ? " failed" : ""}`, ...foreign].join(" ");
  const fail = row.selError ? selErrorInfo(row, row.selError).text : ""; // 내부 키는 이름표로(감사 2612 지적 5)
  if (row.selFail.textContent !== fail) row.selFail.textContent = fail; // role=alert 라 같은 글을 다시 쓰면 또 읽힌다
  row.selFail.hidden = !row.selError;
  markPinErrors(row);
}

// 편람 카드 고르기: 입력 `card` 칸을 그 카드 id 로 바꾸고 바로 확정한다 — 칸을 직접 고를 때와 같은 길(set_selector op 하나, 되돌리기 한 번).
function pickCard(row, id) {
  const p = row.pins.find((x) => x.pin === "card" && !x.bad);
  if (!p) return;
  setPinText(p.input, JSON.stringify(id));
  p.input.dispatchEvent(new Event("input", { bubbles: true }));
  row.hbNavOpen = false; // 좁은 폭에서는 고르면 목록을 접고
  row.hbJump = row.result?.selector?.report?.card?.id === id ? null : id; // 새 카드 응답이 다 반영된 뒤 카드 자리로 굴러간다(settleJump, 같은 카드를 다시 고르면 없음)
  commit(row);
}

// 좁은 폭(한 칸으로 쌓임)에서 카드를 고른 뒤: 카드 머리로 굴러가고 초점을 옮긴다. 두 칸 배치에서는 카드가 이미 옆에 보여 아무것도 안 한다.
// 응답 반영(patch)과 영역 자리 맞추기(arrange)가 끝난 뒤에 해야 한다 — 영역 요소가 옮겨지면 초점이 풀린다.
function settleJump(row) {
  if (!row.hbJump || row.hbJump !== row.result?.selector?.report?.card?.id || !row.selRes) return;
  row.hbJump = null;
  const two = row.selRes.querySelector(".hb-two");
  const card = row.selRes.querySelector(".hb-card");
  if (!card || !two || typeof getComputedStyle !== "function") return;
  if (getComputedStyle(two).gridTemplateColumns.trim().split(/\s+/).length > 1) return;
  const title = card.querySelector(".hb-title");
  if (title) title.focus({ preventScroll: true });
  card.scrollIntoView({ block: "start" });
}

// 쓴 줄·선정 이유(R0685 3차): 화면이 쥐는 것은 아직 Rust 가 답하지 않은 값뿐이다 — row.evUsed(마지막으로 보낸 쓴 줄 목록, 답이 오면 비움)·row.evReason(보낸 선정 이유)·row.evDraft(치는 중인 글).
// 그 값이 없으면 영역 뷰(spec.used·spec.reason)를 그대로 보인다. 연달아 눌러도 앞서 보낸 목록 위에 쌓이게 하려는 것이다(답을 기다리는 동안 뷰는 옛 목록).
function sendEvidence(row, key, patchOp, value) {
  row[key] = value;
  const mine = value;
  edit({ op: "set_selector_evidence", region: row.view.id, ...patchOp }).then((ok) => {
    if (row[key] !== mine) return; // 더 새 값이 뒤따라 갔다 — 그 값의 답이 정리한다
    row[key] = null;
    if (!ok && row.materialized !== false) paintSel(row); // 못 보냈다(1000줄 초과 등) — 화면을 저장된 값으로 되돌린다
  });
}
function evidenceOpts(row, spec) {
  return {
    used: row.evUsed ?? spec.used ?? [],
    reason: row.evReason ?? spec.reason ?? "",
    draft: row.evDraft ?? null,
    onUsed: (next) => { sendEvidence(row, "evUsed", { used: next }, next); paintSel(row); },
    onReason: (text) => { row.evDraft = null; sendEvidence(row, "evReason", { reason: text }, text); },
    onDraft: (text) => { row.evDraft = text; },
  };
}
const evidenceSig = (view) => JSON.stringify([view?.selector?.used ?? [], view?.selector?.reason ?? ""]);
function evidenceFocus(row, act) {
  if (!act || !row.selRes || !row.selRes.contains || !row.selRes.contains(act)) return null;
  if (act.dataset && act.dataset.mark) return { mark: act.dataset.mark };
  if (act.classList && act.classList.contains("hb-reason-in")) return { reason: true, from: act.selectionStart, to: act.selectionEnd };
  return null;
}
function restoreEvidenceFocus(row, f) {
  if (!f) return;
  const at = f.mark ? Array.from(row.selRes.querySelectorAll("[data-mark]")).find((x) => x.dataset.mark === f.mark) : row.selRes.querySelector(".hb-reason-in");
  if (!at) return;
  at.focus({ preventScroll: true });
  if (f.reason && at.setSelectionRange && f.from != null) at.setSelectionRange(f.from, f.to);
}

// 처음 그릴 때(옛 목록이 없을 때) 지금 카드 단추가 목록 보이는 범위 밖이면 목록을 굴려 가운데 오게 한다. 목록이 아직 화면에 안 붙어 크기를 못 재면 건너뛴다.
function revealCurrent(nav, cur) {
  if (!cur || cur.hidden || !cur.getBoundingClientRect || !nav.getBoundingClientRect) return;
  const b = cur.getBoundingClientRect(), n = nav.getBoundingClientRect();
  if (b.top >= n.top && b.bottom <= n.bottom) return;
  nav.scrollTop += b.top - n.top - (n.height - b.height) / 2;
}

function paintSel(row) {
  const r = row.result;
  row.painted = r;
  const spec = selSpec(row);
  const own = !!(r && r.error) && (!r.origin || r.origin === row.view.id);
  const shown = r && r.error ? { ...r, error: errorText(row.view.id, own ? { ...r, error: selErrorInfo(row, r.error).text } : r) } : r; // 자기 오류의 내부 키는 이름표로(다른 영역 원인 글은 그 도구 이름표라 그대로)
  // 마지막 정상 결과(감사 2612 지적 5): 같은 도구의 계산이 오류로 바뀌면 직전 정상 결과를 흐리게 남긴다 — 오류를 고치는 동안 값을 잃지 않게. 카드·작업대 응답은 남기지 않는다(고르기·조건이 걸려 있다).
  if (r && !r.error && r.selector && !cardResult(r)) row.goodResult = { tool: spec.tool_id, r };
  else if (!r || !r.error || row.goodResult?.tool !== spec.tool_id) row.goodResult = null;
  const kept = r && r.error && row.goodResult && !wbPick(row) ? row.goodResult.r : null;
  // 카드 고르기 목록은 다시 그리면 새 요소가 되므로, 옛 목록의 스크롤 위치와 포커스한 카드 단추를 새 목록에 되살린다.
  const oldPick = row.cardPickEl, act = document.activeElement;
  const evFocus = evidenceFocus(row, act); // 쓴 줄 체크 상자·선정 이유 칸을 누르거나 치던 중이면 다시 그린 뒤 초점을 돌려준다
  const keep = oldPick && { top: oldPick.scrollTop, card: act && oldPick.contains && oldPick.contains(act) ? act.dataset.card : null };
  let drawn = null;
  const tool = toolOf(spec.tool_id);
  const parts = selView.drawResult(document, kept || r, {
    math: window.padMath,
    tablesOpen: row.hbTables, onTable: (key, open) => row.hbTables.set(key, open), cardOpen: row.hbTables, onCard: (key, open) => row.hbTables.set(key, open), // 표 펼침과 카드 '자세히'·근거 펼침은 한 Map(키가 달라 겹치지 않는다)
    pick: { open: row.hbOpen, query: row.hbQuery, navOpen: row.hbNavOpen, onNav: (open) => { row.hbNavOpen = open; }, onGroup: (name, open) => row.hbOpen.set(name, open), onPick: (id) => pickCard(row, id), onDraw: (box, buttons, filter) => { drawn = { box, buttons, filter }; } },
    more: { open: !!row.moreOpen, onToggle: (open) => { row.moreOpen = open; }, refsOpen: row.refsOpen },
    labels: selView.labelsOf(tool),
    evidence: evidenceOpts(row, spec),
    board: boardUI?.selBoard(row) ?? null, // 판의 편람 카드: 줄·열 칩·한 구간·별표(보드 2단계, board.js)
  });
  // 머리띠에 보이는 것만 비교한다(표 수치가 바뀌었다고 생중계 칸을 다시 만들지 않는다): 도구 이름·상태, 판정 글·색, validity, 요약/오류 글.
  const s = shown && shown.selector;
  const sig = JSON.stringify([tool && tool.title, tool && tool.status, s ? [s.validity, s.verdict_label || s.verdict, s.validity === "complete" ? s.verdict_color : null] : null, shown && (s ? shown.text : shown.error), !!(shown && shown.error)]);
  if (sig !== row.bandSig) row.selTop.replaceChildren(selView.drawBand(document, tool, spec.tool_id, shown)); // 같은 내용이면 그대로 둔다(생중계가 또 읽지 않게)
  row.bandSig = sig;
  const wbEv = wbEvidenceOf(row, tool, r);
  const onBook = wbBookOn(row) ? () => wbOpenBook(row.el, row.view.id) : null; // 책 창이 넣는 도구(R0716 ③-6): 영역 머리의 '책에서 열기'
  const head = wbEv ? window.padWbEvidence.drawLive(document, wbEv, { onChange: () => wbOpenWorkbench(row.view.id), onBook, fields: true }) : onBook && window.padWbEvidence ? window.padWbEvidence.drawBookHead(document, { onBook }) : null;
  row.selEv.replaceChildren(...(head ? [head] : []));
  if (kept) {
    const box = mk("div", "sel-kept");
    box.append(...parts);
    row.selRes.replaceChildren(mk("p", "sel-kept-note", "마지막 정상 결과 — 지금 입력은 위 오류로 계산되지 않았습니다"), box);
  } else row.selRes.replaceChildren(...parts);
  restoreEvidenceFocus(row, evFocus);
  row.cardPickEl = drawn && drawn.box;
  row.hbFilter = drawn && drawn.filter;
  layoutSel(row);
  markPinErrors(row); // 결과 오류가 바뀌면 칸 표시도 같이(편집 거절은 dim 이 맞춘다)
  if (keep && drawn) {
    drawn.box.scrollTop = keep.top;
    if (keep.card && drawn.buttons.has(keep.card)) drawn.buttons.get(keep.card).focus({ preventScroll: true });
  } else if (drawn) revealCurrent(drawn.box, drawn.buttons.get(r?.selector?.report?.card?.id));
  sync3d(row, spec, tool);
  syncFig(row, tool && tool.id);
  paintGraph(row);
  boardUI?.painted(row); // 판: 발치의 숨긴 수·선 끝을 맞춘다
}

// 계산 도구 구조 그림(R-toolfigs): 선정기가 그린 정적 그림이 팩(또는 엔진)의 data/tools/<도구>/figure.json 으로 실려 오고, 도구마다 한 번 `selector_figure` 로 받아 맡겨 둔다
// (3D 장면은 영역마다 읽지만 이 그림은 도구 것이라 영역이 몇이든 한 번). 도구 목록이 바뀌면(시작·팩 넣기·팩 지우기 = useTools) 비우고 다시 받는다.
// 그림이 없거나 명령이 실패하거나 글 모양이 틀리면 null 이라 칸을 그리지 않는다. 계산 결과(오류 포함)와 무관하다. SVG 는 편람 카드와 같은 sanitizeSvg 로만 넣는다.
const figCache = new Map(); // 도구 id → { fig: undefined(받는 중·받을 차례) | null(없음·실패) | {title, caption, svg}, asked, failed } — 받는 중에는 같은 도구의 칸을 그대로 둔다(팩을 바꿔도 깜박이지 않게)
let figGen = 0; // 비울 때마다 올려, 비우기 전에 보낸 요청의 늦은 응답을 버린다
const asFigure = (text) => {
  try {
    const v = JSON.parse(text);
    return v && typeof v.svg === "string" && v.svg && typeof v.title === "string" && typeof v.caption === "string" ? { title: v.title, caption: v.caption, svg: v.svg } : null;
  } catch {
    return null;
  }
};
// 명령이 실패하면(오류) 맡기지 않고 다음에 한 번 더 부른다 — 같은 세대에서 두 번 실패하면 더 부르지 않는다(그릴 때마다 부르지 않게). 그림 없음(null 응답)은 그대로 맡는다.
function figureOf(toolId) {
  let e = figCache.get(toolId);
  if (!e) figCache.set(toolId, (e = { fig: undefined, asked: false, failed: 0 }));
  if (!e.asked) {
    e.asked = true;
    e.fig = undefined;
    const gen = figGen;
    const done = (fig, failed) => {
      if (gen !== figGen) return;
      e.fig = fig;
      if (failed) {
        e.failed += 1;
        e.asked = e.failed > 1; // 처음 실패면 다음 그리기 때 한 번 더
      }
      for (const row of current?.rows.values() ?? []) if (row.mode === "sel" && row.selFig && selSpec(row).tool_id === toolId) paintFig(row, toolId, fig);
    };
    invoke("selector_figure", { tool: toolId }).then((text) => done(asFigure(text), false), () => done(null, true));
  }
  return e.fig;
}
const syncFig = (row, toolId) => paintFig(row, toolId, toolId ? figureOf(toolId) : null);
// 영역 하나의 그림 칸을 맞춘다. 같은 그림이면 있던 노드를 그대로 둔다(다시 그릴 때마다 새로 붙어 깜박이거나 접힘이 풀리지 않게).
// 받는 중(fig 가 undefined)에는 같은 도구의 칸은 그대로 두되, 도구가 바뀌었으면 이전 도구의 그림·캡션이 남지 않게 칸을 숨긴다.
function paintFig(row, toolId, fig) {
  if (!row.selFig) return;
  if (fig === undefined) {
    if (row.figTool !== toolId && row.figShown) {
      row.figShown = null;
      row.selFig.hidden = true;
      row.selFigBody.replaceChildren();
      syncSide(row);
    }
    return;
  }
  row.figTool = toolId;
  if (row.figShown === fig) return;
  row.figShown = fig;
  let svg = null;
  try {
    svg = fig && selView.sanitizeSvg(document, fig.svg, fig.title);
  } catch {
    svg = null; // 그림만 빠진다
  }
  const img = svg && mk("div", "sel-fig-img mf"); // `.mf` 가 그림 색 토큰(mechanism_figure.css)을 건다
  img?.append(svg);
  row.selFig.hidden = !svg;
  row.selFigBody.replaceChildren(...(svg ? [img, mk("p", "sel-fig-cap", fig.caption)] : []));
  syncSide(row);
}
// 입력 칸(selForm)과 그림 칸이 둘 다 숨으면(편람 도구가 조건을 접은 때) 빈 묶음이 격자 칸으로 남아 결과 위에 틈이 생기므로 묶음도 숨긴다.
const syncSide = (row) => { row.selSide.hidden = row.selForm.hidden && row.selFig.hidden; };

// 후보 사용률 그래프(W3-14·X17): 사용자가 '후보 그래프' 단추를 누를 때만 엔진의 후보 진입점을 부른다(selector_candidates — 후보 형번 전부를 계산하므로 재계산 길에 얹지 않는다).
// 단추는 후보 그래프를 그리는 도구(`selector_tools` 의 cand_graph)에만 보이고, 그리기는 selView.drawUtilGraph 가 한다(y 계산은 엔진 몫).
// 그린 그래프는 영역이 엔진에 보낸 입력(`selector.inputs`)이 바뀌면 낡은 채로 두지 않고 안내 글로 바꾼다. 인쇄(print.js)에는 넣지 않는다.
const GRAPH_STALE_MSG = "입력이 바뀜 — 다시 누르세요";
const graphKey = (row) => JSON.stringify(row.result?.selector?.inputs ?? null);
// 그린 그래프(open)와 기다리는 중인 요청(loading)을 낡음으로 돌린다 — loading 은 ticket 을 올려 늦게 온 옛 응답이 그려지지 않게 한다.
function outdateGraph(row) {
  const g = row.graph;
  if (g?.state === "open" || g?.state === "loading") Object.assign(g, { state: "stale", points: null, ticket: g.ticket + 1 });
  const p = row.part;
  if (p?.state === "open" || p?.state === "loading") Object.assign(p, { state: "stale", data: null, ticket: p.ticket + 1 });
}
function paintGraph(row) {
  paintPart(row); // 후보 목록(R0741)은 그래프와 같은 낡음 길을 탄다 — 같은 부름 자리에서 함께 그린다
  const g = row.graph;
  if (!g || !row.graphPanel) return;
  if (g.state === "open" && g.key !== graphKey(row)) Object.assign(g, { state: "stale", points: null });
  row.graphBtn.hidden = !toolOf(selSpec(row).tool_id)?.cand_graph;
  row.graphBtn.disabled = g.state === "closed" && !row.result?.selector?.inputs; // 엔진에 보낸 입력이 없는 영역(오류·지원 안 함)은 구할 후보가 없다
  row.graphBtn.setAttribute("aria-expanded", String(g.state !== "closed"));
  row.graphPanel.hidden = g.state === "closed";
  const sig = `${g.state}\u0000${g.error || ""}`;
  if (sig === g.sig) return; // 같은 안내 글을 다시 쓰면 보조 기기가 또 읽는다
  g.sig = sig;
  const note = (text, role) => {
    const p = mk("p", "sel-graph-note", text);
    p.setAttribute("role", role);
    return p;
  };
  const body = {
    loading: () => note("계산 중…", "status"),
    error: () => note(`후보 그래프를 구하지 못했습니다: ${g.error}`, "alert"),
    stale: () => note(GRAPH_STALE_MSG, "status"),
    open: () => (g.points.length ? selView.drawUtilGraph(document, g.points) : note("후보가 없습니다", "status")),
  }[g.state];
  row.graphPanel.replaceChildren(...(body ? [body()] : []));
}

// 단추: 닫힘·오류·낡음이면 구하고, 펼침·계산 중이면 접는다(계산 중에 접으면 늦은 응답은 버린다).
async function toggleGraph(row) {
  const g = row.graph;
  if (!g) return;
  const ticket = ++g.ticket;
  if (g.state === "open" || g.state === "loading") {
    Object.assign(g, { state: "closed", points: null });
    return paintGraph(row);
  }
  Object.assign(g, { state: "loading", error: null });
  paintGraph(row);
  const docId = row.docId ?? current?.id;
  try {
    const res = await invoke("selector_candidates", { id: docId, region: row.view.id });
    if (row.graph !== g || g.ticket !== ticket) return; // 그 사이 접었거나 다시 눌렀거나 영역이 사라졌다
    Object.assign(g, { state: "open", points: Array.isArray(res?.points) ? res.points : [], key: JSON.stringify(res?.input ?? null) });
  } catch (e) {
    if (row.graph !== g || g.ticket !== ticket) return;
    // 계산하지 않은 편집이 쌓여 Rust 가 거절했다(수동 계산 모드): 오류가 아니라 '입력이 바뀜' — 낡음 판정은 Rust 한 곳(Docs::candidates_job)이 한다.
    Object.assign(g, /^(?:Error: )?stale_input:/.test(String(e)) ? { state: "stale", points: null } : { state: "error", error: String(e) });
  }
  paintGraph(row); // 응답이 오기 전에 입력이 바뀌었으면 여기서 낡음으로 바뀐다
}

// 후보 목록(R0741): 사용자가 '후보 목록' 단추를 누를 때만 엔진의 후보 진입점을 `partial` 로 부른다(selector_partial — 입력에 든 칸만 넣은 조건으로 보고, 모자란 조건에 기대는 항목은 '판정 못 함').
// 단추는 tool.json `partial` 선언이 있는 도구(`selector_tools` 의 partial)에만 보이고, 줄 그리기는 selView.drawCandidateList 가 한다(정렬·여유 계산은 엔진 몫).
// 낡음 처리는 후보 그래프와 같다(영역 입력이 바뀌면 안내 글로, outdateGraph·paintGraph 가 함께 돈다). 인쇄·내보내기에는 Rust 가 인쇄 때 한 번 받아 전부 싣는다(print.js — 화면은 단추로 펼칠 때만).
function paintPart(row) {
  const g = row.part;
  if (!g || !row.partPanel) return;
  if (g.state === "open" && g.key !== graphKey(row)) Object.assign(g, { state: "stale", data: null });
  row.partBtn.hidden = !toolOf(selSpec(row).tool_id)?.partial;
  row.partBtn.disabled = g.state === "closed" && !row.result?.selector?.inputs;
  row.partBtn.setAttribute("aria-expanded", String(g.state !== "closed"));
  row.partPanel.hidden = g.state === "closed";
  const sig = `${g.state}\u0000${g.error || ""}\u0000${selView.explainOn()}`; // 설명 켬·끔(R0749)도 다시 그릴 까닭
  if (sig === g.sig) return;
  g.sig = sig;
  const note = (text, role) => {
    const p = mk("p", "sel-graph-note", text);
    p.setAttribute("role", role);
    return p;
  };
  const body = {
    loading: () => note("계산 중…", "status"),
    error: () => note(`후보 목록을 구하지 못했습니다: ${g.error}`, "alert"),
    stale: () => note(GRAPH_STALE_MSG, "status"),
    open: () => selView.drawCandidateList(document, g.data, { labels: selView.labelsOf(toolOf(selSpec(row).tool_id)) }),
  }[g.state];
  row.partPanel.replaceChildren(...(body ? [body()] : []));
}

async function togglePart(row) {
  const g = row.part;
  if (!g) return;
  const ticket = ++g.ticket;
  if (g.state === "open" || g.state === "loading") {
    Object.assign(g, { state: "closed", data: null });
    return paintPart(row);
  }
  Object.assign(g, { state: "loading", error: null });
  paintPart(row);
  const docId = row.docId ?? current?.id;
  try {
    const res = await invoke("selector_partial", { id: docId, region: row.view.id });
    if (row.part !== g || g.ticket !== ticket) return;
    Object.assign(g, { state: "open", data: res, key: JSON.stringify(res?.input ?? null) });
  } catch (e) {
    if (row.part !== g || g.ticket !== ticket) return;
    Object.assign(g, /^(?:Error: )?stale_input:/.test(String(e)) ? { state: "stale", data: null } : { state: "error", error: String(e) });
  }
  paintPart(row);
}

// 3D 도식(셀렉터 영역 머리띠 아래). 영역마다 도식 하나를 쥐고(row.sel3d) 다시 그려도 새로 만들지 않아 펼침 상태가 남는다 — 결과가 바뀌면 입력값만 넘긴다.
// 화면에서 사라지는 영역(문서 바꿈·가상화 접기·영역 지움·도구 바뀜)은 destroy 로 장면 요소를 떼고 WebGL 문맥을 놓는다(떼었다 다시 붙이지 않는다).
// 입력값은 Rust 가 엔진에 보낸 도구 단위 입력(`selector.inputs`) — 화면이 식을 다시 평가하지 않는다. 오류·지원 안 함 결과에는 없어 기본 장면이다.
const sel3dRows = new Set();
function drop3d(row) {
  kindDef(row.view)?.drop?.(row); // 종류가 쥔 자원(펼쳐보기의 관찰자·프레임)도 같은 길(문서 바꿈·가상화 접기·영역 지움)에서 놓는다
  row.sel3d?.destroy();
  row.sel3d = row.sel3dTool = null;
  sel3dRows.delete(row);
}
function sweep3d() {
  for (const row of [...sel3dRows]) if (row.materialized === false || row.mode !== "sel" || current?.rows.get(row.view.id) !== row) drop3d(row);
}
// 영역 줄이 다른 곳으로 옮겨지면(순서 바꿈·구역 다시 만들기: 떼었다 붙임) 안에 든 장면 요소도 같이 떼였다 붙는다 — md-scene 은 그러면 그림을 다시 만들지 못하므로
// 펼친 도식을 접는다(문맥을 놓고 요소를 뗀다, 다시 누르면 새로 만든다).
if (scene3d && typeof MutationObserver === "function") {
  new MutationObserver((records) => {
    for (const m of records) for (const n of m.removedNodes) for (const row of sel3dRows) if (row.el === n || n.contains?.(row.el)) { row.sel3d?.collapse(); if (row.el.isConnected) row.sel3d?.restore(); }
  }).observe($("regions"), { childList: true, subtree: true });
}
function sync3d(row, spec, tool) {
  if (!scene3d || !row.sel3dHost) return;
  if (!tool?.scene) return drop3d(row);
  if (row.sel3dTool !== tool.id) drop3d(row);
  const inputs = row.result?.selector?.inputs || {};
  // 메커니즘북: 찾기 결과 항목 `match_<기구 id>` 가 맞는 기구 목록(결과 계약 — mechbook calc 의 items). 도식이 넘겨 보기에 쓴다.
  const matches = (row.result?.selector?.report?.items || []).map((i) => /^match_([a-z_]+)$/.exec(i && i.key)?.[1]).filter(Boolean);
  if (row.sel3d) return void row.sel3d.update(inputs, { matches });
  const docId = row.docId;
  const handle = (row.sel3d = scene3d.create({
    document,
    host: row.sel3dHost,
    tool: { id: tool.id, scene: tool.scene, inputs: tool.scene_inputs || [], defaults: Object.fromEntries((tool.inputs || []).filter((i) => typeof i.value === "number").map((i) => [i.key, i.value])) },
    inputs,
    matches,
    open: true, // 도식은 처음부터 펼쳐 보인다(사용자 2026-12-18 — 메커니즘북은 11-20 부터). 사용자가 접으면 그대로 접혀 있다
    // 응답이 온 순간 이 영역이 살아 있고 그 문서가 화면에 있을 때만 쓴다(아니면 모듈이 이미 취소한 요청이라 어차피 버려진다).
    readScene: async (t, p) => {
      const text = await invoke("selector_scene", { tool: t, path: p });
      if (current?.id !== docId || row.sel3d !== handle) throw new Error("문서가 화면에 없음");
      return text;
    },
  }));
  row.sel3dTool = tool.id;
  sel3dRows.add(row);
}

function buildSel(row) {
  row.mode = "sel";
  row.el.className = "region sel";
  row.out.hidden = true; // 결과는 머리띠·표에 그린다
  row.pins = [];
  row.selTop = mk("div", "sel-top");
  row.selForm = mk("div", "sel-form");
  row.selRes = mk("div", "sel-res");
  row.selEv = mk("div", "sel-ev"); // 작업대 도구의 조건·고른 것(입력칸 자리) — 목록·결과보다 앞
  row.hbOpen ??= new Map(); // 카드 목록 묶음의 접힘(이름 → 펼침)·찾는 글·조건 펼침·자세히 펼침: 화면 상태일 뿐 저장하지 않는다
  row.hbQuery ??= "";
  row.hbTables ??= new Map(); // 큰 표의 펼침(카드 id#표 번호 → 펼침)
  row.condOpen ??= false;
  row.moreOpen ??= false;
  row.refsOpen ??= new Set(); // 펼친 출처 줄(항목 열쇠), 저장 안 함
  row.selFind = mk("input", "sel-find");
  row.selFind.type = "search";
  row.selFind.placeholder = "카드 찾기";
  row.selFind.spellcheck = false;
  row.selFind.value = row.hbQuery;
  row.selFind.setAttribute("aria-label", "카드 찾기");
  row.selFind.addEventListener("input", () => { row.hbQuery = row.selFind.value; row.hbFilter?.(row.hbQuery); }); // 목록의 제목·요약만 거른다(엔진 호출·저장 없음)
  row.selCondBtn = mk("button", "chip sel-cond", "조건");
  row.selCondBtn.type = "button";
  row.selCondBtn.addEventListener("click", () => { row.condOpen = !row.condOpen; layoutSel(row); });
  row.selBar = mk("div", "sel-bar");
  row.selBar.hidden = true;
  row.selBar.append(row.selFind, row.selCondBtn);
  // 구조 그림(R-toolfigs): 입력 칸 아래 접힘 칸. 입력과 한 묶음(selSide)이라 넓으면 왼쪽 칸에서 입력 아래, 좁으면 입력 아래·결과 위로 쌓인다. 그림이 올 때까지(없는 도구는 끝까지) 칸 자체가 없다.
  row.figOpen ??= true; // 기본 펼침, 접힘은 줄에 기억할 뿐 저장하지 않는다
  row.figShown = null;
  row.selFigBody = mk("div", "sel-fig-body");
  row.selFig = mk("details", "sel-fig");
  row.selFig.hidden = true;
  row.selFig.open = row.figOpen;
  // toggle 은 비동기로 온다 — 그 사이 줄이 가상화로 비워지면(row.selFig = null) row 를 거치지 않고 붙잡아 둔 노드에서 읽는다
  const fig = row.selFig;
  fig.addEventListener("toggle", () => { row.figOpen = fig.open; });
  row.selFig.append(mk("summary", "sel-fig-sum", "구조 그림"), row.selFigBody);
  row.selSide = mk("div", "sel-side");
  row.selSide.append(row.selFig, row.selForm); // 그림이 입력칸보다 위
  row.selMain = mk("div", "sel-main");
  row.selCalc = mk("div", "sel-calc"); // 구매품북 계산 칸(하중·회전수·수명…): 카드 위, 칸이 없으면 숨김
  row.selCalc.hidden = true;
  row.calcPins = [];
  // 도식(3D·구조 그림) → 입력칸 → 결과 요약 → 긴 목록 차례(사용자 2026-12-18, 2026-12-15 의 '입력칸이 목록보다 먼저'를 잇는다). 도식 칸(sel-3d)은 넓어도 맨 위 한 줄을 다 쓰고, 입력칸·결과는 그 아래 두 칸이다.
  row.sel3dHost = mk("div", "sel-3d"); // 머리띠를 다시 그려도 지워지지 않게 따로 둔다
  row.selOut = mk("div", "sel-out");
  row.selTail = mk("div", "sel-3d sel-tail"); // 후보 그래프·후보 목록 단추와 펼친 그릇은 긴 목록이라 결과 아래
  row.selOut.append(row.selEv, row.selRes, row.selTail);
  row.selMain.append(row.sel3dHost, row.selSide, row.selCalc, row.selOut);
  row.selWrap = mk("div", "sel-wrap");
  row.selWrap.append(row.selBar, row.selMain);
  row.selFail = mk("div", "sel-fail");
  row.selFail.hidden = true;
  row.selTop.setAttribute("aria-live", "polite"); // 판정 칩·한 줄 요약: 재계산으로 바뀔 때만 읽힌다(표는 읽으며 다니는 곳이라 생중계 안 함)
  row.selTop.setAttribute("aria-atomic", "true");
  row.selFail.setAttribute("role", "alert");
  row.selError = null;
  row.selEd = {
    get value() {
      return JSON.stringify(selPairs(row, (p) => p.input.value));
    },
    focus() {
      if (row.pins.length) row.pins[0].input.focus();
    },
  };
  // 후보 그래프 단추는 3D 도식 단추와 같은 줄(sel-3d 안, 모양은 app.css 가 맞춘다)에 두고 접힘이 기본이다.
  row.graph = { state: "closed", ticket: 0, points: null, key: null, error: null, sig: null };
  row.graphBtn = mk("button", "chip sel-graph-toggle", "후보 그래프");
  row.graphBtn.type = "button";
  row.graphBtn.hidden = true;
  row.graphBtn.setAttribute("aria-expanded", "false");
  row.graphBtn.addEventListener("click", () => toggleGraph(row));
  row.graphPanel = mk("div", "sel-graph-panel");
  row.graphPanel.hidden = true;
  row.graphBox = mk("div", "sel-graph-box");
  row.graphBox.append(row.graphBtn, row.graphPanel);
  row.selTail.append(row.graphBox);
  // 후보 목록(R0741, 일부 조건만 넣은 후보): 단추는 tool.json `partial` 선언이 있는 도구에만 보인다.
  row.part = { state: "closed", ticket: 0, data: null, key: null, error: null, sig: null };
  row.partBtn = mk("button", "chip sel-part-toggle", "후보 목록");
  row.partBtn.type = "button";
  row.partBtn.hidden = true;
  row.partBtn.setAttribute("aria-expanded", "false");
  row.partBtn.addEventListener("click", () => togglePart(row));
  row.partPanel = mk("div", "sel-part-panel");
  row.partPanel.hidden = true;
  row.partBox = mk("div", "sel-graph-box");
  row.partBox.append(row.partBtn, row.partPanel);
  row.selTail.append(row.partBox);
  row.body.append(row.selTop, row.selFail, row.selWrap);
  renderSelInputs(row);
  paintSel(row);
}

// 입력칸이 바뀌었다: 150 ms 뒤 확정을 예약한다(그 사이 더 치면 다시 센다).
function scheduleSel(row) {
  clearTimeout(row.timer);
  row.timer = setTimeout(() => {
    row.timer = null;
    commit(row);
    dim(row);
  }, SEL_DEBOUNCE_MS);
  dim(row);
}

// BOOK 팩의 기구 설명·출처(selector_mech_info)를 기구 종류에 맡겨 둔다 — 시작·팩 넣기·팩 지우기 때. 새로 여는 펼쳐 보기부터 카드에 붙고, 못 받으면 비워 둔다(그림·이름만).
async function loadMechInfo() {
  kinds.get("mechanism")?.setInfo?.(await invoke("selector_mech_info").catch(() => ({})));
}
// 도구 목록이 왔다(또는 바뀌었다): 선택기를 채우고 이미 그려진 셀렉터 영역의 이름표·안내글을 새로 그린다.
function useTools(list, { keepPanel = false } = {}) {
  toolList = Array.isArray(list) ? list : [];
  figCache.clear(); // 팩을 넣거나 지웠을 수 있다 — 그림도 다시 받는다
  figGen += 1;
  if (!keepPanel) window.padPanel?.closeAll("doc"); // 팩이 바뀌면 열린 작업대·책 창의 도구가 낡았다(팩 목록 판은 도구를 쥐지 않아 남긴다)
  loadCalcScreens();
  const options = toolList.filter((t) => !isCalcTool(t.id) && !window.padWbState?.specOf(t)).map((t) => {
    const o = document.createElement("option");
    o.value = t.id;
    o.textContent = t.maker ? `${t.title} (${t.maker})` : t.title;
    return o;
  });
  const first = document.createElement("option");
  first.value = "";
  first.textContent = options.length ? "선정기 영역 넣기…" : "쓸 수 있는 선정기 없음";
  $("pick-tool").replaceChildren(first, ...options);
  boardLibrary?.refresh(); // 판 라이브러리 항목도 같은 도구 목록에서 나온다(시작·팩 넣기·지우기 — 결함 찾기 1회차 6)
  paintHeader();
  for (const row of current ? current.rows.values() : []) {
    if (row.mode === "sel") {
      outdateGraph(row); // 엔진·도구 목록이 바뀌면 그린 그래프도 기다리는 요청도 낡았다
      renderSelInputs(row);
      paintSel(row);
    }
  }
  nameRows(current);
}

// ---- 앱 사이 링크(R0726 연동 1단계) ----
// P1 영역 머리줄 [링크 복사]: 링크 글자는 껍데기 `ergo_link_of` 만 만든다. 패드 폴더를 아직 안 정했으면(껍데기가 그 글로 답한다) 단추를 끄고 이유를 보인다.
let linkOff = null;
function paintLinkOff(b) {
  b.disabled = !!linkOff;
  b.title = linkOff || (b.className === "hubtask" ? "허브 할 일 만들기 (이 영역 링크를 붙임)" : "링크 복사 (ErgoDesigner 링크)");
  b.ariaLabel = b.title;
}
let linkProbe = 0;
/** 껍데기에 [링크 복사] 가 되는지 다시 묻고 열려 있는 영역의 단추를 그에 맞춘다. 늦게 온 옛 답은 버린다 */
async function recheckLinkOff() {
  const mine = ++linkProbe;
  const why = await window.padErgoLink.probeOff(window.__ergo.invoke);
  if (mine !== linkProbe) return;
  linkOff = why;
  for (const b of document.querySelectorAll("#regions .tools button.link, #regions .tools button.hubtask")) paintLinkOff(b);
}
if (hosted && typeof window.__ergo?.invoke === "function") {
  recheckLinkOff();
  // ErgoDesigner 설정에서 패드 폴더를 정하거나 지우면 껍데기가 부른다(탭을 다시 열지 않아도 단추가 따라가게)
  window.__ergoLinkRecheck = recheckLinkOff;
}
/** 링크 이름표의 바탕: 영역의 결과 글(`result.text`) — 화면에 그려진 글(`row.out`)이 아니라 Rust 가 준 값이라 노트 카드의 `ergo_peek` 과 같은 글이다(오류·수식 그림은 글이 없어 영역 이름으로 간다) */
const regionLabel = (row) => window.padErgoLink.labelOf(row.result?.text, row.name);
async function copyRegionLink(row) {
  if (linkOff) return say(linkOff, "warn");
  if (!current?.path) return say("저장한 문서에만 링크를 만들 수 있어요", "warn");
  try {
    const text = await window.padErgoLink.regionLink({ invoke: window.__ergo.invoke, path: current.path, region: row.view.id, label: regionLabel(row) });
    await navigator.clipboard.writeText(text);
    say("링크를 복사했어요", "ok");
  } catch (e) { say(String(e), true); }
}
// P1 영역 머리줄 [허브 할 일 만들기]: 작은 제목 상자를 묻고, 이 영역 링크를 붙인 허브 할 일을 껍데기 `ergo_task_new` 로 만든다
async function createHubTask(row) {
  if (linkOff) return say(linkOff, "warn");
  const doc = current;
  if (!doc?.path) return say("저장한 문서에만 링크를 만들 수 있어요", "warn");
  const label = regionLabel(row);
  const content = document.createElement("div");
  content.className = "hubtask-box";
  const input = document.createElement("input");
  input.type = "text";
  input.maxLength = 200;
  input.value = label;
  input.ariaLabel = "할 일 제목";
  content.append(input);
  // 입력 상자에서 Enter 는 [만들기] 를 누른다(IME 조합 중에는 글자 확정이라 건너뜀). 질문 상자의 키 처리(문서 캡처 단계)가 이벤트를 삼키므로 같은 자리에 먼저 달아 둔다(같은 노드의 리스너는 등록 순서로 모두 불린다)
  const enter = (e) => { if (e.target === input && e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); $("ask-buttons").querySelector("button")?.click(); } };
  document.addEventListener("keydown", enter, true);
  setTimeout(() => { input.focus(); input.select(); }, 0);
  const pick = await ask("허브에 할 일을 만들까요? 이 영역으로 가는 링크가 붙습니다.", ["만들기", "취소"], { content, returnFocus: row.el.querySelector(".tools .hubtask") }).finally(() => document.removeEventListener("keydown", enter, true));
  if (pick !== "만들기") return;
  try {
    await window.padErgoLink.hubTask({ invoke: window.__ergo.invoke, path: doc.path, region: row.view.id, label, title: input.value });
    say("허브에 할 일을 만들었어요", "ok");
  } catch (e) { say(String(e), true); }
}
// P2 링크로 왔을 때(`doc_take_pending` 항목의 region): 그 영역으로 굴리고 잠깐 밝힌다. 영역이 없으면 문서만 열린 채 알린다.
function flashRegion(id) {
  const row = window.padRevealRegion(id);
  if (!row?.el) return say("링크가 가리키는 영역이 문서에 없어요", "warn");
  row.el.scrollIntoView?.({ block: "center" });
  row.el.classList.remove("ergo-flash");
  void row.el.offsetWidth; // 같은 영역에 다시 와도 처음부터 다시 밝힌다
  row.el.classList.add("ergo-flash");
  setTimeout(() => row.el.classList.remove("ergo-flash"), 1800);
}

// 찾기 탭에서 온 검색어(R0745, `doc_take_pending` 항목의 find): 영역으로 굴린 뒤 그려진 글에서 낱말 자리를 모두 칠하고, 그 영역의 첫 일치(영역이 없으면 문서의 첫 일치)를 세로 가운데로 굴린다.
// 그려진 글에 없으면(수식 칸·입력칸) 영역 강조(flashRegion)만 남는다. 사용자가 글을 고치거나 Esc 를 누르면 칠을 거둔다. 링크 글자에는 검색어가 없다.
function markFromLink(find, regionId) {
  const FM = window.padFindMark;
  const terms = FM?.termsOf(find) ?? [];
  if (!terms.length) return;
  const row = regionId ? window.padRevealRegion(regionId) : null;
  const m = FM.mark($("regions"), terms);
  if (!m.ranges.length) return;
  const inRow = row?.el ? m.ranges.findIndex((r) => row.el.contains(r.startContainer)) : -1;
  const at = Math.max(0, inRow);
  m.setCurrent(at);
  m.center(at);
  FM.clearOnEdit(document, "#find-bar");
}

function makeRow(view, shell = null) {
  const docId = shell?.docId; // 이 영역이 속한 문서 — 호출 순간의 current 가 아니라(늦은 응답이 다른 탭 문서를 바꾸지 않게)
  const def = kindDef(view);
  const el = shell?.el || document.createElement("div");
  el.className = "region";
  const body = document.createElement("div");
  body.className = "body";
  const row = Object.assign(shell || {}, { el, body, view, sent: null, inflight: 0, mode: "raw", pinRaw: shell?.pinRaw || false, base: null, shown: null, input: null, field: null, stat: null, text: null, note: null, out: document.createElement("output"), pins: [], timer: null, result: null, materialized: true });
  // P2 종류 화면과의 공용 연결 계약: edit 는 앱의 직렬 편집 경로(성공 true), bin 은 종류별 이진 명령(doc_kind_bin, 그래프 프레임 등).
  row.edit = (op) => (current?.id === docId ? edit(op) : rust("doc_apply", { op }, undefined, docId)); // 지금 문서면 판 길(boardInsert — 기구의 '부품 고르기'가 카드 밖 영역을 만들지 않게, 결함 찾기 2회차 4)
  row.bin = (name, args = {}) => invoke("doc_kind_bin", { id: docId ?? current.id, kind: row.view.kind, name, args: { region: row.view.id, ...args } });
  // call 은 오래 걸릴 수 있는 종류 명령(포함 영역 load·refresh 등, doc_kind): 편집 대기열을 거치지 않아 오래 걸려도 편집을 막지 않는다.
  // 응답에 update(결과를 저장한 편집의 화면 응답)가 있으면 그 문서가 아직 화면에 있을 때 반영한다. 반영 뒤 종류 update(row) 가 불린다(applyView).
  row.call = (name, args = {}) => kindCall(docId ?? current.id, row.view.kind, name, { region: row.view.id, ...args });
  // 도면 위 그래프(그래프 영역 overlay.drawing): 이 영역이 속한 문서의 도면 영역들 [{id, spec, values}](도면 영역 화면과 같은 풀이 좌표·값) — 열린 문서가 아니면 빈 목록.
  row.drawings = () => (current && current.id === (docId ?? current.id) ? [...current.rows.values()].filter((r) => r.view.kind === "drawing").map((r) => ({ id: r.view.id, ...(window.padDrawing?.shown(r.view.spec || {}, r.result?.drawing) ?? { spec: r.view.spec || {}, values: [] }) })) : []);
  // 도면 화면의 문맥: save 는 직렬 편집 경로(op 하나 = 되돌리기 한 번), evaluate 는 영역 결과의 라벨·구동 식 값, call 은 구속 풀이 명령.
  row.drawingContext = { save: (op) => row.edit(op), evaluate: async () => row.result?.drawing?.values ?? [], report: () => row.result?.drawing ?? null, call: (name, args) => row.call(name, args) };
  const tools = shell?.tools || document.createElement("div");
  tools.className = "tools";
  if (!row.toolsReady) for (const [cls, label, tip] of def?.tools?.(view) ?? TOOLS) {
    const b = document.createElement("button");
    b.className = cls;
    b.innerHTML = icon(label) + (cls === "raw" ? "원문" : "");
    b.title = tip;
    b.ariaLabel = tip;
    owner.set(b, row);
    tools.append(b);
  }
  if (!row.toolsReady && hosted) { // ErgoDesigner 탭 안에서만(R0726 P1): 영역 링크 복사 — 단독판엔 단추를 만들지 않는다
    const b = document.createElement("button");
    b.className = "link";
    b.innerHTML = icon("link");
    b.title = "링크 복사 (ErgoDesigner 링크)";
    b.ariaLabel = b.title;
    paintLinkOff(b);
    owner.set(b, row);
    tools.append(b);
    const t = document.createElement("button");
    t.className = "hubtask";
    t.innerHTML = icon("task");
    paintLinkOff(t);
    owner.set(t, row);
    tools.append(t);
  }
  row.toolsReady = true;
  el.append(tools);
  const band = def?.band?.(row); // 영역 머리띠 자리: 종류가 요소를 주면 머리줄 아래에 붙는다(app.css .band)
  if (band) {
    band.classList.add("band");
    el.append(band);
  }
  let drawn;
  try { drawn = def ? def.draw(row) : false; } catch (e) { drawn = e instanceof Error ? e : new Error(String(e)); } // 그리다 던져도 영역은 빈 네모로 두지 않고 오류 줄을 보인다(다른 영역 그리기도 막지 않는다)
  if (drawn instanceof Error) {
    try { def.drop?.(row); } catch { /* 반쯤 그린 것을 놓다 던져도 오류 줄이 먼저다 */ }
    const line = Object.assign(document.createElement("div"), { className: "sel-fail region-fail", textContent: `이 영역을 여는 중 오류: ${drawn.message}` }); // 오류 줄은 선정기 영역과 같은 .sel-fail
    line.setAttribute("role", "alert");
    body.replaceChildren(line);
    row.mode = "keep";
    row.drawError = drawn;
  } else if (!def || drawn === false) {
    // 등록표에 없는 종류(또는 종류가 못 읽는 영역): 내용은 보존하고 편집은 열지 않는다
    body.append(def?.keepNote ? Object.assign(document.createElement("div"), { className: "static", textContent: def.keepNote }) : kinds.unsupported(document, "edit"));
    row.mode = "keep";
  }
  el.append(body);
  row.out.className = "result";
  row.out.setAttribute("aria-live", "polite"); // <output> 의 기본이지만 분명히 적는다
  def?.after?.(row); // 결과 칸 앞에 붙는 종류 몫 요소(수식의 대입값 줄)
  el.append(row.out);
  fileIO?.draw(row, docId);
  row.tools = tools;
  paintSteps(row);
  if (row.mode === "sel") paintExplainRow(row);
  hoverUI?.attach(row);
  return row;
}

// Rust 응답이 편집기(글 입력칸·수식칸)를 바꾸는 규칙은 이 함수 하나다(apply·undo·redo 모두).
// 사용자가 친 글 중 Rust 가 받았다고 답하지 않은 것이 있으면 편집기를 두고, 없을 때만 응답으로 맞춘다(글 입력칸은 source, 수식칸은 latex).
//  - 이 행의 다른 확정이 응답을 기다리는 중이면(inflight = 대기 수, sent = 가장 최근에 보낸 글) 아직 답 안 한 글이 있다.
//  - 확정 응답(ack)이면 편집기 값이 그 확정이 보낸 글 그대로일 때만, 아니면 직전 Rust 판과 같을 때만 맞춘다. 다르면 사용자가 더 친 글이다.
// 남긴 글은 blur·Enter 때 새 확정으로 가므로 되돌리기 결과보다 사용자 글이 남는다.
function applyView(row, view, ack) {
  if (row.materialized === false) { row.view = view; virtual?.invalidate(row); return; }
  const ed = editor(row);
  const mine = ack && ack.row === row;
  const settled = ed && row.inflight - (mine ? 1 : 0) === 0 && ed.value === (mine ? ack.text : same(row));
  const prevView = row.view;
  row.view = view;
  fileIO?.draw(row);
  paintSteps(row);
  if (row.mode === "sel") {
    // 셀렉터 영역은 핀(칸) 단위로 가른다: edited 칸만 남기고 나머지는 응답(확정·undo·redo)으로 맞춘다.
    for (const p of row.pins) {
      if (p.bad) continue;
      if (mine) {
        if (ack.vers.get(p.pin) === p.ver) p.edited = false; // 이 확정이 실은 글 그대로면 Rust 가 받았다
      } else if (!row.inflight && p.edited && numText(p, p.input.value.trim()) === numText(p, selTextOf({ view: prevView }, p.pin).trim())) {
        p.edited = false; // 응답 대기가 없고 Rust 판 글로 되돌려 친 칸은 고친 칸이 아니다
      }
    }
    renderSelInputs(row);
    if (row.selRes && evidenceSig(prevView) !== evidenceSig(view)) paintSel(row); // 쓴 줄·선정 이유만 바뀐 응답(계산 결과는 그대로)·되돌리기·카드 바꿈으로 쓴 줄이 비워짐
  } else if (!settled) {
    // 사용자 글이 남았다. 내 확정의 응답이 마지막 대기였으면 그 확정의 칸 값이 Rust 판과 같고(칸을 거기로 되돌리면 미확정이 아니다),
    // 뒤 확정이 아직 대기 중이거나 남의 응답(undo·redo)이면 모른다.
    if (row.mode === "field") row.base = mine && row.inflight === 1 ? ack.text : null;
  } else if (row.mode === "raw") {
    if (ed.value !== view.source) {
      ed.value = view.source;
      fitRows(row);
    }
  } else if (row.mode === "text") {
    const next = canonOf(row); // row.view 는 위에서 새 판으로 바뀌었다. 읽을 수 없게 된 body 는 건드리지 않는다
    if (next !== null && ed.value !== next) ed.value = next;
    // Rust 가 받았다고 답한 뒤에야 내부 undo 를 비운다(이후 Ctrl+Z 는 Rust 스택 몫, design-plan 8.6). 실패 응답은 여기 오지 않아 글과 undo 가 그대로 남는다.
    if (mine) ed.resetHistory();
  } else {
    if (typeof view.latex === "string" && ed.value !== view.latex) ed.value = view.latex;
    row.base = ed.value;
    mark(row, "");
  }
  kindDef(view)?.update?.(row); // P2 종류 화면이 새 저장 값(row.view.spec)으로 칸을 맞춘다
  arrange(row);
  hoverUI?.attach(row);
  if (row.mode !== "sel") boardUI?.painted(row); // 판: 이름(defines)이 바뀌면 값 칩·표 거르기 칩이 따라간다(셀렉터 영역은 paintSel 이 부른다)
}

function show(summary) {
  window.padPanel?.closeAll("doc");
  hoverUI?.clear();
  useStyles(summary.meta_styles ?? ""); // 줄을 만들기 전에: newRow 가 이 문서의 스타일 규칙으로 data-pst 를 건다
  // 화면을 다 그린 뒤에 current 를 바꾼다: 그리다 실패해도 문서와 목록이 어긋나지 않는다.
  // 행은 펼치지 않고 하나씩 붙인다(replaceChildren(...rows) 는 영역이 많으면 RangeError).
  const rows = new Map();
  const frag = document.createDocumentFragment();
  for (const view of summary.regions) {
    const row = newRow(view, summary.id);
    rows.set(view.id, row);
    frag.append(row.el);
  }
  setResults(rows, summary.results);
  const prev = current;
  for (const row of prev?.rows.values() ?? []) drop3d(row); // 떠나는 문서의 도식: 줄이 떨어지기 전에 문맥을 놓는다
  const asBoard = boardFor(summary);
  if (!asBoard) {
    boardUI?.unmount();
    $("regions").replaceChildren(frag);
  }
  current = {
    id: summary.id,
    path: summary.path,
    title: summary.title,
    page: summary.page || null,
    settings: summary.settings || null, // 문서 설정(단위계·TOL/CTOL·결과 서식·머리글/바닥글) — 대화상자가 읽는다
    dirty: !!summary.dirty,
    can_undo: !!summary.can_undo,
    can_redo: !!summary.can_redo,
    order: summary.regions.map((v) => v.id),
    rows,
    rev: 0, // 응답을 반영한 횟수 — 버림으로 답한 뒤 새 변경이 생겼는지 가리는 데 쓴다
    seq: summary.seq || 0, // 반영한 가장 큰 Rust 응답 번호 — 이보다 작은 번호로 늦게 온 update(편집 대기열 밖 응답)는 낡았다
    board: asBoard ? summary.board : null, // 판 화면이면 판 JSON — 편집 응답의 board 로 바뀐다
    boardOrder: asBoard ? summary.board_order ?? [] : null, // 내보내기 읽는 순서의 카드 id들(Rust board::card_order) — 미리 보기 번호
  };
  if (asBoard) boardUI.mount(current, summary.board, current.boardOrder); // 행 요소를 카드 몸에 붙인다(조각에서 옮겨 간다)
  retired.delete(summary.id); // 저장·PDF 가 끝나면 닫으려던 문서를 다시 열었다(Rust 가 같은 id 를 돌려줌) — 닫지 않는다
  leaveMysel();
  nameRows(current);
  window.padNumpad?.check(); // 열려 있던 숫자 자판의 대상(문서·영역·핀)이 사라졌으면 보내지 않고 닫는다
  hoverUI?.sync();
  paintHeader();
  virtual?.sync();
  sweep3d(); // 떠난 문서의 도식을 놓는다
  const warns = summary.warnings || [];
  say(warns.join("\n"), "warn");
  void readIncludes(current);
  void fileIO?.sync(current);
  if (prev && prev.id !== summary.id && !frame?.has(prev.id)) retire(prev.id); // 탭에 남은 문서는 닫지 않는다(되돌리기 기록·저널 그대로)
  if (current.board) { // 판으로 돌아왔다: 고친 판은 저장을 예약하고, 깨끗한 판은 바깥 변경을 바로 본다(결함 찾기 1회차 9)
    if (current.dirty) boardSaveSoon(current);
    else if (prev?.id !== summary.id) setTimeout(() => void boardPoll(), 0);
  }
}

// defs include 의 첫 읽기는 그려질 때가 아니라 문서를 열 때 한다 — 화면 밖(가상화로 아직 안 그린) include 가 주는 이름도 첫 화면이 쓴다.
// 그려진 영역은 include.js 가 스스로 읽으므로 건너뛴다(all: 전체 다시 계산 때는 모두 다시 읽는다). 같은 세 단계 호출(doc_kind → Rust include_begin·run·apply)이라 경로 확인·읽기 오류 처리는 그리기 때와 같다.
async function readIncludes(doc, all = false) {
  for (const [region, row] of [...doc.rows]) {
    if (row.view.kind !== "include" || row.view.spec?.mode !== "defs" || (row.materialized && !all)) continue;
    try {
      await kindCall(doc.id, "include", "load", { region });
    } catch { /* 연결 오류는 그 영역이 그려질 때 같은 길로 다시 읽어 그 영역 상태 줄에 나온다 */ }
  }
}
window.padReadIncludes = async (id) => { // 전체 다시 계산(calc_ctl onFull)이 부른다 — id: 계산을 시작한 문서
  const doc = current;
  if (!doc || (id !== undefined && doc.id !== id)) return;
  await readIncludes(doc, true);
  await fileIO?.sync(doc);
};

// 내 선정기 화면을 벗어난다.
function leaveMysel() {
  if (!myselOn) return;
  myselOn = false;
  if (document.body) document.body.dataset.view = "";
}

// 내 선정기 탭을 보인다: 문서 화면을 비우고(문서는 탭에 남아 있어 닫지 않는다) 내 선정기 상자를 연다.
function showMysel() {
  if (!ms) return false;
  window.padPanel?.closeAll("doc");
  leaveMysel();
  hoverUI?.clear();
  const prev = current;
  for (const row of prev?.rows.values() ?? []) drop3d(row);
  boardUI?.unmount(); // 판 화면이었으면 판 틀을 걷는다
  $("regions").replaceChildren();
  current = null;
  myselOn = true;
  if (document.body) document.body.dataset.view = "mysel";
  virtual?.sync();
  sweep3d();
  paintHeader();
  say("", false);
  if (prev && !frame?.has(prev.id)) retire(prev.id);
  void ms.show();
  return true;
}

// 영역 넣기 메뉴의 '내 선정기' 항목: 이미 탭이 있으면 그 탭으로, 없으면 지금 화면을 떠나(문서는 탭에 남는다) 새 탭을 연다.
async function openMysel() {
  if (!ms) return say("이 화면에서는 내 선정기를 열 수 없습니다", true);
  if (myselOn) return;
  if (frame?.has(MYSEL_ID)) return void (await switchTo(MYSEL_ID));
  if (!(await away())) return;
  showMysel();
}

// 내 선정기 탭을 닫고 이웃 탭을 보인다.
async function closeMysel() {
  ms.stop();
  const next = frame?.untrack(MYSEL_ID);
  clear();
  if (next) await switchTo(next);
}

function clear() {
  hoverUI?.clear();
  const prev = current;
  leaveMysel();
  for (const row of prev?.rows.values() ?? []) drop3d(row);
  boardUI?.unmount(); // 판 화면이었으면 판 틀을 걷는다
  $("regions").replaceChildren();
  current = null;
  virtual?.sync();
  sweep3d();
  paintHeader();
  say("", false);
  if (prev) retire(prev.id);
}

// 편집 뒤 Rust 가 보낸 것(바뀐 영역·결과·순서)만 반영한다. 순서가 그대로면 행을 옮기지 않아 포커스가 유지된다.
function patch(u, ack, { keepMessage = false } = {}) {
  const doc = current;
  doc.rev += 1;
  if (u.seq > doc.seq) doc.seq = u.seq;
  for (const view of u.changed) {
    const row = doc.rows.get(view.id);
    if (row) applyView(row, view, ack);
    else {
      const fresh = newRow(view, doc.id);
      if (fresh.mode === "sel") fresh.hbNavOpen = true; // 방금 넣은(되돌리기로 돌아온) 선정기 영역은 카드 목록을 펼쳐 고르게 한다 — 문서를 열 때 만든 영역은 접힌 채
      doc.rows.set(view.id, fresh);
    }
  }
  const keep = new Set(u.order);
  for (const id of [...doc.rows.keys()]) if (!keep.has(id)) (drop3d(doc.rows.get(id)), doc.rows.delete(id)); // 줄이 떨어지기 전에 도식을 놓는다
  setResults(doc.rows, u.results);
  if (u.calc?.stale) for (const row of doc.rows.values()) if (row.graph) (outdateGraph(row), paintGraph(row)); // 수동 계산 모드에서 계산하지 않은 편집이 쌓였다 — 남은 결과는 옛 입력이라 그래프도 낡았다(Rust 가 새로 구하는 것도 거절한다)
  // 그 영역이 성공 응답(확정·undo·redo)에 들어 있으면 실패 표지를 지운다. 다른 영역만 바뀐 응답은 지우지 않는다.
  for (const row of doc.rows.values()) {
    if (row.mode === "sel" && row.selError && (u.changed.some((v) => v.id === row.view.id) || row.view.id in u.results)) {
      row.selError = null;
      dim(row);
    }
  }
  if (doc.board) {
    if (u.board) doc.board = u.board; // 보드가 바뀐 응답만 board 를 싣는다(Rust Docs::update)
    if (u.board_order) doc.boardOrder = u.board_order; // 읽는 순서도 보드가 바뀐 응답에만 같이 온다
    boardUI.update(doc.board, doc.boardOrder); // 새로 생긴 행은 카드에 붙이고 지운 영역의 행은 뗀다 — 카드 안 순서가 그대로면 행을 옮기지 않는다
  } else if (u.order.length !== doc.order.length || u.order.some((id, i) => id !== doc.order[i])) {
    for (const row of sel3dRows) row.sel3d?.collapse(); // 줄을 조각에 담기(=떼기) 전에 접는다 — 떼인 뒤에는 md-scene 이 renderer 를 버려 문맥을 못 놓는다
    const frag = document.createDocumentFragment();
    for (const id of u.order) frag.append(doc.rows.get(id).el);
    $("regions").replaceChildren(frag);
    for (const row of sel3dRows) if (row.el.isConnected) row.sel3d?.restore(); // 떼기로 접힌 메커니즘북은 다시 펼친다
  }
  Object.assign(doc, { order: u.order, dirty: u.dirty, can_undo: u.can_undo, can_redo: u.can_redo });
  if (u.meta_styles !== undefined && useStyles(u.meta_styles)) for (const row of doc.rows.values()) stylize(row); // 스타일 편집·되돌리기·다시 하기
  if (u.settings) doc.settings = u.settings; // 설정 편집·되돌리기·다시 하기 응답은 항상 최신 설정을 싣는다
  if (u.page) doc.page = u.page; // 편집·되돌리기·다시 하기 어느 응답이든 방향이 바뀌었을 수 있다
  nameRows(doc);
  window.padNumpad?.check();
  hoverUI?.sync();
  paintHeader();
  virtual?.sync();
  sweep3d(); // 지워진 영역의 도식
  for (const f of [...wbDocListeners]) f(); // 열린 작업대가 되돌리기·다시 하기로 바뀐 문서와 맞춘다
  if (doc.board) boardSaveSoon(doc);
  if (!keepMessage) say("", false);
  const target = u.focus && (virtual?.reveal(u.focus) || doc.rows.get(u.focus));
  if (target && target.view.kind === "math") {
    if (target.mode === "static") openField(target);
    else editor(target).focus();
  } else if (target && target.mode === "text") {
    target.text.focus();
  } else if (target && target.mode === "sel") {
    target.selEd.focus();
  }
}

// 편집 대기열 밖에서 돈 명령(row.call)의 update 를 반영한다. 문서는 객체가 아닌 id 로 알아본다(탭을 왕복하면 같은 문서의 새 객체가 된다).
// 지금 안 보이는 문서는 건드리지 않는다 — 다음에 보일 때 Rust 요약으로 다시 그린다. 이 update 보다 새 응답(편집)이 이미 반영됐으면 이 update 는
// 낡은 순서·영역을 되살리므로 버리고, 그 영역만 Rust 요약으로 맞춘다.
async function landed(id, region, u) {
  if (current?.id !== id) return;
  if (!(u.seq < current.seq)) return patch(u);
  const s = await invoke("doc_summary", { id });
  const doc = current;
  const row = doc?.rows.get(region);
  const view = s.regions.find((v) => v.id === region);
  if (doc?.id !== id || !row || !view || !(s.seq >= doc.seq)) return;
  applyView(row, view);
  hoverUI?.sync();
  memoUI?.sync();
  Object.assign(doc, { dirty: !!s.dirty, can_undo: !!s.can_undo, can_redo: !!s.can_redo });
  paintHeader();
}

// 파일 갱신은 특정 영역 id 가 없다. 낡은 응답이면 문서 요약 전체를 기존 갱신 길로 맞춘다.
async function landFiles(id, update) {
  if (current?.id !== id) return;
  if (update.seq < current.seq) {
    const summary = await invoke("doc_summary", { id });
    if (current?.id !== id || !(summary.seq >= current.seq)) return;
    update = { ...summary, changed: summary.regions, order: summary.regions.map((view) => view.id) };
  }
  // 파일 갱신은 열기 경고·편집 오류를 지우거나 새 편집으로 새로고침을 청하지 않는다.
  patch(update, undefined, { keepMessage: true });
}

// 종류 명령(doc_kind) 한 곳. 응답에 update(결과를 저장한 편집의 화면 응답)가 있으면 그 문서가 아직 화면에 있을 때 반영한다.
// load(저장된 원본 읽기)는 같은 문서·영역이 도는 중이면 새로 부르지 않고 그 읽기에 합류한다 — 화면 밖 자동 읽기와 그릴 때 읽기가 겹쳐 먼저 읽은 옛 파일 판이 나중에 적용되지 않게. refresh 등은 늘 새로 부른다.
const loading = new Map();
function kindCall(id, kind, name, args) {
  const key = name === "load" ? [id, kind, args.region].join("\0") : null;
  if (key && loading.has(key)) return loading.get(key);
  const p = (async () => {
    const reply = await invoke("doc_kind", { id, kind, name, args });
    if (reply?.update) await landed(id, args.region, reply.update);
    return reply;
  })();
  if (key) {
    loading.set(key, p);
    const done = () => loading.delete(key);
    p.then(done, done); // 호출자의 await 보다 먼저 등록돼 끝난 뒤 다시 부르면 새로 읽는다
  }
  return p;
}

// Rust 로 가는 문서 변경의 한 줄 순서 가드(enqueue·rust·edit)와 판 자동 저장·바깥 변경 보기는 board/session.js 로 옮겼다(5단계 커밋 5) — 여기는 화면 상태를 읽는 연결만 둔다.
const { isBoardSummary, BOARD_SAVE_MS, BOARD_POLL_MS } = window.padBoardSession;
const session = window.padBoardSession.create({
  current: () => current, boardUI: () => boardUI, frame: () => frame, fileIO: () => fileIO, questions: () => questions, busy,
  invoke, say, toolOf, show, hold: (id) => hold(id), release: (id) => release(id), paintHeader, flush, pending: (row) => pending(row),
  patch, arrange, paintSel, dim, settleJump,
});
const { enqueue, rust, edit, boardAuto, boardStatus, boardSaveSoon, boardSaveNow, flushBoard, boardPoll } = session;

// 계산 제어(calc_ctl.js): F5 전체 다시 계산(끝나면 padReadIncludes)·F9 지금 계산·Esc 중지(계산 중일 때만). 중지는 편집 대기열을 거치지 않는다.
// 계산 응답은 doc_apply 응답과 같은 모양이라 같은 patch 로 그린다 — 응답이 올 때 그 문서가 지금 문서일 때만.
window.padCalc = window.PadCalc?.create({
  document,
  invoke: (cmd, args) => (cmd === "calc_cancel" ? invoke(cmd) : enqueue(() => invoke(cmd, args))),
  getId: () => current?.id ?? null,
  apply: (u) => { if (current?.id === u.id) { patch(u); fileIO?.edited(u.id, u.changed, u.results); } },
  say,
  onFull: (id) => window.padReadIncludes?.(id), // padReadIncludes 는 아래에서 정의한다
  before: () => !questions && flush(), // F5·F9: 고치던 칸을 기존 확정 길로 먼저 확정한다(실패하면 계산 안 함). 질문이 떠 있으면 계산하지 않는다
});
const step = async (cmd) => {
  if (boardUI?.active && !(await boardUI.flushPending())) return false; // 보내지 않은 화살표 옮기기가 먼저 기록에 들어가야 되돌리기가 그것을 되돌린다
  const doc = current, rows = [...(doc?.rows.values() || [])].filter((row) => kindDef(row.view)?.flush);
  doc?.rows.forEach((row) => delete row.sentFlip); // 되돌리기·다시 하기 뒤에는 '마지막으로 보낸 값'이 아니라 화면 값의 반대를 보낸다
  if (!rows.length) return rust(cmd, {});
  // 자체 입력칸을 가진 종류만 먼저 확정한다. 기존 수식·글의 undo 경계는 그대로 둔다.
  return (async () => {
    for (const row of rows) if (await kindDef(row.view).flush(row) === false) return false;
    return current === doc && rust(cmd, {});
  })();
};

// 구성 반응은 받은 View만 읽는다. 숫자 확정도 기존 set_source·직렬 편집 경로 하나를 쓴다.
hoverUI = window.padHover?.create({
  document, host: $("regions"), getDoc: () => current,
  canAdjust: (row) => !questions && !row.inflight && !pending(row),
  apply: (op) => edit(op), say,
});

// 그림 영역: 호스트를 이어야 ＋ 메뉴의 '그림 영역 더하기'가 켜지고 그림 고르기·표시가 된다(imagehost.js).
if (window.padImage && window.padImageHost) window.padImage.connect(window.padImageHost.create(invoke, { getDoc: () => current, image: window.padImage }));

// 내 선정기(W7-12 L5b): 영역 넣기 메뉴의 '내 선정기 열기' 항목과 탭 화면. 화면 코드가 없거나 상자가 없으면(시험용 가짜 DOM) 항목도 없다.
if (window.padMysel && document.getElementById("mysel-view")?.append) {
  ms = window.padMysel.create({ document, invoke, ask, box: $("mysel-view") });
  const item = mk("button", "mi");
  item.id = "mysel-open";
  item.setAttribute("role", "menuitem");
  item.title = "저장해 둔 내 선정기 정의를 열어 값을 넣고 계산하기, 파일 가져오기·내보내기 (같은 창의 탭)";
  item.innerHTML = '<svg class="i" aria-hidden="true"><use href="#i-sel"/></svg>';
  item.append(mk("span", "lb", "내 선정기 열기"));
  item.onclick = () => run(openMysel);
  $("add-pop").append(item);
}

// xlsx(P6b): 가져오기는 앱의 직렬 대기열을 지나는 편집이고(응답을 화면에 반영), 내보내기는 문서를 바꾸지 않는 파일 쓰기다.
xlsx = window.padXlsx?.install(document, invoke, {
  getDoc: () => current,
  flush,
  call: (cmd, args) =>
    enqueue(async () => {
      const doc = current;
      if (!doc) return null;
      // csv·xlsx 를 표로 가져오기도 다른 넣기와 같이 고른 영역 아래(없으면 문서 맨 뒤)에 들어간다.
      // 판이면 보이는 판 가운데 근처 빈자리에 표 카드로(Rust 가 영역과 카드를 한 묶음으로 넣는다 — 되돌리기 한 번, 5단계 설계서 15.3).
      const place = cmd === "csv_to_table" || cmd === "xlsx_to_table" ? { after: chosenId(), ...(doc.board && boardUI?.active ? { card: boardUI.spotFor("table") } : {}) } : {};
      const u = await invoke(cmd, { id: doc.id, ...place, ...args });
      if (u.changed && current === doc) {
        patch(u);
        fileIO?.edited(doc.id, u.changed, u.results);
      }
      return u;
    }),
  say,
  ask,
});
kinds.register("table", { tools: () => [...TOOLS, XLSX_TOOL, CSV_TOOL] });

// .mcdx(W8-5 MC2, 판 5단계): 가져오기는 새 판을 열기 대기열(drain)로 열고 변환 보고서를 보인다.
mcdx = window.padMcdx?.install(document, invoke, { drain: () => drain(), say, ask });

// 가상화는 편집 화면에만 연결한다. 인쇄 창은 print.js가 Rust 요약 전체를 그린다.
const virtual = window.padVirtual?.create({
  document, host: $("regions"), getDoc: () => current,
  planar: () => !!boardUI?.active, scale: () => boardUI?.scale() ?? 1, // 판 화면: 보이는 카드의 영역만 그린다(보드 설계서 7.2 넷째 줄)
  mount(row) {
    const result = row.result;
    makeRow(row.view, row);
    arrange(row);
    setResult(row, result);
  },
  unmount(row) {
    drop3d(row); // 장면 요소를 떼기 전에 문맥·듣개를 놓는다(같은 요소를 다시 붙이지 않는다 — 다시 보이면 새로 만든다)
    row.el.replaceChildren();
    for (const key of ["body", "out", "input", "field", "stat", "text", "note", "stepsEl", "selEd", "selForm", "selCalc", "selTop", "sel3dHost", "selTail", "selRes", "selEv", "selOut", "selFail", "selWrap", "selBar", "selMain", "selSide", "selFig", "selFigBody", "selFind", "selCondBtn", "hbFilter", "cardPickEl", "graphBox", "graphBtn", "graphPanel", "partBox", "partBtn", "partPanel"]) row[key] = null;
    row.figShown = null;
    row.part = null;
    row.graph = null; // 다시 보이면 buildSel 이 새로 만든다(늦은 후보 응답은 row.graph 가 달라 버려진다)
    row.pins = [];
    row.pinKey = row.pinTool = row.painted = row.bandSig = null;
    row.mode = "virtual";
    row.materialized = false;
  },
  protectedRow: (row) => !!(hoverUI?.protectedRow(row) || row.inflight || row.timer || pending(row) || row.pins?.some((p) => p.edited)),
  changed: () => nameRows(current),
  focus: (row) => {
    if (row.mode === "static") openField(row);
    else (editor(row) || row.el).focus();
  },
});
// ---- 프로젝트 보드(보드 설계서 7.1·7.2·9): 판 화면. 자동 저장·바깥 변경 보기는 board/session.js ----
const boardFor = (summary) => !!boardUI && isBoardSummary(summary);
// 새 판: 경로 없는 판을 열고 바로 저장 자리를 묻는다(.odboard). 고르지 않으면 '저장 자리 없음'으로 남는다(Ctrl+S 가 다시 묻는다).
async function newBoard() {
  if (!(await away())) return;
  const s = await invoke("doc_new", { board: true });
  show(s);
  const path = await save(true);
  if (!path) return boardStatus();
  const summary = await writeDoc(s.id, null, path, true);
  if (summary && current?.id === s.id) {
    Object.assign(current, { path: summary.path, title: summary.title, dirty: summary.dirty, can_undo: summary.can_undo, can_redo: summary.can_redo });
    paintHeader();
  }
}
const boardLibrary = window.padBoardLibrary?.create({
  document, host: $("regions"), tools: () => toolList,
  // 계산기 도구는 입력 칸이 없다 — 빈 카드를 넣지 않고 계산기를 연다
  add: (item, at) => (isCalcTool(item.tool) ? run(() => openCalc({ tool: item.tool })) : boardUI?.addAt(item, at) ?? Promise.resolve(false)),
  hintOf: (item) => (isCalcTool(item.tool) ? "두 번 눌러 계산기 열기" : null),
  worldAt: (x, y) => boardUI?.worldAt(x, y) ?? null,
  focusBoard: () => document.querySelector(".bd-view")?.focus({ preventScroll: true }),
});
if (window.padBoard && window.padBoardModel) {
  boardUI = window.padBoard.create({
    document, host: $("regions"), library: boardLibrary, say,
    edit: (op) => edit(op),
    onView: () => virtual?.sync(),
    toolTitle: (id) => toolOf(id)?.title ?? null,
    // 보드 4단계: '내보내기(근거 포함)' — 형식 하나를 골랐다. PDF 는 PDF 단추와 같은 길, 나머지는 탭 메뉴 내보내기와 같은 길(저장 대화상자 → doc_export).
    exportAs: (format) => run(() => (format === "pdf" ? exportPdf() : exportDocAs(current?.id, format))),
    onPending: () => boardStatus(),
    // 보드 2단계: 편람 카드 view 가 바뀌면 그 셀렉터 행을 다시 그린다 · 부품 카드 후보(작업대 응답) · 도구 정의 · '작업대 열기'
    repaint: (id) => { const row = current?.rows.get(id); if (row?.mode === "sel" && row.materialized !== false) paintSel(row); },
    invoke: (cmd, args) => invoke(cmd, args),
    tool: (id) => toolOf(id),
    openWorkbench: (id) => wbOpenWorkbench(id),
    // 보드 3단계: 값 칩 놓기(칸 찾기·끼우기)와 새 줄 입력칸으로 가기
    refTarget: (el) => refTarget(el),
    insertRef: (t, text) => insertRef(t, text),
    focusLine: (id) => focusLine(id),
  });
  setInterval(() => void boardPoll(), BOARD_POLL_MS);
}
// '새 판…' 은 ＋ 메뉴(#add-pop)의 항목 — 띠의 새 문서 단추(#new)와 같은 일이다.
const boardNew = window.padBoard && document.getElementById("add-pop")?.append ? mk("button", "mi") : null;
if (boardNew) {
  boardNew.id = "board-new";
  boardNew.setAttribute("role", "menuitem");
  boardNew.title = "새 프로젝트 판(.odboard) 만들기 — 저장 자리를 바로 묻고, 그 뒤로는 고칠 때마다 저절로 저장합니다";
  boardNew.innerHTML = '<svg class="i" aria-hidden="true"><use href="#i-board"/></svg>';
  boardNew.append(mk("span", "lb", "새 판…"));
  boardNew.onclick = () => run(newBoard);
  $("add-pop").append(boardNew);
}
// 라이브러리 폴더 열기(W7-9 LB4) — lib() 가 읽는 표 CSV 를 넣는 폴더. 없으면 Rust 가 만들고 탐색기로 연다. 실패는 글로 알린다(옛 template.js 의 항목을 5단계에서 옮김).
const libraryOpen = document.getElementById("add-pop")?.append ? mk("button", "mi") : null;
if (libraryOpen) {
  libraryOpen.id = "library-open";
  libraryOpen.setAttribute("role", "menuitem");
  libraryOpen.title = "lib(표, 행, 열) 이 읽는 표 CSV 를 넣는 라이브러리 폴더를 파일 탐색기로 엽니다(없으면 만듭니다)";
  libraryOpen.append(mk("span", "lb", "라이브러리 폴더 열기"));
  libraryOpen.onclick = async () => {
    try { say(`라이브러리 폴더를 열었습니다: ${await invoke("library_dir_open")}`, false); } catch (e) { say(String(e), true); }
  };
  $("add-pop").append(libraryOpen);
}

function newRow(view, docId) {
  const row = virtual
    ? virtual.prepare({ docId, view, el: mk("div", "region"), tools: mk("div", "tools"), mode: "virtual", materialized: false, inflight: 0, pins: [], result: null })
    : makeRow(view, { docId });
  stylize(row);
  return row;
}
// 찾기(X2)·문서 안 링크의 공용 진입점. 섹션 트리의 기존 scrollIntoView도 같은 실체화 경로를 쓴다.
window.padRevealRegion = (id, options) => {
  if (boardUI?.active) boardUI.reveal(id); // 판: 그 영역이 든 카드로 판을 옮긴다
  return virtual?.reveal(id, options) || current?.rows.get(id) || null;
};

// 찾기·탐색은 View만 읽고 기존 Rust 편집 대기열(edit)을 쓴다. 결과 칸은 입력 목록에 넣지 않는다.
// 문서 증빙·'쓴 부품'·찾기가 같은 판정 한 줄을 쓴다(padWbState.verdictText).
function verdictOf(row) {
  if (!row || row.view.kind !== "selector") return "";
  const sel = selSpec(row);
  return window.padWbState?.verdictText(sel, toolOf(sel.tool_id), row.result) ?? row.result?.selector?.verdict_label ?? "";
}
function searchableRegions() {
  return current ? current.order.map((id) => {
    const row = current.rows.get(id);
    return { ...row.view, name: row.name, tool_title: row.view.kind === "selector" ? toolOf(row.view.selector?.tool_id)?.title ?? "" : undefined, verdict_text: verdictOf(row) || undefined, editable: row.view.editable !== false && (row.view.kind !== "text" || canonOf(row) !== null) };
  }) : [];
}
// ---- 값 칩 놓기(보드 3단계, board/calc_card.js) ----
// el 이 가리키는 곳이 참조 글자를 받을 칸인가: 수식 영역(줄 어디든)·셀렉터 영역의 입력 칸·영역 밖 글 입력 칸(작업대 조건식 등). 아니면 null.
// 반환 {row?, input?, mark}: mark 는 놓을 자리를 비추는 요소.
function refTarget(el) {
  if (!current?.board || !el?.closest) return null;
  const rowEl = el.closest("[data-region-id]");
  const row = rowEl && current.rows.get(rowEl.dataset.regionId);
  const input = el.closest("textarea, input");
  const textual = !!input && !input.readOnly && !input.disabled && (input.tagName === "TEXTAREA" || ["text", "search", ""].includes(input.getAttribute("type") ?? ""));
  if (row) {
    // 셀렉터 영역: 입력 핀 칸, 또는 작업대 패널(.wb-panel)의 글 칸(조건식 등 — 입력 이벤트로 작업대가 확정한다)
    if (row.mode === "sel") return textual && (row.pins.some((p) => p.input === input) || input.closest(".wb-panel")) ? { row, input, mark: input } : null;
    return row.view.kind === "math" && row.materialized !== false && row.view.editable !== false ? { row, mark: rowEl } : null;
  }
  return textual && !input.closest(".bd-search, .bd-pop, .bd-view") ? { input, mark: input } : null;
}
// 참조 글자 text 를 칸의 커서 자리에 끼운다(칸이 글 입력칸이면 글로, 수식칸이면 LaTeX 로). 끼운 뒤 영역은 바로 확정한다(수식 영역) — 칩 하나 = 되돌리기 한 번.
function insertRef(t, text) {
  const K = window.padBoardCalc;
  if (!t || !K) return false;
  const put = (input) => {
    input.focus({ preventScroll: true });
    const r = K.spliceText(input.value, input.selectionStart, input.selectionEnd, text);
    // 브라우저 되돌리기(Ctrl+Z)에 남도록 바뀐 가운데만 insertText 로 넣는다(결함 찾기 2회차 3). 안 되면 값을 바로 바꾸고 input 이벤트를 올린다.
    const old = input.value;
    let a = 0;
    while (a < old.length && a < r.value.length && old[a] === r.value[a]) a += 1;
    let b = 0;
    while (b < old.length - a && b < r.value.length - a && old[old.length - 1 - b] === r.value[r.value.length - 1 - b]) b += 1;
    let typed = false;
    if (old !== r.value && document.activeElement === input && typeof input.setSelectionRange === "function" && typeof document.execCommand === "function") { // 초점이 못 간 칸(숨은 핀 칸)에 execCommand 를 부르면 다른 칸에 들어간다
      input.setSelectionRange(a, old.length - b);
      try { typed = document.execCommand("insertText", false, r.value.slice(a, r.value.length - b)) && input.value === r.value; } catch { typed = false; }
    }
    if (!typed) {
      input.value = r.value;
      input.dispatchEvent(new Event("input", { bubbles: true })); // 손으로 친 것과 같은 길(확정 예약·줄 높이)
    }
    input.setSelectionRange?.(r.caret, r.caret);
  };
  if (t.input) { put(t.input); return true; }
  const row = t.row;
  if (!row || row.mode === "text" || row.mode === "keep") return false;
  if (row.mode === "field" && row.field?.isConnected && typeof row.field.executeCommand === "function") {
    row.field.focus();
    row.field.executeCommand(["insert", K.refLatex(text)]);
    commit(row);
    return true;
  }
  if (row.mode === "static") { // 쉬는 수식: 원문 칸으로 열어 끝에 글을 넣고 커서를 그 뒤에 둔다(커서 자리가 없다). 확정은 사람이 한다 — 바로 확정하면 `F_b * 2 actuator1.x` 같은
    go(row, "raw"); // 생략 곱이 말없이 식을 바꾼다(보드 3단계 결함 찾기 1회차 2). 확정(포커스를 옮기거나 Enter)하면 arrange 가 정적 수식으로 돌려놓는다
    const v = row.input.value;
    row.input.value = v && !/[\s(]$/.test(v) ? `${v} ` : v;
    put(row.input);
    row.chipOpened = true; // Esc 가 열기 전 원문으로 되돌리고 닫는다(결함 찾기 2회차 3). 칸을 떠나면 내려간다
    return true;
  }
  put(row.input);
  commit(row);
  return true;
}
window.padRefDrop = { target: refTarget, insert: insertRef }; // 화면 시험이 칸 찾기·끼우기를 직접 부른다(끌기로 못 닿는 숨은 칸)
// 새 줄의 입력칸으로 간다(계산 카드 '＋ 줄' 뒤)
function focusLine(id) {
  const row = current?.rows.get(id);
  if (!row || row.materialized === false) return;
  if (row.mode === "static") openField(row);
  else editor(row)?.focus?.({ preventScroll: true });
}
function focusRegion(id) {
  const row = window.padRevealRegion(id);
  if (!row) return;
  row.el.scrollIntoView?.({ block: "nearest" });
  // 먼 영역은 이동 직후 다른 영역이 실체화되며(메모 띠 등) 높이가 바뀌어 화면 밖으로 밀릴 수 있다 — 20프레임(약 0.3초) 동안 밖이면 다시 굴린다.
  let frames = 0;
  const settle = () => {
    const r = row.el.isConnected && row.el.getBoundingClientRect();
    if (!r || ++frames > 20) return;
    if (r.bottom <= 0 || r.top >= innerHeight) row.el.scrollIntoView?.({ block: "nearest" });
    requestAnimationFrame(settle);
  };
  requestAnimationFrame(settle);
  if (row.mode === "static") openField(row);
  else if (editor(row)) editor(row).focus();
  else { row.el.tabIndex = -1; row.el.focus(); }
}
// sense(R0747): ErgoDesigner 탭 안에서만(껍데기 `ergo_sense_doc`) — 단독판·모델 없음·오류는 null 이라 뜻 줄이 안 보인다
const senseDoc = typeof window.__ergo?.invoke === "function" ? async (q, units) => { const r = await window.__ergo.invoke("ergo_sense_doc", { q, units, limit: 20 }); return r && r.status === "ok" && Array.isArray(r.hits) ? r.hits : null; } : null;
findUI = window.padFind?.create({ document, getRegions: searchableRegions, flush, apply: edit, reveal: (id) => window.padRevealRegion(id), focusRegion, say, sense: senseDoc });
// 영역 메모·태그(x5): 영역 밑 띠와 대화상자. 저장은 기존 편집 대기열의 set_metadata op 하나(되돌리기·다시 하기·저널은 Rust 몫).
// 띠는 nameRows 가 부르는 sync 가 그린다. 본문 해석(canonOf)은 메모와 무관해 getRegions 는 View 와 이름만 준다.
memoUI = window.padMemo?.create({
  document, host: $("regions"),
  getRegions: () => (current ? current.order.map((id) => ({ ...current.rows.get(id).view, name: current.rows.get(id).name })) : []),
  getDocumentId: () => current?.id,
  reveal: (id, options) => window.padRevealRegion(id, options),
  flush, say,
  saveMetadata: (id, next) => edit({ op: "set_metadata", region: id, tags: next.tags, memo: next.memo }),
});
function openDocumentPanel(action, event) {
  event?.stopPropagation(); // frame의 메뉴 닫기 타이머가 새 패널의 초점을 빼앗지 않게 한다
  if (!$("add-pop").hidden) { $("add-open").click(); frame.restoreRibbonFocus($("add-open")); }
  run(action);
}
if (hosted) for (const a of ["title", "aria-label"]) $("find-open").setAttribute(a, ($("find-open").getAttribute(a) || "").replace("Ctrl+K", "Ctrl+F")); // 탭 안에서는 Ctrl+K 가 껍데기 명령 팔레트라 찾기 단추 안내도 Ctrl+F(결함 찾기 10)
if (findUI) $("find-open").onclick = (e) => openDocumentPanel(() => $("find-bar").hidden ? findUI.open() : findUI.close(), e);
// 껍데기 명령 팔레트(R0746 나3): 리본 단추를 명령으로 알리고(이름표 = 단추 id), 고르면 그 단추를 누른다. 없거나 꺼진 단추는 목록에서 뺀다.
const PALETTE_BUTTONS = ["new", "open", "save", "undo", "redo", "add-open", "find-open", "styles-open", "docopts-open", "background-settings", "page", "pdf", "close"];
window.__ergoCommands = () => PALETTE_BUTTONS.flatMap((id) => {
  const b = $(id);
  if (!b || b.disabled || b.hidden) return [];
  const m = (b.title || "").match(/^(.*?)(?:\s*\(([^)]*)\))?(?:\s+—.*)?$/);
  return [{ id: id === "background-settings" ? "settings" : id, title: (m?.[1] || b.title || id).trim(), key: hosted && id === "find-open" ? "Ctrl+F" : m?.[2] || undefined }];
});
// 이름표 `settings` 는 껍데기 설정 탭의 문(R0746 나2)이 쓰는 고정 이름 — 패드는 [배경 설정]이 설정이다
window.__ergoRun = (id) => { const bid = id === "settings" ? "background-settings" : id; const b = PALETTE_BUTTONS.includes(bid) && $(bid); if (b && !b.disabled) b.click(); };
document.addEventListener("keydown", (e) => {
  if (isImeKeyEvent(e) || questions || !current) return;
  const mod = e.ctrlKey || e.metaKey, key = e.key.toLowerCase();
  if (mod && !e.altKey && !e.shiftKey && (key === "k" || (key === "f" && hosted))) { // 탭 안에서는 Ctrl+K 를 껍데기 명령 팔레트가 가져가므로 문서 안 찾기는 Ctrl+F(R0746 나3)
    e.preventDefault(); e.stopPropagation(); openDocumentPanel(() => findUI?.open());
  } else if (mod && e.altKey && !e.shiftKey && key === "y") { // [AI 제안] X4 Ctrl+Alt+Y 스타일 관리자(메뉴를 숨겨도)
    e.preventDefault(); e.stopPropagation();
    openDocumentPanel(openStyles);
  } else if (mod && e.altKey && !e.shiftKey && key === "d") { // [AI 제안] Ctrl+Alt+D 문서 설정
    e.preventDefault(); e.stopPropagation();
    openDocumentPanel(openDocOpts);
  }
}, true);

// 수식칸 LaTeX → 패드 글(Rust). 못 바꾸면 빨간 밑줄과 오류 글을 남기고 예외로 확정을 멈춘다(칸의 입력은 그대로).
// 바꾼 글이 이미 Rust 판과 같으면 보낼 것이 없다(null).
async function setSourceOf(row, latex) {
  let source;
  try {
    source = await invoke("doc_latex_to_text", { latex });
  } catch (e) {
    mark(row, String(e));
    throw e;
  }
  if (source === row.view.source) {
    row.base = latex; // 이 칸 값은 이미 Rust 판과 같다
    return null;
  }
  return { op: { op: "set_source", region: row.view.id, source } };
}

// 편집기의 미확정 글을 확정 op 하나로 보낸다. 글 입력칸은 글 그대로, 수식칸은 LaTeX 를 글로 바꾼 뒤.
function commit(row) {
  const ed = editor(row);
  if (!ed) return;
  const text = ed.value;
  clearTimeout(row.timer); // 예약된 확정(셀렉터 입력칸·판 메모)이 있으면 지금 보내는 것이 그것이다
  row.timer = null;
  if (row.mode === "sel") dim(row);
  // 대기 중인 확정이 있으면 Rust 판은 마지막으로 보낸 글로 갈 길이라 그 글과만 비교한다.
  if (text === (row.inflight ? row.sent : same(row))) {
    if (row.mode === "text" && !row.inflight) ed.resetHistory(); // 보낼 것이 없어도(쳤다 지워 같아진 글) 내부 undo 는 비운다
    if (row.mode === "sel") {
      // 쳤다 되돌려 Rust 로 가는 글과 같아졌다: 고친 칸이 아니다. 대기 중이면 마지막 확정이 이 글을 대신 싣는다.
      if (row.inflight) row.lastAck.vers = selVers(row);
      else for (const p of row.pins) if (!p.bad) p.edited = false;
    }
    return;
  }
  row.sent = text;
  row.inflight += 1;
  dim(row);
  if (row.mode === "text") ed.closeHistory?.(); // 계약 시험의 가짜 편집기에는 없다 — 있을 때만
  const ack = { row, text };
  if (row.mode === "sel") {
    ack.vers = selVers(row);
    row.lastAck = ack;
  }
  kindDef(row.view).commit(row, text, ack);
}

// 떠나기 전 한 길: 모든 편집기의 미확정 글을 확정 op 로 보내고 결과를 기다린다. 하나라도 문서에 못 닿았으면 false(입력 글·오류는 그대로).
async function flush() {
  hoverUI?.cancel();
  const doc = current;
  if (!doc) return true;
  if (boardUI?.active && !(await boardUI.flushPending())) return false;
  for (const row of doc.rows.values()) {
    const flushKind = kindDef(row.view)?.flush;
    if (flushKind && await flushKind(row) === false) return false;
    commit(row);
  }
  await session.idle();
  return current !== doc || [...doc.rows.values()].every((row) => !pending(row));
}

// '원문 보기' 전환: 미확정 글을 먼저 확정하고(못 하면 그대로 둔다) 편집기를 바꾼다.
async function toggleRaw(row) {
  commit(row);
  await session.idle();
  if (pending(row)) return;
  row.pinRaw = !row.pinRaw;
  if (!row.pinRaw) return arrange(row);
  go(row, "raw");
  row.input.focus();
}

function move(row, dir) {
  if (boardUI?.active && boardUI.moveLine(row.view.id, dir)) return; // 판: 카드 안 줄 순서만 바꾼다(board_patch regions, 보드 3단계)
  const sib = current.order.filter((id) => current.rows.get(id).view.section === row.view.section);
  const i = sib.indexOf(row.view.id);
  if (dir < 0 ? i <= 0 : i >= sib.length - 1) return;
  edit({ op: "move_region", region: row.view.id, after: dir < 0 ? (sib[i - 2] ?? null) : sib[i + 1] });
}

// 응답을 기다리는 동안 또 누르면 '마지막으로 보낸 값의 반대'를 보낸다(row.sentFlip: 보낸 값·미응답 수).
function flip(row, key, op) {
  const s = (row.sentFlip ??= {})[key] ??= { n: 0, val: false };
  s.val = !(s.n ? s.val : row.view[key]);
  s.n++;
  edit(op(s.val)).finally(() => s.n--);
}

$("regions").addEventListener("click", (e) => {
  const row = owner.get(e.target);
  if (!row) return;
  const id = row.view.id;
  if (e.target.className === "up") move(row, -1);
  else if (e.target.className === "down") move(row, 1);
  else if (e.target.className === "add") edit({ op: "insert_region", after: id });
  else if (e.target.className === "del") edit({ op: "delete_region", region: id });
  else if (e.target.className === "raw") toggleRaw(row);
  else if (e.target.className === "steps") { if (!boardUI?.stepsPress(id)) flip(row, "show_steps", (on) => ({ op: "set_show_steps", region: id, on })); } // 판: 접어 둔 대입값이면 펴기만(껐던 줄이면 켜기와 한 묶음)
  else if (e.target.className === "capture") { const doc = current; flush().then((ok) => ok && current === doc && rust("calc_capture", { region: id }, undefined, doc?.id)); } // 누른 문서만 고정(확정을 기다리는 사이 탭이 바뀌면 부르지 않는다). 미확정 입력의 확정이 실패하면 고정하지 않고 그 오류를 둔다
  else if (e.target.className === "xlsx") xlsx?.exportRegion(id);
  else if (e.target.className === "resfmt") openRegionFormat(id);
  else if (e.target.className === "csv") xlsx?.exportCsv(id);
  else if (e.target.className === "hidekw") flip(row, "hide_keywords", (on) => ({ op: "set_hide_keywords", region: id, on }));
  else if (e.target.className === "link") copyRegionLink(row);
  else if (e.target.className === "hubtask") createHubTask(row);
  else if (e.target.className === "explain") window.padExplain?.set(!explainOn());
});

// 캡처 단계로 듣는다: 수식칸(MathLive)이 자기 Enter·Esc 처리로 이벤트를 삼키기 전에 받는다.
$("regions").addEventListener(
  "keydown",
  (e) => {
    const row = owner.get(e.target);
    if (row && row.mode === "sel") {
      // 셀렉터 입력칸: Enter 는 150 ms 를 기다리지 않고 바로 확정한다(한글 조합 중 Enter 는 글자 확정). Esc 는 하는 일이 없다.
      if (e.key === "Enter" && !isImeKeyEvent(e) && inEditor(row, e.target)) {
        e.preventDefault();
        commit(row);
        // 글 칸의 Enter = 확정 + 다음 보이는 칸(감사 2612 지적 13, 표는 줄 우선 차례). 고르기 칸(select)은 Enter 가 목록을 여닫는 데 쓰여 옮기지 않는다.
        const at = row.pinOrder ? row.pinOrder.findIndex((p) => p.input === e.target) : -1;
        if (at >= 0 && e.target.tagName !== "SELECT" && !e.shiftKey) {
          const next = row.pinOrder.slice(at + 1).find((p) => !p.off && !p.label.hidden && !p.input.hidden && !p.bad && (row.calcPins.includes(p) ? !row.selCalc.hidden : !row.selForm.hidden));
          if (next) next.input.focus();
        }
      }
      return;
    }
    if (row?.chipOpened && row.mode === "raw" && e.target === row.input && e.key === "Escape" && !isImeKeyEvent(e)) {
      // 값 칩으로 정적 줄을 연 원문 칸의 Esc = 확정하지 않고 열기 전 원문으로 되돌리고 닫는다
      e.preventDefault();
      e.stopPropagation();
      row.input.value = row.view.source;
      row.input.blur(); // 떠날 때 값이 Rust 판과 같아 확정할 것이 없고, arrange 가 정적 수식으로 돌려놓는다
      return;
    }
    if (!row || editor(row) !== e.target || row.mode === "text") return; // 글 영역의 Enter·Esc 는 편집기 몫
    // 한글 조합 중 Enter 는 글자 확정이라 편집 확정이 아니다. Shift+Enter 는 줄바꿈.
    const enter = e.key === "Enter" && !e.shiftKey && !isImeKeyEvent(e);
    const esc = e.key === "Escape" && row.mode === "field";
    if (!enter && !esc) return;
    e.preventDefault();
    e.stopPropagation();
    if (esc && row.field.className === "bad" && !row.inflight) {
      // 변환 실패를 보여 준 뒤 값이 그대로일 때(고치면 input 이 밑줄을 지운다)만 버린다: 오류를 보고 고른 버림이라 말없는 손실이 아니다.
      go(row, typeof row.view.latex === "string" ? "field" : "raw");
      arrange(row);
      return;
    }
    commit(row); // Esc 도 Enter 처럼 확정하고 닫는다
    if (row.mode === "field") e.target.blur(); // 수식칸은 확정과 함께 닫힌다(응답이 오면 정적 렌더로)
  },
  true,
);

$("regions").addEventListener("focusout", (e) => {
  // 글 영역 안 인라인 수식칸이 내는 focusout 도 그 글 영역의 것이다. 칸이 이 이벤트 안에서 떼여도 남는 composedPath 로 찾는다(closest 는 뗀 뒤라 못 찾는다).
  const host = (e.composedPath?.() ?? []).find((n) => n.classList?.contains("ProseMirror")) ?? e.target;
  const row = owner.get(host);
  if (row && row.mode === "sel") {
    if (inEditor(row, host)) {
      commit(row); // 입력칸을 떠나면 예약을 기다리지 않고 확정한다
      const p = row.pins.find((x) => x.input === host);
      if (p && !p.edited) setPinText(host, selTextOf(row, p.pin)); // 치는 중 남겨 둔 글("28")을 문서 글("28 MPa")로 맞춘다. 확정 대기 중이면 응답이 맞춘다
    }
    return;
  }
  // relatedTarget === host(또는 그 안): 수식칸 안쪽(메뉴 단추 등)·글 영역 안 인라인 수식칸으로 옮겨 간 것이라 떠난 게 아니다.
  if (row && editor(row) === host && e.relatedTarget !== host && !host.contains?.(e.relatedTarget)) {
    row.chipOpened = false;
    commit(row);
    arrange(row);
  }
});

// 마지막으로 누르거나 포커스한 영역을 기억해 두었다가 넣기 메뉴·csv·xlsx 가져오기가 그 아래에 넣는다.
const choose = (e) => {
  const id = e.target?.closest?.("[data-region-id]")?.dataset?.regionId;
  if (id && current) current.chosen = id;
};
$("regions").addEventListener("pointerdown", choose);

$("regions").addEventListener("focusin", (e) => {
  choose(e);
  const row = owner.get(e.target);
  if (row && row.stat === e.target && row.mode === "static") openField(row);
});

// 판 화면의 글(메모) 영역: 칠 때마다 확정하지 않고, 멈춘 뒤 BOARD_SAVE_MS 에 확정한다(그 뒤 자동 저장) — 포커스를 떠나지 않아도 저장된다(결함 찾기 1회차 2).
// 문서 화면은 그대로(떠날 때 확정). 한글 조합 중에는 확정하지 않고 다시 기다린다(확정이 편집기 상태를 바꿔 조합을 끊지 않게).
let composing = false;
$("regions").addEventListener("compositionstart", () => { composing = true; });
$("regions").addEventListener("compositionend", () => { composing = false; });
function boardTextSoon(row) {
  clearTimeout(row.timer);
  row.timer = setTimeout(function fire() {
    if (composing) { row.timer = setTimeout(fire, BOARD_SAVE_MS); return; }
    row.timer = null;
    if (current?.rows.get(row.view.id) === row && editor(row)) commit(row);
    boardStatus();
  }, BOARD_SAVE_MS);
  boardStatus();
}
// 이벤트가 난 판 메모 행: 글 편집기 자신이거나 그 안 인라인 수식칸(math-field — 그림자 DOM 이라 composedPath 로 찾는다, 결함 찾기 2회차 3)
const boardTextRow = (e) => {
  if (!current?.board) return null;
  const host = (e.composedPath?.() ?? []).find((n) => n.classList?.contains("ProseMirror")) ?? e.target;
  const row = owner.get(host);
  return row && row.mode === "text" && row.text === host ? row : null;
};
$("regions").addEventListener("keyup", (e) => { // 글자를 넣지 않는 편집(굵게 등 단축키)은 input 이 없다
  const row = boardTextRow(e);
  if (row && !row.timer && pending(row)) boardTextSoon(row);
});

$("regions").addEventListener("input", (e) => {
  const memo = boardTextRow(e);
  if (memo) boardTextSoon(memo);
  const row = owner.get(e.target);
  if (!row) return;
  if (row.input === e.target) fitRows(row);
  else if (row.field === e.target) mark(row, "");
  else if (row.mode === "sel" && inEditor(row, e.target)) {
    const p = row.pins.find((x) => x.input === e.target);
    if (p) {
      p.ver += 1;
      p.edited = true;
    }
    scheduleSel(row);
    layoutSel(row); // show_when 기준 칸을 바꾸면 딸린 칸이 바로 나타나고 숨는다(확정을 기다리지 않는다)
  }
});

// 글을 치는 요소인가: textarea·글 input·contenteditable(체크·단추 같은 input 은 아니다)
const typingIn = (el) => !!el && (el.isContentEditable || /^textarea$/i.test(el.tagName) || (/^input$/i.test(el.tagName) && !/^(checkbox|radio|button|submit|reset|range|color|file|image|hidden)$/i.test(el.type || "")));

// Ctrl+Z/Y: 포커스한 편집기에 확정 안 된 글이 있으면 편집기 자체(글 입력칸은 브라우저, 수식칸은 MathLive)가, 없으면 Rust 스택이 되돌린다(design-plan 8.6).
// 캡처 단계에서 받아 Rust 로 보낼 때는 전파를 끊는다: 수식칸 안쪽 스택이 같은 키로 한 번 더 되돌리지 않게.
document.addEventListener(
  "keydown",
  (e) => {
    if (!(e.ctrlKey || e.metaKey) || !current || questions) return; // 질문에 답하기 전에는 뒤 문서를 바꾸지 않는다
    if (window.padCalcShell?.live()) return; // 계산 창이 떠 있으면 되돌리기는 계산의 것(calc/shell.js)
    const k = e.key.toLowerCase();
    const undo = k === "z" && !e.shiftKey;
    if (!undo && k !== "y" && !(k === "z" && e.shiftKey)) return;
    const active = document.activeElement;
    if (window.padPanel?.textUndoOwned(active)) return; // 작업대·책 창의 확정 안 된 입력칸 글은 칸이 되돌린다
    const row = owner.get(active);
    const own = row && inEditor(row, active); // 영역 편집기: 확정 안 된 글이 있으면 편집기, 없으면 Rust 스택(design-plan 8.6)
    // 그 밖의 글 치는 요소(찾기·라이브러리 찾기·시트·표·그림 입력칸 등)는 브라우저 기본 되돌리기 — 목록이 아니라 요소 모양으로 가린다(결함 찾기 1회차 3)
    if (!own && typingIn(active)) return;
    if (own && pending(row)) return;
    if (!row && document.activeElement?.closest?.(".ProseMirror")) return; // 글 영역 안 인라인 수식칸(MathLive)이 자기 스택으로 되돌린다
    e.preventDefault();
    e.stopPropagation();
    step(undo ? "doc_undo" : "doc_redo");
  },
  true,
);

// 용지 방향 단추: 지금 문서의 방향을 맞바꾸는 문서 편집 하나(되돌리기 기록에 들어가고 저장 안 함 표시가 켜진다).
$("page").onclick = () => current && edit({ op: "set_page", orientation: current.page?.orientation === "landscape" ? "portrait" : "landscape" });
$("undo").onclick = () => step("doc_undo");
$("redo").onclick = () => step("doc_redo");

const packSuperseded = new Map(); // 팩 이름 → 이 실행 중 가져오기로 대신한 팩들(팩 목록 표의 '대신한 팩' 칸 — pack_list 응답에는 없다)
// 팩 가져오기 결과 하나를 마무리한다: 도구 목록 다시 받기 → 한 줄 알림 → 파일마다 한 줄인 결과 판. 취소(null)는 아무 일도 없다.
async function packBatchDone(r) {
  if (!r) return;
  if (r.error) return say(String(r.error), true);
  const c = r.counts || {};
  if (!(r.lines || []).length) return say(r.empty ? "이 폴더에 .odpack 팩 파일이 없습니다" : "넣을 팩 파일이 없습니다", true);
  if (c.installed || c.removed) {
    useTools(await invoke("selector_tools"));
    await loadMechInfo();
  }
  for (const l of r.lines) if (l.status === "installed" && Array.isArray(l.superseded) && l.superseded.length) packSuperseded.set(l.name, l.superseded);
  const parts = [`팩 ${c.installed || 0}개를 넣었습니다`];
  if (c.failed) parts.push(`${c.failed}개는 넣지 못했습니다`);
  if (c.removed) parts.push(`옛 팩 ${c.removed}개를 뺐습니다`);
  say(parts.join(" · "), c.failed ? "warn" : "ok");
  if (window.padWbLists?.openPackResult) {
    window.padPanel?.closeAll("replace");
    window.padWbLists.openPackResult({ document, result: r, returnFocus: $("pack-import") });
  }
}
// 띠의 팩 가져오기: 파일을 여러 개 골라 한 번에 넣는다. 파일 고르기·서명 확인은 Rust 몫이고 경로는 웹으로 오가지 않는다. 취소는 null.
const importPacks = (mode) => run(async () => packBatchDone(await invoke("pack_import_many", { mode })));
$("pack-import").onclick = () => importPacks("files");
// 창에 끌어다 놓은 팩(단독판): 확인·설치는 Rust 가 하고 끝나면 결과가 알림으로 온다.
listen("pack-import-done", (e) => packBatchDone(e.payload).catch((err) => say(String(err), true))).catch((e) => say(String(e), true));
// 띠의 팩 목록: 팩마다 한 줄 + 칸 고르기. 고른 팩은 [고른 것 빼기] 한 번 + 한 번 더 확인으로 이름만 Rust 로 보내 한꺼번에 뺀다(질문 창 길은 한 팩씩).
$("pack-list").onclick = () =>
  run(async () => {
    const packs = await invoke("pack_list");
    if (window.padWbLists) { // 표 판(R0716 ②-C): 목록이 비었어도 같은 판에서 안내한다. 옛 질문 창 길은 이 모듈이 없는 시험 부팅에만 남는다.
      window.padPanel?.closeAll("replace");
      window.padWbLists.openPacks({ document, packs, superseded: packSuperseded, returnFocus: $("pack-list"),
        importFiles: () => importPacks("files"), importFolder: () => importPacks("folder"),
        remove: async (names) => {
          await invoke("pack_remove_many", { names });
          useTools(await invoke("selector_tools"), { keepPanel: true });
          await loadMechInfo();
          return invoke("pack_list");
        } });
      return;
    }
    const dialog = { returnFocus: $("pack-list"), expandedBy: $("pack-list") };
    if (!packs.length) return void (await ask("넣은 팩이 없습니다. 띠의 팩 가져오기 단추로 .odpack 파일을 넣으세요.", ["닫기"], dialog));
    const title = (p) => p.title || p.name;
    const line = (p) => `${title(p)} ${p.version} · ${Array.isArray(p.tools) ? p.tools.length : p.tools}개 계산 항목 · ${p.state}${p.signer ? ` · ${p.signer}` : ""}`;
    const pick = await ask(packs.map(line).join("\n"), [...packs.map((p) => `${title(p)} 지우기`), "닫기"], { ...dialog, stacked: true, indexed: true, focusIndex: packs.length });
    const p = packs[pick];
    if (!p || (await ask(`${title(p)} 팩을 지울까요? 이 팩의 계산 항목을 쓴 영역은 '지원 안 함'이 됩니다.`, ["지우기", "취소"], { ...dialog, focusIndex: 1 })) !== "지우기") return;
    await invoke("pack_remove", { name: p.name });
    useTools(await invoke("selector_tools"));
    await loadMechInfo();
    say(`${title(p)} 팩을 지웠습니다`, "ok");
  });

// 작업대·책 창(R0716 ②-C, workbench/*.js): 작업대 절이 있는 도구의 셀렉터 영역은 고르는 일을 겹침 판에 넘기고 문서에는 증빙만 남긴다. 판 모듈이 없으면(시험용 가짜 DOM) 이 절은 아무것도 하지 않는다.
const wbOn = (row) => !!window.padWbState?.specOf(toolOf(selSpec(row).tool_id));
// 작업대 도구도 문서 영역·판 카드에 입력칸을 바로 둔다 — 계산·조회 도구(감사 2612 지적 7, [사용자 2026-12-20] '카드에 입력칸')와 고르기 도구(R0752 2차, [사용자 2026-12-20] '입력칸은 늘 보이기').
// 고르기 도구의 형번 고르기·조건·후보 표는 작업대에만 있고(증빙 줄·'바꾸기'가 그 길), 칸 값은 작업대와 같은 입력 핀이다. 고르기 도구의 칸은 작업대가 보이는 묶음 것만(syncPins).
const wbPick = (row) => window.padWbState?.specOf(toolOf(selSpec(row).tool_id))?.kind === "pick";
const wbBookOn = (row) => !!window.padWbBook?.partOfTool(selSpec(row).tool_id) && !!toolOf(selSpec(row).tool_id);
const wbEvidenceOf = (row, tool, result) => (window.padWbEvidence && wbOn(row) ? window.padWbState.evidenceOf(selSpec(row), tool, result) : null);
const wbCtx = () => ({
  document, selView, invoke,
  tools: () => toolList,
  docId: () => current?.id ?? null,
  hasDoc: () => !!current,
  order: () => current?.order ?? [],
  region: (id) => current?.rows.get(id) ?? null,
  focusOf: (id) => current?.rows.get(id)?.el ?? null,
  edit: (op) => edit(op),
  insertAt: () => (current ? insertAt() : {}),
  setChosen: (id) => { if (current) current.chosen = id; },
  onDocChange: (f) => (wbDocListeners.add(f), () => wbDocListeners.delete(f)),
  helpers: { choiceText, unitSuffix, placeholder: selPlaceholder },
  // 계산·조회 도구 작업대(workbench/tool_view.js): 영역의 마지막 결과(오류 글은 화면 글로)와 도구의 구조 그림.
  math: window.padMath,
  resultOf: (id) => {
    const r = current?.rows.get(id)?.result;
    return r && r.error ? { ...r, error: errorText(id, r) } : r ?? null;
  },
  figure: (toolId) => invoke("selector_figure", { tool: toolId }).then(asFigure),
  // 부품 넣기에서 문서 없이 도구를 골랐다(감사 지적 19): 새 문서 단추와 같은 길(새 판)로 열고 열렸는지 돌려준다.
  newDoc: async () => { if (!(await away())) return false; show(await invoke("doc_new", { board: true })); return !!current; },
});
function wbOpenParts(returnFocus) {
  if (!window.padWbParts) return; // 문서가 없어도 연다 — 도구를 고르면 새 판을 만들어 넣는다(감사 지적 19, 판이 안내한다)
  window.padWbParts.openParts(wbCtx(), { returnFocus: returnFocus || $("add-open") });
}
function wbOpenBook(returnFocus, region = null) {
  if (!window.padWbBook) return; // 설계북은 문서 없이도 연다(R0746 가6) — 넣기·적용만 문서가 있어야 하고 판이 알아서 끈다
  window.padWbBook.open(wbCtx(), { returnFocus: returnFocus || $("add-open"), start: region ? { region } : null });
}
function wbOpenWorkbench(id, returnFocus) {
  if (!window.padWbParts || !current) return;
  window.padWbParts.openWorkbench(wbCtx(), id, { returnFocus: returnFocus || current.rows.get(id)?.el || null });
}
$("parts-open").onclick = () => run(() => wbOpenParts());
$("book-open").onclick = () => run(() => wbOpenBook());
// 교재 판(교재 팩 S2, books/book_panel.js): 설치된 BOOK 팩의 교재를 읽는 겹침 판. 설계북은 '찾아보는 카드', 교재는 '읽고 만지는 책'. 문서가 없어도 연다(읽기만 한다).
const bookTheme = () => (document.documentElement.getAttribute("data-theme") === "light" ? "light" : "dark");
const bookAccent = () => { const a = getComputedStyle(document.documentElement).getPropertyValue("--acc-mid").trim(); return /^#[0-9a-fA-F]{6}$/.test(a) ? a : null; };
// edit·insertAt·hasDoc 은 [인용](books/cite_dialog.js)이 문서에 인용 영역을 넣는 길 — 부품 넣기와 같은 자리 규칙(고른 영역 아래)·같은 편집 대기열이라 되돌리기 한 번이다. `at` = {start: "<팩>/<책>/<장>", anchor} ([교재에서 열기]).
function openBooks(returnFocus, at = null) {
  if (!window.padBooks) return;
  window.padBooks.open({ document, invoke, theme: bookTheme, accent: bookAccent, openPacks: () => $("pack-list").click(), importPack: () => $("pack-import").click(), edit: (op) => edit(op), insertAt: () => (current ? insertAt() : {}), hasDoc: () => !!current }, { returnFocus: returnFocus || $("add-open"), start: at?.start ?? null, anchor: at?.anchor ?? null });
}
// 인용 영역(regions/cite.js)이 교재 판정·열기를 부르는 길: 판정은 읽기 전용 명령 하나(book_status), 열기는 이 판.
window.padCite?.connect({ status: (args) => invoke("book_status", args), open: (at, from) => run(() => openBooks(from, at)) });
$("books-open").onclick = () => run(() => openBooks());
// 계산기 팩(R0768, calc/shell.js): 문서 없이도 연다. 계산은 파일로 저장되고 다시 열면 마지막 계산이 열린다. 메뉴는 팩에 든 화면 목록으로 만든다 — 앱은 어떤 계산기가 있는지 모른다.
// 문서의 카드(regions/calcdoc.js)와 잇는 길은 open() 의 ctx 셋: insertToDoc(payload) · updateInDoc(regionId, payload) · linkedRegion. 영역 하나를 넣거나 갱신하면 되돌리기 한 번이다.
const calcLink = new Map(); // 계산기 도구 id → {docId, regionId}: 다른 계산기의 카드를 넣어도 앞 계산기의 연결은 남는다
const calcRow = (regionId) => { const row = current?.rows.get(regionId); return row && row.view.kind === "calcdoc" ? row : null; };
/** 화면 목록을 받아 메뉴를 그린다(시작할 때와 팩이 바뀔 때). */
async function loadCalcScreens() {
  const got = await invoke("calc_screens").catch(() => null);
  calcScreens = Array.isArray(got?.screens) ? got.screens : [];
  for (const old of calcButtons) old.remove();
  const rows = [...calcScreens, ...toolList.filter((t) => isCalcTool(t.id) && !screenOf(t.id)).map((t) => ({ tool: t.id, title: t.title }))];
  calcButtons = rows.map(({ tool, title }) => {
    const b = mk("button", "mi");
    b.setAttribute("role", "menuitem");
    b.dataset.calcTool = tool;
    b.innerHTML = '<svg class="i" aria-hidden="true"><use href="#i-sel"/></svg>';
    b.append(mk("span", "lb", `${title}…`));
    b.onclick = () => run(() => openCalc({ tool }));
    return b;
  });
  $("books-open").after(...calcButtons);
}
/** 화면이 준 카드·계산서 조각에 앱이 적을 것(제목·계산기 이름·팩 판·때)을 붙인 `calcdoc` 영역. 모양과 크기는 Rust 가 본다. */
function calcSpec(p) {
  const screen = screenOf(p.tool);
  // 그림은 정화한 것을 문서에 넣는다 — 화면·인쇄·내보내기가 같은 그림을 쓴다
  const clean = (pieces) => pieces.map((x) => {
    if (x?.k !== "fig") return x;
    const svg = window.padBookState.sanitizeSvg(x.svg, undefined, 200 * 1024); // 상한은 Rust calcdoc.rs MAX_SVG 와 같다
    if (!svg) throw new Error("계산기가 준 그림을 문서에 넣을 수 없습니다");
    return { ...x, svg };
  });
  const now = new Date(), two = (n) => String(n).padStart(2, "0");
  return {
    v: 1, title: p.title, label: p.label, source: { tool: p.tool, calc_id: p.calcId, format: p.format, state: p.state }, card: clean(p.card), report: clean(p.report),
    pack: screen ? `${screen.pack} ${screen.version}` : "",
    saved_at: `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${two(now.getHours())}:${two(now.getMinutes())}`,
  };
}
// 넣기·갱신은 단추를 누른 순간의 문서(payload.docId)에만 쓴다. 답을 기다리는 사이 문서가 바뀌었으면 쓰지 않고 알린다(계산 창은 이미 닫혔을 수 있다).
function calcMoved(payload, not) {
  if (!current) return { ok: false, error: "열린 문서가 없습니다" };
  if (current.id === payload.docId) return null;
  const error = `문서가 바뀌어 ${not} 않았습니다`;
  say(error, true);
  return { ok: false, error };
}
async function calcInsert(payload) {
  const moved = calcMoved(payload, "넣지");
  if (moved) return moved;
  const doc = current;
  const before = new Set(doc.order);
  if (!(await edit({ op: "insert_region", kind: "calcdoc", spec: calcSpec(payload), ...insertAt() }))) return { ok: false, error: "문서에 넣지 못했습니다" };
  const regionId = doc.order.find((id) => !before.has(id)) ?? null;
  if (regionId) calcLink.set(payload.tool, { docId: doc.id, regionId });
  else calcLink.delete(payload.tool);
  return { ok: true, regionId, docId: doc.id };
}
async function calcUpdate(regionId, payload) {
  const moved = calcMoved(payload, "갱신하지");
  if (moved) return moved;
  const row = calcRow(regionId);
  if (!row) return { ok: false, error: "문서에 그 카드가 없습니다" };
  const was = window.padCalcDoc.linkInfo(regionId, row.view.spec);
  if (was.calcId !== payload.linkCalcId || was.tool !== payload.tool) return { ok: false, error: "그 자리의 카드가 다른 계산의 것이라 갱신하지 않았습니다" };
  const docId = current.id;
  if (!(await edit({ op: "kind", kind: "calcdoc", region: regionId, spec: calcSpec(payload) }))) return { ok: false, error: "카드를 갱신하지 못했습니다" };
  calcLink.set(payload.tool, { docId, regionId });
  return { ok: true, regionId };
}
/** regionId 를 주면 그 카드의 계산을 그 계산기로 연다(파일과 문서의 내용이 다르면 창이 묻는다). 아니면 tool 의 계산기. */
function openCalc({ tool, regionId = null, returnFocus = null } = {}) {
  const from = regionId ? calcRow(regionId) : null;
  const of = from ? from.view.spec?.source?.tool : tool;
  const screen = screenOf(of);
  if (!screen) return void say(toolOf(of) ? "이 계산기의 팩이 옛 판입니다 — 팩을 새 판으로 바꾸세요" : "이 계산기의 팩이 없습니다 — 팩을 가져온 뒤 다시 열어 주세요(문서의 내용은 그대로입니다)", true);
  if (from) calcLink.set(of, { docId: current.id, regionId });
  const link = calcLink.get(of);
  const row = link && current?.id === link.docId ? calcRow(link.regionId) : null;
  const linked = row?.view.spec?.source?.tool === of ? row : null; // 다른 계산기의 카드는 잇지 않는다
  window.padCalcShell?.open({
    document, invoke, screen, returnFocus: returnFocus || $("add-open"), fromRegion: !!from, docId: () => current?.id ?? null,
    insertToDoc: calcInsert, updateInDoc: calcUpdate, onUnlink: () => { calcLink.delete(of); }, notify: (text) => say(text, "warn"),
    linkedRegion: linked ? { ...window.padCalcDoc.linkInfo(link.regionId, linked.view.spec), docId: current.id } : null,
  });
}
window.padCalcDoc?.connect({ open: (regionId, from) => run(() => openCalc({ regionId, returnFocus: from })) });
document.addEventListener("keydown", (e) => { // Ctrl+Alt+J 교재 판(Ctrl+Alt+P·B 옆, K 는 글 영역의 글 스타일 고르기라 J). 판이 이미 떠 있으면 판이 키를 쓴다.
  if (isImeKeyEvent(e) || questions || window.padPanel?.isOpen()) return;
  if ((e.ctrlKey || e.metaKey) && e.altKey && !e.shiftKey && e.key.toLowerCase() === "j") { e.preventDefault(); e.stopPropagation(); const from = document.activeElement && document.activeElement !== document.body ? document.activeElement : null; run(() => openBooks(from)); } // 닫으면 누르기 전 초점으로 돌아간다
}, true);
// 단축키: Ctrl+Alt+P 부품 넣기 · Ctrl+Alt+B 설계북 · 작업대 도구의 셀렉터 영역에서 Enter 로 작업대, 설계북 영역에서 Enter 로 책에서 열기(입력칸 안 글 치기는 건드리지 않는다).
document.addEventListener("keydown", (e) => {
  if (isImeKeyEvent(e) || questions || !current) return;
  const active = document.activeElement;
  const hit = [...current.rows.values()].find((r) => r.mode === "sel" && (wbOn(r) || wbBookOn(r)) && r.el.contains(active));
  const act = window.padWbState?.shortcutOf(e, { hasDoc: true, panelOpen: !!window.padPanel?.isOpen(), inSelectorRegion: !!hit, inTextField: !!active?.matches?.("input,textarea,select,[contenteditable=true]") || active?.tagName === "BUTTON" });
  if (!act) return;
  e.preventDefault(); e.stopPropagation();
  if (act === "parts") wbOpenParts(); else if (act === "book") wbOpenBook(); else if (wbOn(hit)) wbOpenWorkbench(hit.view.id, active); else wbOpenBook(active, hit.view.id);
}, true);

// 앱 안 질문(OS 대화상자 아님). 한 번에 하나씩 보인다.
let asking = Promise.resolve();
let questions = 0; // 아직 답 안 한 질문 수
// ErgoDesigner 안(탭)에서는 설정이 껍데기 설정 탭 한 틀에 모였다(R0746 나2 2단계) — 이 단추는 그 탭의 패드 갈래를 여는 문만 남는다. 단독판은 아래 대화상자 그대로.
$("background-settings").onclick = hosted ? () => window.__ergo?.report?.("settings_open") : (event) => openDocumentPanel(async () => {
  const colorRow = window.padAppColor?.row(); // 앱 대표색(R0660): 고르면 바로 저장되는 줄이라 저장·취소와 별개
  const settings = window.padBackground.bgSettings(colorRow, window.padExplain?.row()); // 팩 결과 설명 줄(R0749)도 고르면 바로 저장되는 줄 // 대표색 줄 아래가 저작권 표시 글 한 줄(R0670)
  try {
    const answer = await ask("배경 설정", ["저장", "취소"], { content: settings.el, returnFocus: $("background-settings"), expandedBy: $("background-settings") });
    if (answer === "저장") settings.save();
    else settings.revert();
  } catch (e) { settings.revert(); throw e; }
}, event);
// 스타일 관리자(W7-10 X4·X4b): 문서의 meta.styles 를 set_styles 편집 하나로 쓴다(되돌리기·저널·저장이 같은 길).
function openStyles() {
  if (!padStyles) return;
  if (!current) return say("문서를 연 뒤에 스타일을 고칠 수 있습니다", true);
  const m = padStyles.manager(document, styleModel);
  return run(async () => {
    const answer = await ask("스타일 관리자", ["저장", "취소"], { content: m.el, returnFocus: $("styles-open"), expandedBy: $("styles-open") });
    if (answer !== "저장") return;
    const raw = m.save();
    if (raw !== styleRaw) await edit({ op: "set_styles", styles: raw }); // 응답의 meta_styles 가 patch 에서 화면을 맞춘다
  });
}
$("styles-open").onclick = (event) => openDocumentPanel(openStyles, event);
// 문서 설정(결과 서식·단위계·TOL/CTOL·머리글/바닥글): 바뀐 칸마다 편집 하나. 응답이 새 결과 글·settings 를 실어 화면이 바로 맞춰진다.
// 저장은 batch 편집 하나(한 번에 적용·되돌리기 한 칸)이고, 앞 저장의 응답이 오기 전에는 대화상자를 열지 않는다(docopts.js flow).
const docOptsFlow = padDocOpts?.flow({
  document, edit,
  settings: () => current?.settings,
  docId: () => current?.id ?? null,
  ask: (content, region) => region
    ? ask(`결과 서식 — ${current?.rows.get(region)?.name ?? region}`, ["저장", "취소"], { content, returnFocus: current?.rows.get(region)?.tools?.querySelector(".resfmt") })
    : ask("문서 설정", ["저장", "취소"], { content, returnFocus: $("docopts-open"), expandedBy: $("docopts-open") }),
});
function openRegionFormat(region) {
  if (!docOptsFlow) return;
  return run(async () => {
    if (await docOptsFlow(region) === "stale") say("문서가 바뀌어 결과 서식을 저장하지 않았습니다", true);
  });
}
function openDocOpts() {
  if (!docOptsFlow) return;
  return run(async () => {
    const r = await docOptsFlow();
    if (r === "no-doc") say("문서를 연 뒤에 문서 설정을 고칠 수 있습니다", true);
    else if (r === "stale") say("문서가 바뀌어 문서 설정을 저장하지 않았습니다", true);
  });
}
$("docopts-open").onclick = (event) => openDocumentPanel(openDocOpts, event);
function ask(text, labels, { stacked = false, returnFocus = null, indexed = false, focusIndex = 0, content = null, expandedBy = null } = {}) {
  questions += 1;
  revealForQuit();
  asking = asking.then(
    () =>
      new Promise((resolve) => {
        const previous = returnFocus || (document.activeElement?.closest?.(".menu") ? $("add-open") : document.activeElement);
        frame?.hideMenus?.(false); // 질문보다 위의 메뉴를 닫되, 돌아갈 초점은 위에서 보존한다
        window.padMotion?.settle($("ask")); // 앞 질문이 나가는 중이면 지금 끝낸다
        const finish = (index) => {
          // 나감(R0721): 숨김·내용 떼기는 페이드가 끝난 뒤 — 이어지는 다음 질문은 시작 때 settle 로 먼저 끝낸다.
          const away = () => {
            $("ask").hidden = true;
            content?.remove();
            if (content) $("ask").setAttribute("role", "alertdialog");
          };
          if (window.padMotion) window.padMotion.leave($("ask"), away); else away();
          expandedBy?.setAttribute("aria-expanded", "false");
          document.removeEventListener("keydown", keydown, true);
          document.removeEventListener("focusin", keepFocus, true);
          $("ask").onpointerdown = null;
          questions -= 1;
          // 더 보기에서 연 질문은 숨긴 원래 단추 대신 보이는 메뉴 단추로 돌아간다.
          if (previous?.hidden && previous.className === "ribbon-btn") $("ribbon-more").focus();
          else previous?.focus();
          resolve(indexed ? index : labels[index]);
        };
        $("ask-text").textContent = text;
        expandedBy?.setAttribute("aria-expanded", "true");
        if (content) {
          $("ask").setAttribute("role", "dialog");
          content.tabIndex = -1; // 안내·틈을 눌러도 기본 포인터 초점이 BODY로 빠지지 않게 한다
          $("ask-text").after(content);
        }
        const buttons = labels.map((label, index) => {
          const b = document.createElement("button");
          b.textContent = label;
          b.className = index === focusIndex ? "primary" : "";
          b.onclick = () => finish(index);
          return b;
        });
        $("ask-buttons").replaceChildren(...buttons);
        $("ask-buttons").className = stacked ? "stacked" : "";
        const focusables = () => content && padDocOpts ? padDocOpts.tabStops(content, buttons) : buttons;
        const keydown = (e) => {
          e.stopPropagation();
          const i = buttons.indexOf(document.activeElement);
          if (e.key === "Escape" && !isImeKeyEvent(e)) {
            e.preventDefault();
            if (["닫기", "취소"].includes(labels.at(-1))) finish(labels.length - 1); // 복구 질문의 '버림'은 Esc 로 고르지 않는다
          } else if (e.key === "Tab") {
            e.preventDefault();
            const list = focusables(), at = list.indexOf(document.activeElement);
            list[at < 0 ? (content ? 0 : focusIndex) : (at + (e.shiftKey ? -1 : 1) + list.length) % list.length].focus();
          } else if (!content && e.key === "Enter" && i < 0 && !isImeKeyEvent(e)) {
            e.preventDefault();
            finish(focusIndex);
          } else if (!content && i < 0 && !(e.ctrlKey || e.metaKey)) {
            e.preventDefault();
            buttons[focusIndex].focus();
          }
        };
        document.addEventListener("keydown", keydown, true);
        const keepFocus = (e) => {
          if (!$("ask").contains(e.target)) buttons[focusIndex].focus();
        };
        document.addEventListener("focusin", keepFocus, true);
        $("ask").onpointerdown = (e) => {
          if (buttons.includes(e.target)) return;
          if (content?.contains(e.target) && e.target.closest?.("input:not(:disabled), select:not(:disabled), button")) return; // 입력만 기본 초점 허용
          if (e.target.closest?.(".box")) {
            $("ask-text").tabIndex = -1;
            $("ask-text").focus(); // 기본 드래그 선택은 허용하고 초점은 질문 안에 둔다
          } else {
            e.preventDefault();
            buttons[focusIndex].focus();
          }
        };
        $("ask").hidden = false;
        buttons[focusIndex].focus({ preventScroll: Boolean(content) }); // 창보다 긴 설정 대화상자는 맨 위부터 보인다
      }),
  );
  return asking;
}

// 버림으로 답한 문서와 그때의 rev: 같은 이동 안에서 leave() 가 다시 불려도(복구 질문) 같은 질문을 되풀이하지 않는다. 이동(run)이 끝나면 지운다.
let discarded = null;

async function run(job) {
  try {
    await job();
  } catch (e) {
    say(String(e), true);
  } finally {
    discarded = null;
  }
}

function closeDoc(id) {
  window.padPanel?.closeAll("doc");
  if (id === MYSEL_ID) return Promise.resolve(); // 내 선정기 탭은 Rust 쪽 문서가 없다
  return enqueue(async () => {
    try {
      await invoke("doc_close", { id });
    } catch (e) {
      say(String(e), true);
    }
  });
}

// 저장·PDF 중인 문서는 그 일이 모두 끝난 뒤에 닫는다.
const hold = (id) => busy.set(id, (busy.get(id) || 0) + 1);
function release(id) {
  const n = busy.get(id) - 1;
  if (n) return busy.set(id, n);
  busy.delete(id);
  if (retired.delete(id)) closeDoc(id);
}
function retire(id) {
  if (busy.has(id)) retired.add(id);
  else closeDoc(id);
}

// 쓰기. Rust 가 "changed_on_disk" 로 거절하면(다른 프로그램이 파일을 바꿨다) 덮어쓰기/다른 이름으로 저장/취소를 묻는다 — 기본(Enter·Esc)은 취소.
// 취소·대화상자 취소는 null: 저장하지 않은 것이라 닫기·끝내기 흐름도 멈춘다.
async function writeDoc(id, known, picked, board = false) {
  let asNew = !known, path = picked, force = false;
  for (;;) {
    try {
      return await (asNew ? invoke("doc_save_as", { id, path }) : invoke("doc_save", { id, force }));
    } catch (e) {
      const changed = /^(?:Error: )?changed_on_disk:\s*(.*)$/s.exec(String(e)); // Tauri 는 글자 그대로, Error 로 감싸 오는 길도 있다
      if (!changed) throw e;
      const choice = await ask(`${changed[1]}. 어떻게 할까요?`, ["덮어쓰기", "다른 이름으로 저장", "취소"], { focusIndex: 2 });
      if (choice === "취소") return null;
      if (choice === "덮어쓰기") [asNew, force] = [false, true];
      else {
        path = await save(board);
        if (!path) return null;
        asNew = true;
      }
    }
  }
}

async function saveDoc() {
  const doc = current; // 확정을 기다리는 사이 탭이 바뀌어도 누른 문서를 저장한다
  if (!doc || !(await flush())) return false; // 입력 중인 글을 먼저 확정해 Rust 에 닿게 한다(Ctrl+S 는 포커스를 옮기지 않는다)
  // 대화상자를 기다리는 동안 current 가 바뀔 수 있어 먼저 붙잡는다.
  const { id, path: known } = doc;
  hold(id);
  try {
    const board = !!doc.board;
    const path = known || (await save(board));
    if (!path) return false;
    const summary = await writeDoc(id, known, path, board);
    if (!summary) return false;
    boardAuto.stopped.delete(id); // 바깥 변경을 사용자가 풀었다(덮어쓰기·다른 이름) — 판 자동 저장을 다시 켠다
    boardAuto.notes.delete(id);
    if (current && current.id === id) {
      Object.assign(current, { path: summary.path, title: summary.title, dirty: summary.dirty, can_undo: summary.can_undo, can_redo: summary.can_redo });
      if (summary.seq > current.seq) current.seq = summary.seq;
      paintHeader();
      say((summary.warnings || []).join("\n"), "warn");
    }
    return true;
  } finally {
    release(id);
  }
}

// 문서 내보내기(W7-8): 탭 메뉴의 형식 하나 → 저장 대화상자(그 형식 확장자) → doc_export. 문서·저장 상태는 안 바뀐다. 덮어쓰기 확인은 저장 대화상자가 했다.
// Rust 가 거절하면(계산 안 한 편집·경로 범위 등) 그 글이 그대로 `run` 의 오류 줄에 나온다.
const EXPORT_FORMATS = { docx: "Word 문서(docx)", tex: "LaTeX(tex)", md: "Markdown(md)", html: "웹 문서(html)", odpadz: "묶음(.odpadz)", odboardz: "묶음(.odboardz)" };
async function exportDocAs(tabId, wanted) {
  if (!EXPORT_FORMATS[wanted] || !(await switchTo(tabId))) return;
  const doc = current;
  // 판 파일의 묶음은 .odboardz, 옛 계산서는 .odpadz — 어느 쪽으로 눌렀어도 문서 종류에 맞춘다(Rust 도 짝이 틀리면 거절한다).
  const format = doc?.board && wanted === "odpadz" ? "odboardz" : wanted;
  if (!doc || !(await (format === "odboardz" ? flushBoard() : flush()))) return; // 묶음은 저장된 판 파일을 담는다 — 판은 먼저 저장한다
  const { id } = doc;
  hold(id);
  try {
    const path = await invoke("dialog_pick", { filter: EXPORT_FORMATS[format], exts: [format], saving: true });
    if (!path) return;
    const r = await invoke("doc_export", { id, format, path, ...(explainOn() ? {} : { explain: false }) }); // 팩 결과 설명 숨김(R0749)이면 내보내기도 따른다 — 기본(보임)은 인수가 없다
    const skipped = r.skipped?.length ? ` (옮기지 못한 영역 ${r.skipped.length}개는 안내 글로 남김)` : "";
    say(`${EXPORT_FORMATS[format]}로 내보냈습니다: ${r.path}${skipped}${r.notice ? ` — ${r.notice}` : ""}`, r.notice ? true : "ok");
  } finally {
    release(id);
  }
}

// 지금 문서를 떠나도 되는가: 저장 안 한 변경이 있으면 저장/버림/취소를 묻는다. 버림은 문서를 실제로 닫을 때 반영된다.
// 기다리는 사이 문서가 바뀌면 처음부터 다시 판정한다.
async function leave() {
  for (;;) {
    const c = current;
    if (!(await flush())) return false;
    if (current !== c) continue;
    if (!c || !c.dirty) return true;
    // 판은 저장 질문을 하지 않는다(자동 저장, 결함 찾기 1회차 7): 바로 저장하고, 못 했을 때만(바깥 변경·파일 없어짐·저장 자리 없음) 아래 질문으로 간다.
    if (c.board && (await boardSaveNow(c)) && current === c && !c.dirty) return true;
    if (current !== c) continue;
    if (discarded && discarded.doc === c && discarded.rev === c.rev) return true; // 이 이동에서 이미 버림으로 답했고 그 뒤 변경이 없다
    const choice = await ask(`${c.path || "저장 안 한 새 계산서"} 에 저장 안 한 변경이 있습니다.`, ["저장", "버림", "취소"]);
    if (choice === "취소") return false;
    if (current === c) {
      if (choice === "버림") discarded = { doc: c, rev: c.rev };
      return choice === "버림" || saveDoc();
    }
  }
}

// 다른 문서로 가거나 새 문서를 열기 전: 탭이 있으면 현재 문서는 닫히지 않으므로 편집 확정만 하면 되고, 없으면(문서 하나 화면) 저장 여부까지 묻는다.
// 판은 탭에 남아도 떠나기 전에 저장한다(flushBoard).
const away = () => (frame ? flushBoard() : leave());

async function askRecover(q) {
  const what = q.broken ? `편집 저널을 읽을 수 없습니다 (${q.broken})` : (q.applied > 0 ? `저장 안 한 편집 ${q.applied}개가 남아 있습니다` : "저장 안 한 편집이 남아 있습니다");
  const extra = q.warnings && q.warnings.length ? `\n${q.warnings.join("\n")}` : "";
  const choice = await ask(`${q.path || "저장 안 한 새 계산서"}: ${what}. 복구할까요?${extra}`, ["복구", "버림"]);
  if (!(await away())) return; // 질문 중 앞 문서가 바뀌었으면 먼저 그것을 묻는다(저널은 그대로)
  const result = await invoke(choice === "복구" ? "doc_recover" : "doc_discard", { journal: q.journal });
  if (result) await arrive(result);
}

// 열기가 돌려준 것은 문서 요약이거나 복구 질문이다.
const arrive = (result) => (result.recover ? askRecover(result.recover) : show(result));

// 포함 영역의 '문서 열기'(x12b): 지금 문서를 떠나도 되면 그 영역이 가리키는 .odpad 를 새로 연다(경로 검사는 Rust 가 한다).
// pending: 그려지기 전(다른 탭 문서·화면 밖 영역)에 온 원본 변경 알림(xrefPending)을 영역이 그려질 때 가져간다.
const xrefPending = new Map();
const includeHost = {
  open: async (row) => {
    if (await away()) await arrive(await invoke("include_open", { id: current.id, region: row.view.id }));
  },
  pending: (row) => {
    const key = `${row.docId}\u0000${row.view.id}`;
    const change = xrefPending.get(key) ?? null;
    xrefPending.delete(key);
    return change;
  },
};
window.padInclude?.connect(includeHost);

$("new").onclick = () =>
  run(async () => {
    if (await away()) show(await invoke("doc_new", { board: true })); // 5단계: 새 문서 = 새 판(저장 자리는 Ctrl+S 가 묻는다 — 판 머리 줄의 '＋ 새 판' 은 바로 묻는다)
  });

$("open").onclick = () =>
  run(async () => {
    // 응답은 경로 글, 폰에서 같은 내용의 문서가 이미 있어 그 문서를 연 것이면 `{path, notice}`(R0748 결함 찾기 8)
    const picked = await open();
    const path = picked && typeof picked === "object" ? picked.path : picked;
    if (!path) return;
    if (current && current.path === path) return say("이미 열려 있는 문서입니다", false);
    if (await away()) {
      await arrive(await invoke("doc_open", { path }));
      if (picked.notice) say(picked.notice, false);
    }
  });

$("save").onclick = () => run(saveDoc);

// PDF 내보내기: 확정 안 된 편집을 먼저 Rust 에 보내고, 저장 대화상자의 경로로 그 판을 인쇄한다(만드는 중 편집은 다음 PDF 에).
// 누르자마자 잠그고(확정·대화상자 대기 중 다시 눌러도 하나만), 저장처럼 hold 해 그 사이 다른 문서가 열려도 끝난 뒤에 닫는다.
async function exportPdf() {
  const doc = current;
  if (printing || !doc) return;
  printing = true;
  let slowPdf = null;
  hold(doc.id);
  paintHeader();
  try {
    if (!(await flush())) return;
    const path = await invoke("dialog_save_pdf", { id: doc.id });
    if (!path) return;
    // 만드는 중 표시는 1초 넘게 걸릴 때만(R0721): 알림은 한 번에 하나라 진행 글을 내면 끝 알림이 뒤로 밀린다 — 단추에 aria-busy 로 보인다.
    slowPdf = setTimeout(() => $("pdf").setAttribute("aria-busy", "true"), 1000);
    const t0 = perf?.now(); // 저장 대화상자 대기는 빼고 doc_print_pdf 만 잰다
    // 펼쳐 둔 3D 도식은 정지 그림(PNG)으로 같이 보낸다(접힌 것은 넣지 않는다). 지시선·치수 글은 정지 그림에 안 담긴다.
    const sceneImages = Object.create(null); // 영역 id 가 __proto__ 여도 제 칸이 되게
    for (const [region, row] of doc.rows) {
      const png = (await row.sel3d?.snapshotNow?.()) ?? row.sel3d?.snapshot() ?? null; // 미리 만든 그림이 없어도 지금 만든다. 접힌·읽는 중·오류 도식은 null 이라 들어가지 않는다
      if (png) sceneImages[region] = png;
    }
    await invoke("doc_print_pdf", { id: doc.id, path, ...(Object.keys(sceneImages).length ? { sceneImages } : {}), ...(explainOn() ? {} : { explain: false }) });
    say(`PDF 로 내보냈습니다: ${path}${perf && t0 !== undefined ? perf.pdfNote(t0) : ""}`, "ok"); // 시작 때 측정이 아직 안 켜졌으면 t0 가 없다
  } finally {
    printing = false;
    clearTimeout(slowPdf);
    $("pdf").removeAttribute("aria-busy");
    release(doc.id);
    paintHeader();
  }
}

$("pdf").onclick = () => run(exportPdf);

// 탭으로 간다: 지금 문서의 확정 안 된 편집을 Rust 에 보낸 뒤 그 문서의 요약을 다시 그린다(떠난 문서는 닫히지 않는다).
async function switchTo(id) {
  if (current?.id === id || (myselOn && id === MYSEL_ID)) return true;
  if (!(await flushBoard())) return false; // 떠나는 판은 1초를 기다리지 않고 지금 저장한다(결함 찾기 1회차 1)
  if (id === MYSEL_ID) return showMysel();
  await enqueue(async () => show(await invoke("doc_summary", { id }))); // 편집과 같은 대기열 — 늦은 편집과 요약의 순서가 뒤집히지 않는다
  return true;
}

// 지금 문서를 닫는다(저장 안 한 변경은 leave 가 묻는다). 탭이 있으면 탭을 없애고 이웃 문서를 보인다.
async function closeCurrent() {
  if (!(await leave())) return;
  if (myselOn) return (await ms.confirmLeave()) ? closeMysel() : undefined;
  if (!current) return;
  const next = frame?.untrack(current.id);
  emptyHold = !!next;
  try {
    clear();
    if (next) await switchTo(next);
  } finally {
    if (emptyHold) { emptyHold = false; paintHeader(); } // 이웃으로 못 넘어가 빈 화면이 되면 그제야 카드
  }
}

async function closeTab(id) {
  if (!(await switchTo(id))) return;
  await closeCurrent();
}

$("close").onclick = () => run(closeCurrent);

// 창을 닫기 전: 탭마다 차례로 보이며 저장 여부를 묻고(하나라도 취소하면 닫지 않는다), 모두 통과하면 문서를 모두 닫는다.
async function leaveAll() {
  if (!frame) return leave();
  for (const id of frame.ids()) {
    if (!(await switchTo(id)) || !(await leave())) return false;
  }
  return true;
}

// 닫기 직전 상태 저장이 실패하면 알리고 그래도 닫을지 묻는다(성공하면 묻지 않는다).
async function confirmStateSaved(activeId) {
  const err = await saveFrameState(activeId);
  if (!err) return true;
  return (await ask(`탭 모음·테마 상태를 저장하지 못했습니다: ${err}`, ["그래도 닫기", "취소"])) === "그래도 닫기";
}

// 창 닫기(X·Alt+F4·제목 줄 닫기 단추)는 앱을 끄지 않고 트레이로 숨긴다(사용자 2026-11-11, 본보기 ErgoNote ui/tray.js). 문서·저널은 그대로라 숨어 있어도 편집 내용이 살아 있다.
// 끝내기는 트레이 메뉴("tray-quit")로만: 지금까지의 닫기 흐름(저장 질문·탭 모음 저장·문서 닫기)을 끝까지 돈 뒤 창을 없애 앱이 끝난다. 질문에서 취소하면 앱이 남는다.
// Rust show_main 이 창을 다시 보이라고 할 때마다("app-activate") 세대 값이 오르고, 그 전에 시작한 숨기기·끝내기는 늦게 끝나도 그 요청을 뒤집지 않는다.
let trayGen = 0;
let trayWantsShown = false; // 마지막 요청이 보이기(app-activate)면 true, 숨기기(X)면 false
if (!hosted) listen("app-activate", () => {
  trayGen += 1;
  trayWantsShown = true;
});
async function quitApp() {
  if (windowClosing) return revealForQuit(); // 진행 중인 끝내기 질문·오류가 숨은 창에 있을 수 있다 — 새 흐름 없이 그 창을 보인다
  windowClosing = true;
  const gen = trayGen;
  try {
    const shown = current?.id; // 확인하려고 탭을 돌며 보이므로, 저장은 닫기 전에 보던 탭으로 한다
    if (!(await leaveAll())) return revealForQuit(); // 확정 실패 등으로 멈추면 이유가 숨은 창에 갇히지 않게
    if ((await window.padCalcShell?.flush()) === false) { say("저장하지 못한 계산이 있습니다 — 계산기를 열어 확인해 주세요", true); return revealForQuit(); }
    if (frame && !(await confirmStateSaved(frame.has(shown) ? shown : undefined))) return; // 탭 모음·테마는 닫기 직전 모습으로 남긴다
    if (gen !== trayGen) return; // 묻는 사이 사용자가 창을 다시 불렀다
    for (const id of frame ? frame.ids() : current ? [current.id] : []) await closeDoc(id); // 닫기 실패는 closeDoc 이 알리고, 저널은 남아 다음에 복구를 묻는다
    await appWindow.destroy();
  } catch (e) {
    return say(String(e), true); // 저장 실패: 창을 닫지 않아 다시 시도할 수 있다
  } finally {
    discarded = null;
    windowClosing = false;
  }
}
if (!hosted) listen("tray-quit", quitApp).catch((e) => say(String(e), true));
// ErgoDesigner 탭 안(R0714, ergo-shell 지적 11 · 결함 찾기 2회차 지적 5): 껍데기가 끝낼 때·업데이트 때 `window.__ergoQuit()` 를 불러 입력칸의 미확정 글을 확정 op 로 보내 저널에 남기게 하고, 결과를 `__ergo.report("quit_flush", {dirty, reason?})` 로 답한다
// (ErgoNote `initShellQuit` 과 같은 신호 — 단독판의 `tray-quit` → `quitApp` 이 하는 편집 확정 몫만. 저장 질문은 안 한다: 저장 안 한 문서는 저널로 다음에 복구를 묻는다). 확정 못 한 글이 있거나 편집 줄이 밀려 3초 안에 안 끝나면 dirty:true — 껍데기가 끝내지 않고 패드 탭을 보인다(web/shellquit.js).
if (hosted && typeof window.__ergo?.report === "function") {
  window.__ergoQuit = padShellQuit.create({ flush: async () => { const calc = await window.padCalcShell?.flush(); return (await flushBoard()) !== false && calc !== false; }, report: (kind, data) => window.__ergo.report(kind, data), say }); // 판은 저장까지(실패해도 편집은 저널에 남는다)
}
if (!hosted) appWindow
  .onCloseRequested(async (event) => {
    event.preventDefault(); // 닫지 않고 숨긴다
    const gen = trayGen;
    trayWantsShown = false;
    await appWindow.hide();
    if (gen !== trayGen && trayWantsShown) await appWindow.show(); // 숨기는 사이 창을 다시 불렀고 마지막 요청이 보이기다
    traySync();
  })
  .catch((e) => say(String(e), true));

// Rust 가 쌓아 둔 열기 결과(실행 인자·두 번째 실행·남은 저널 복구 질문)를 오래된 순으로 보인다. 겹쳐 돌지 않게 줄 세운다.
async function handle(item) {
  if (item.error) return say(String(item.error), true);
  if (item.opened && current && item.opened.id === current.id) {
    if (!item.region && !item.find) return hosted ? frame?.flashTab?.(current.id) : say("이미 열려 있는 문서입니다", false); // 탭 안에서는 껍데기가 이 탭을 보여 주므로 알림 글 대신 문서 탭을 잠깐 밝힌다(숨은 탭에 '놓친 알림' 으로 쌓이지 않게, R0746 가 2회차)
    if (item.region) flashRegion(item.region);
    return item.find && requestAnimationFrame(() => markFromLink(item.find, item.region));
  }
  if (!(await away())) {
    // 새로 열린(깨끗한) 문서는 닫는다(이미 탭에 있던 문서는 그대로). 복구 질문은 저널을 그대로 둔다.
    if (item.opened && !frame?.has(item.opened.id)) await closeDoc(item.opened.id);
    return;
  }
  if (item.opened) {
    show(item.opened);
    if (item.region || item.find) {
      requestAnimationFrame(() => { // 영역이 그려진 뒤(가상화로 실체화되는 사이)
        if (item.region) flashRegion(item.region);
        if (item.find) requestAnimationFrame(() => markFromLink(item.find, item.region));
      });
    }
  } else await askRecover(item.recover);
}

// ---- 창 틀 시작: 저장된 탭 모음·테마를 되살리고, 마지막에 열어 둔 문서 탭을 다시 연다 ----
// 탭 모음·테마는 앱 데이터 폴더의 ui-state.json 하나(Rust ui_state_*). 문서 파일(.odpad)은 건드리지 않는다. 경로 없는 새 문서는 저널 복구가 맡는다.
const STATE_DELAY_MS = 300;
let stateTimer = null;
// 저장하고 실패 글(성공이면 null)을 돌려준다. activeId 를 주면 그 탭을 현재 탭으로 남긴다.
function saveFrameState(activeId) {
  clearTimeout(stateTimer);
  stateTimer = null;
  return invoke("ui_state_save", { text: JSON.stringify(frame.snapshot(activeId)) }).then(() => null, (e) => String(e));
}
const scheduleFrameState = () => {
  clearTimeout(stateTimer);
  stateTimer = setTimeout(() => saveFrameState().then((err) => err && say(err, true)), STATE_DELAY_MS);
};

let startupNote = "";
let refusedAtStart = []; // 복원에서 거절 안내를 이미 보인 옛 문서 경로 — 같은 파일이 시작 인자로 또 와도 안내를 두 번 띄우지 않는다(결함 찾기 2회차)
async function restoreTabs() {
  const { tabs, active } = frame.restoreList();
  const failed = [], refused = [];
  let activeId = null;
  for (const t of tabs) {
    try {
      const r = await invoke("doc_open", { path: t.path });
      if (r.recover) {
        const before = current?.id;
        await run(() => askRecover(r.recover)); // 저널이 남은 문서는 평소처럼 복구를 묻는다
        if (current && current.id !== before && t.path === active) activeId = current.id; // 복구한 문서가 저장된 현재 탭이었다(경로 글자가 아니라 새로 열린 문서로 안다)
        continue;
      }
      frame.track({ id: r.id, path: r.path, title: r.title, dirty: !!r.dirty, restored: t.path });
      if (t.path === active) activeId = r.id;
    } catch (e) {
      failed.push(t.path);
      // 옛 .odpad·.mdproj 는 5단계부터 열지 않는다 — 왜 빠졌는지 Rust 의 거절 안내 글을 같이 보인다(결함 찾기 1회차 10)
      const why = /(옛 계산서\(\.odpad\)|노드 편집기 프로젝트\(\.mdproj\))[^\n]*$/.exec(String(e?.message ?? e));
      if (why) refusedAtStart.push(t.path);
      if (why && !refused.includes(why[0])) refused.push(why[0]);
    }
  }
  // 이어 열리는 문서의 경고가 지우지 않게 첫 열기 처리 뒤에 보인다(drain)
  if (failed.length) startupNote = `지난번에 열어 둔 문서 ${failed.length}개를 열지 못해 탭에서 뺐습니다:\n${failed.join("\n")}${refused.length ? `\n${refused.join("\n")}` : ""}`;
  const last = activeId ?? frame.ids().at(-1);
  // 선택 탭 = 본문 = 저장 대상을 하나로: 복구로 앞 탭이 이미 보이는 중이면 뒤 탭을 열 때마다 탭 줄의 선택만 따라가 본문과 어긋난다.
  if (!last) return;
  if (current?.id === last) paintHeader();
  else await run(() => switchTo(last));
}

async function startFrame() {
  frame.mount({ activate: (id) => run(() => switchTo(id)), closeTab: (id) => run(() => closeTab(id)), exportDoc: (id, format) => run(() => exportDocAs(id, format)), changed: scheduleFrameState });
  try {
    frame.load((await invoke("ui_state_load")) || "");
  } catch (e) {
    say(String(e), true); // 못 읽으면 빈 상태로 시작한다
  }
  await restoreTabs();
}

let draining = frame ? startFrame().catch((e) => say(String(e), true)) : Promise.resolve();
const drain = () =>
  (draining = draining.then(async () => {
    let ok = true; // 대기열을 못 가져오면 false
    try {
      for (const item of await invoke("doc_take_pending")) {
        if (item.error && /옛 계산서\(\.odpad\)|노드 편집기 프로젝트\(\.mdproj\)/.test(String(item.error)) && refusedAtStart.some((p) => String(item.error).includes(p.split(/[\\/]/).pop()))) continue; // 복원 안내가 이미 말했다
        await run(() => handle(item)); // 한 항목이 실패해도 다음 항목은 보인다
      }
    } catch (e) {
      say(String(e), true);
      ok = false;
    }
    if (startupNote) say(startupNote, true);
    startupNote = "";
    return ok;
  }));

// 외부 참조 원본 변경(이벤트 xref-changed {changes: [{id, region, state: "changed"|"error", message?}]}, W7-11): 그려진 그 영역의 종류 화면이 처리하고(기존 새로고침 길),
// 처리 못 한 것(다른 탭 문서·화면 밖 영역)은 영역이 그려질 때 가져가도록 적어 둔다(영역마다 마지막 것 하나, xrefPending).
listen("xref-changed", (e) => {
  for (const change of e.payload?.changes ?? []) {
    const row = current?.id === change.id ? current.rows.get(change.region) : null;
    if (!(row && row.materialized !== false && kindDef(row.view)?.xref?.(row, change))) xrefPending.set(`${change.id}\u0000${change.region}`, change);
  }
}).catch((e) => say(String(e), true));

// 구독이 끝난 뒤에 꺼낸다: 그 전에 온 요청은 Rust 대기열에 남아 있다. 이벤트는 "새 결과 있음" 알림일 뿐.
listen("doc-pending", drain)
  .catch((e) => say(String(e), true))
  .then(drain)
  .then(() => {
    startDone = true;
    paintHeader();
  });

// 묶인 셀렉터 엔진의 도구 목록은 시작 때 한 번. 못 받으면 빈 목록이라 '셀렉터 영역 넣기'만 꺼진 채 나머지는 그대로 쓴다.
invoke("selector_tools")
  .then(useTools)
  .catch(() => useTools([]));
loadMechInfo();
