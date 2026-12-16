// MathLive 패드 프로필: spikes/mathlive/index.html 의 확정판(docs/spikes/p0-mathlive.md 4·7절, grammar.md §8 계약 ①~⑥)을 옮겼다.
// app.js 는 window.padMath = { markup, field } 만 본다. MathLive 가 올라오지 않으면 padMath 를 만들지 않아 원문 입력칸만 쓴다.
(() => {
  const ML = window.MathLive;
  const Mathfield = window.MathfieldElement;
  if (!ML || !Mathfield) return;
  Mathfield.fontsDirectory = "vendor/mathlive/fonts";
  Mathfield.soundsDirectory = null; // 소리 파일을 동봉하지 않는다
  Mathfield.scientificNotationTemplate = "\\pnum{#1e#2}"; // 계약 ②: 1.5e3 은 철자 그대로

  // 사용자 매크로(grammar §8). \pidx 는 읽기만 하므로 표시 정의만 둔다.
  const MACROS = {
    pidx: { args: 2, def: "{#1}\\lbrack #2\\rbrack", captureSelection: false },
    ptr: { args: 1, def: "{#1}^{\\mathsf{T}}", captureSelection: false },
    pbeq: { args: 0, def: "\\mathrel{\\boldsymbol{=}}" },
    pto: { args: 0, def: "\\mathrel{\\mathrm{\\;to\\;}}" },
    pnum: { args: 1, def: "#1" },
  };
  const KEYS = [
    // MathLive 의 \coloneq 는 \mathop 이라 뒤의 그리스 단축이 안 걸린다 — \mathrel 로 감싼다(계약 ⑤).
    { key: "shift+[Semicolon]", command: ["insert", "\\mathrel{\\coloneq}"] },
    { key: "ctrl+[Equal]", command: ["insert", "\\pbeq"] },
    { key: "ctrl+shift+[Backquote]", command: ["insert", "\\equiv"] },
    { key: "ctrl+[Minus]", command: "moveToSubscript" },
    { key: "ctrl+shift+[KeyT]", command: ["insert", "\\ptr{#@}"] },
    { key: "alt+[KeyT]", command: ["insert", "\\pto"] },
  ];
  // 계약 ③: 이름을 깨는 기본 인라인 단축을 끈다.
  const DROPPED = ["xx", "max", "mm", "cm", "km", "kg", "ft", "inch", "mi", "and", "or", "not"];
  const INDEX = "\\left\\lbrack #0\\right\\rbrack"; // 계약 ①
  const OPERAND_BEFORE_END = /(\\coloneq\}?|\\equiv|=|[+\-*/(,]|\\cdot|\\pbeq|\\pto)$/;

  // Q-LBL ①: 아래 상태는 화면에만 둔다. field.value·latex_in·저장 op 에 꾸밈 명령을 넣지 않는다.
  // 7종·Ctrl+Q 출처: docs/features.md 및 Mathcad Prime 12 공식 도움말(2026-11-13 확인).
  // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_labels.html
  // [AI 제안] 토큰 배색·글꼴, 같은 칸에서 같은 이름에 같은 표시. 해소 종류를 추측하지 않는다.
  const labels = Object.freeze([
    { id: "automatic", name: "자동", style: "color:var(--text)" },
    { id: "variable", name: "변수", style: "color:var(--primary-ink);font-style:italic" },
    { id: "unit", name: "단위", style: "color:var(--primary);font-style:normal" },
    { id: "constant", name: "상수", style: "color:var(--ok-ink);font-style:italic" },
    { id: "function", name: "함수", style: "color:var(--primary-ink);font-family:var(--font)" },
    { id: "system", name: "시스템", style: "color:var(--warn-ink);font-family:var(--font-mono)" },
    { id: "keyword", name: "키워드", style: "color:var(--text-muted);font-family:var(--font-mono);font-weight:bold" },
  ]);
  // 키 출처: grammar.md §8·§9, features.md 수식 편집 절. 새 조합은 proposed 로 구분한다.
  const shortcuts = Object.freeze([
    { keys: ":", name: "정의 :=" }, { keys: "=", name: "평가" },
    { keys: "Ctrl+=", name: "불 등호" }, { keys: "Ctrl+Shift+`", name: "전역 정의" },
    { keys: "Ctrl+-", name: "이름 아래첨자" }, { keys: "[ / ]", name: "행렬·인덱스 / 괄호 밖" },
    { keys: "Ctrl+Shift+T", name: "전치" }, { keys: "Alt+T", name: "단위 환산" },
    { keys: "sqrt / pi / omega", name: "MathLive 인라인 단축" },
    { keys: "Home / End", name: "식 처음 / 끝" }, { keys: "Enter", name: "확정" },
    { keys: "Ctrl+Q", name: "선택한 이름 라벨 순환(표시만)" },
    { keys: "Ctrl+Shift+Enter", name: "연산자 줄나눔 표시 전환", proposed: true },
    { keys: "Ctrl+Shift+C", name: "Word 수식으로 복사", proposed: true },
  ]);
  const fields = new WeakMap();
  const render = (latex) => ML.convertLatexToMarkup(latex, { macros: MACROS });

  // [AI 제안] 최상위 이항 +·−·곱셈 앞에서 나눈다. 괄호·분수·배열 내부와 단항 부호는 온전히 둔다.
  // LaTeX 조각의 배열만 돌려준다. 원문에 개행이나 새 연산자를 삽입하지 않는다.
  function lineParts(latex) {
    const parts = [];
    let start = 0, depth = 0, env = 0, operand = false;
    for (let i = 0; i < latex.length;) {
      const rest = latex.slice(i);
      const cmd = /^\\([a-zA-Z]+|.)/.exec(rest);
      if (cmd) {
        const name = cmd[1];
        if (name === "left" || name === "right") {
          depth += name === "left" ? 1 : -1;
          i += cmd[0].length;
          while (/\s/.test(latex[i] || "") && i < latex.length) i++;
          const delimiter = /^\\(?:[a-zA-Z]+|.)/.exec(latex.slice(i));
          i += delimiter ? delimiter[0].length : 1;
          operand = name === "right";
          continue;
        }
        const group = /^\\(begin|end)\{[^}]+\}/.exec(rest);
        if (group) { env += group[1] === "begin" ? 1 : -1; i += group[0].length; operand = true; continue; }
        if (["lbrack", "lbrace", "lparen"].includes(name)) depth++;
        else if (["rbrack", "rbrace", "rparen"].includes(name)) depth--;
        if (!depth && !env && operand && ["cdot", "times"].includes(name)) {
          parts.push(latex.slice(start, i)); start = i; operand = false;
        } else if (!["left", "right", ",", ":", ";", "!", " "].includes(name)) operand = true;
        i += cmd[0].length; continue;
      }
      const c = latex[i];
      if ("{([".includes(c)) depth++;
      else if ("})]".includes(c)) depth--;
      else if (!depth && !env && (c === "+" || c === "-") && operand && latex.slice(i + 1).trim()) {
        parts.push(latex.slice(start, i)); start = i; operand = false;
      } else if (!/\s/.test(c)) operand = !"+-*/=,:^".includes(c);
      i++;
    }
    parts.push(latex.slice(start));
    return parts;
  }

  // 한 이름 전체만 꾸민다. 명령 이름·문자열·숫자 철자 안쪽은 건드리지 않는다.
  // \class 는 조판용 사본에만 들어가며 MathLive 값으로 돌아가지 않는다.
  const NAMED_COMMANDS = "alpha|beta|gamma|delta|epsilon|varepsilon|zeta|eta|theta|vartheta|iota|kappa|lambda|mu|nu|xi|pi|varpi|rho|varrho|sigma|varsigma|tau|upsilon|phi|varphi|chi|psi|omega|Gamma|Delta|Theta|Lambda|Xi|Pi|Sigma|Upsilon|Phi|Psi|Omega|sin|cos|tan|cot|sec|csc|arcsin|arccos|arctan|sinh|cosh|tanh|coth|ln|lg|log|exp|det";
  const NAME = new RegExp(`^(?:[\\p{L}\\p{Nl}][\\p{L}\\p{N}′]*|\\\\(?:${NAMED_COMMANDS})(?![a-zA-Z])\\s*)+(?:_(?:\\{[^{}]*\\}|[\\p{L}\\p{N}]+)[\\p{L}\\p{N}′]*)*`, "u");
  const nameKey = (name) => name.replace(/\s+/g, "");
  function decorate(latex, kinds) {
    let out = "";
    const wrap = (s, key) => Object.hasOwn(kinds, key) ? `\\class{pad-label-${kinds[key]}}{${s}}` : s;
    for (let i = 0; i < latex.length;) {
      const rest = latex.slice(i);
      const literal = /^\\(?:text|pnum)\{/.exec(rest);
      if (literal) {
        let end = i + literal[0].length, depth = 1;
        for (; end < latex.length && depth; end++) {
          if (latex[end] === "\\") { end++; continue; }
          if (latex[end] === "{") depth++;
          if (latex[end] === "}") depth--;
        }
        out += latex.slice(i, end); i = end; continue;
      }
      const name = NAME.exec(rest);
      if (name) { out += wrap(name[0], nameKey(name[0])); i += name[0].length; continue; }
      const cmd = /^\\(?:[a-zA-Z]+|.)/.exec(rest);
      if (cmd) { out += cmd[0]; i += cmd[0].length; }
      else { out += latex[i]; i++; }
    }
    return out;
  }
  function markup(latex, display = {}) {
    const kinds = display.labels || {};
    for (const kind of Object.values(kinds)) if (!labels.some((l) => l.id === kind)) throw new Error("목록 밖 라벨");
    if (!display.wrap && !Object.keys(kinds).length) return render(latex);
    const draw = (part) => {
      let html = render(decorate(part, kinds));
      // MathLive 가 만든 HTML 에만 고정 스타일을 더한다(CSP 는 style 속성을 허용, style 요소는 금지).
      for (const label of labels) html = html.replace(new RegExp(`class="([^"]*\\bpad-label-${label.id}\\b[^"]*)"`, "g"),
        `class="$1" style="${label.style}" title="${label.name} (표시만)"`);
      return html;
    };
    if (!display.wrap) return draw(latex);
    return lineParts(latex).map((part) => `<span class="pad-math-line" style="display:block">${draw(part)}</span>`).join("");
  }

  // Word/Microsoft 365 공식 형식(문서 갱신 2026-11-10, 확인 2026-11-13):
  // https://learn.microsoft.com/en-us/office/math/mathml#clipboard-support
  // 네이티브 MathML / MathML Presentation 은 UTF-16LE 등록 형식이다. 웹 MIME 을 그 형식으로 가장하지 않는다.
  // 같은 문서 #mathml-in-html-import 에 따라 text/html 의 <math> 로 전달하고 text/plain 은 패드 원문을 보존한다.
  // MathLive 0.111.4 의 getValue('math-ml') 은 \ptr{M} 같은 매크로를 빈 값으로 내므로
  // 클립보드 사본만 latex-expanded → MathML 로 조판한다. grammar §8 대로 파서·저장에는 f.value(매크로 유지)만 보낸다.
  async function copyWord(f) {
    const state = fields.get(f);
    const latex = f.value;
    const source = state?.getSource ? await state.getSource(latex) :
      await window.__TAURI__.core.invoke("doc_latex_to_text", { latex });
    if (f.value !== latex) throw new Error("복사 중 식이 바뀌었습니다. 다시 복사하세요");
    // 같은 판은 \mathrel{…} 전체도 버린다(관계 '='·정의 ':='·환산 'to', smoke 43).
    // 관계 분류용 포장만 풀고 중괄호·피연산자는 보존한다. 이 사본은 파서로 보내지 않는다.
    // \coloneq 도 빠지지만 같은 판의 리터럴 ≔ 는 <mo>≔</mo> 로 나온다.
    // 명령 토큰 단위로 바꿔 긴 명령 이름·이스케이프한 역슬래시는 보존한다.
    const expanded = f.getValue("latex-expanded").replace(/\\([a-zA-Z]+|.)/g, (command, name, offset, all) => {
      if (name === "coloneq") return "≔";
      if (name === "mathrel" && /^\s*\{/.test(all.slice(offset + command.length))) return "";
      return command;
    });
    const body = ML.convertLatexToMathMl(expanded);
    if (!body || /<merror\b/.test(body)) throw new Error("MathML 로 바꿀 수 없는 식입니다");
    const mathml = /^\s*<math[\s>]/.test(body) ? body.replace(/<math\b[^>]*>/, '<math xmlns="http://www.w3.org/1998/Math/MathML">') :
      `<math xmlns="http://www.w3.org/1998/Math/MathML">${body}</math>`;
    await navigator.clipboard.write([new ClipboardItem({
      "text/plain": new Blob([source], { type: "text/plain" }),
      "text/html": new Blob([`<!DOCTYPE html><html><body>${mathml}</body></html>`], { type: "text/html" }),
    })]);
  }

  function configureDisplay(f, options) {
    const state = { display: options.display || {}, getSource: options.getSource, preview: null };
    fields.set(f, state);
    const preview = () => {
      if (!state.preview) {
        state.preview = document.createElement("div");
        state.preview.className = "mathview pad-math-preview";
        state.preview.setAttribute("aria-live", "polite");
        state.preview.style.color = "var(--text)";
        f.after(state.preview);
      }
      return state.preview;
    };
    const show = (message) => { preview().textContent = message; };
    const paint = () => {
      const p = preview();
      p.setAttribute("aria-label", "수식 표시 미리보기 — 라벨은 계산 해석을 바꾸지 않음");
      p.innerHTML = markup(f.value, state.display);
    };
    const toggleWrap = () => { state.display.wrap = !state.display.wrap; paint(); };
    const selectedName = () => {
      const range = f.selection?.ranges;
      if (!range || range.length !== 1 || range[0][0] === range[0][1]) return null;
      const name = f.getValue(range[0], "latex").trim();
      // 원문 속 부분 문자열을 라벨 이름으로 오인하지 않는다. 그리스 명령은 표시 이름으로 허용한다.
      const bare = name.replace(/^\\(?:mathrm|operatorname)\{([^{}]+)\}$/, "$1");
      return NAME.exec(bare)?.[0] === bare ? nameKey(bare) : null;
    };
    const label = (kind) => {
      const name = selectedName();
      if (!name) return show("이름 전체를 선택한 뒤 라벨을 고르세요(표시만)");
      const kinds = (state.display.labels ||= Object.create(null));
      const current = labels.findIndex((l) => l.id === (kinds[name] || "automatic"));
      kinds[name] = kind || labels[(current + 1) % labels.length].id;
      paint();
    };
    const copy = async () => {
      try { await copyWord(f); show("Word 수식 복사 완료"); }
      catch (e) { show(`Word 수식 복사 실패: ${e.message || e}`); }
    };
    f.menuItems = [...(f.menuItems || []),
      { type: "divider" },
      { id: "pad-shortcuts", label: "패드 수식 단축키", onMenuSelect: () => show(shortcuts.map((s) => `${s.keys}: ${s.name}${s.proposed ? " [AI 제안]" : ""}`).join(" · ")) },
      { id: "pad-wrap", label: "연산자 줄나눔 (표시만)", onMenuSelect: toggleWrap },
      { id: "pad-copy-word", label: "Word 수식으로 복사", onMenuSelect: copy },
      { id: "pad-labels", label: "선택한 이름의 라벨 (표시만)", submenu: labels.map((l) => ({ id: `pad-label-${l.id}`, label: l.name, onMenuSelect: () => label(l.id) })) },
    ];
    // 추가 단축은 입력·확정 이벤트보다 앞에서 받는다. IME·AltGr 는 기존 경로 그대로 보낸다.
    f.addEventListener("keydown", (ev) => {
      if (isImeKeyEvent(ev) || ev.altKey || ev.metaKey || !ev.ctrlKey) return;
      let action;
      if (!ev.shiftKey && ev.code === "KeyQ") action = () => label();
      if (ev.shiftKey && ev.code === "Enter") action = toggleWrap;
      if (ev.shiftKey && ev.code === "KeyC") action = copy;
      if (action) { ev.preventDefault(); ev.stopImmediatePropagation(); action(); }
    }, { capture: true });
    f.addEventListener("input", () => { if (state.preview) paint(); });
  }

  // mount(f): 칸을 화면에 붙인다. MathLive 는 붙은 뒤에만 macros·keybindings 를 읽고 쓸 수 있다.
  function field(mount, options = {}) {
    const f = document.createElement("math-field");
    mount(f);
    f.smartSuperscript = false;
    f.macros = { ...f.macros, ...MACROS };
    f.mathVirtualKeyboardPolicy = "manual";
    f.keybindings = [...f.keybindings, ...KEYS];
    const shortcuts = { ...f.inlineShortcuts };
    for (const k of DROPPED) delete shortcuts[k];
    shortcuts.unit = { after: "nothing", value: "\\operatorname{unit}" };
    f.inlineShortcuts = shortcuts;
    f.mathModeSpace = "\\:"; // 계약 ④: Space 가 낱말을 끊는다
    // shortcut: 공개 API 에 커서의 첨자 여부가 없어 내부 _mathfield.model 을 본다, MathLive 판 올림 때 다시 확인
    const inSubscript = () => f._mathfield?.model?.at(f.position)?.parentBranch === "subscript";
    f.addEventListener(
      "keydown",
      (ev) => {
        const stop = () => (ev.preventDefault(), ev.stopImmediatePropagation());
        if (!ev.isComposing && (ev.key === "_" || (ev.ctrlKey && ev.code === "Minus")) && inSubscript()) {
          f.executeCommand(["insert", "\\_"]); // 계약 ⑥: 첨자 안의 _ 는 글자
          return stop();
        }
        if (ev.isComposing || ev.ctrlKey || ev.altKey) return;
        if (ev.key === "[") {
          const before = f.getValue(0, f.position, "latex").trim();
          const operandBefore = before !== "" && !OPERAND_BEFORE_END.test(before);
          f.executeCommand(["insert", operandBefore ? INDEX : "\\begin{pmatrix}#0\\end{pmatrix}"]);
          stop();
        } else if (ev.key === "]") {
          f.executeCommand("moveAfterParent");
          stop();
        }
      },
      { capture: true },
    );
    configureDisplay(f, options);
    return f;
  }

  window.padMath = { markup, field, lineParts, labels, shortcuts, copyWord };
})();
