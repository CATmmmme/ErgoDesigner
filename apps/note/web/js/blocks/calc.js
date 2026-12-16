// 살아 있는 계산식(4차 ②): ```calc 펜스 한 줄 한 식 → 식·대입·결과 3단(순수 함수, DOM 없음 — 그리기는 calcview.js).
// 파일에는 식만 남는다(결과 저장 없음 → 다른 앱에선 코드 블록). 변수는 한 노트 안 calc 펜스끼리 위→아래로 이어지고,
// `use [[노트]]` 로 다른 노트의 calc 변수를 가져온다(순환이면 오류).
// 안전: eval 없음. mathjs parse 로 나무를 만든 뒤 허용한 마디·함수만 계산하고, import·createUnit 같은 위험 함수는 덮어써 막는다.
import { create, all } from "../../vendor/mathjs/mathjs.bundle.js";

const math = create(all);
// 결과 단위는 SI 고정(기본 auto 는 마지막에 쓴 단위를 따라가 같은 식도 앞 줄에 따라 kPa·MPa 로 바뀐다)
math.Unit.setUnitSystem("si");
const parse = math.parse; // 덮어쓰기 전에 잡아 둔다(아래 import 로 바깥 이름은 막힌다)
const isAlpha0 = parse.isAlpha;
// 한글 변수 이름(`하중 = 1 kN`) — mathjs 가 문서로 열어 둔 고리
parse.isAlpha = (c, prev, next) => isAlpha0(c, prev, next) || /[ㄱ-ㆎ가-힣]/.test(c);
const blocked = (name) => function () { throw new Error(`쓸 수 없는 함수: ${name}`); };
/** 식에서 부를 수 있는 함수(이 밖은 거절) */
const FUNCS = new Set(["sqrt", "cbrt", "nthRoot", "abs", "sign", "exp", "log", "log10", "log2", "pow", "hypot", "sin", "cos", "tan", "sec", "csc", "cot",
  "asin", "acos", "atan", "atan2", "sinh", "cosh", "tanh", "min", "max", "round", "floor", "ceil", "fix", "mod", "number", "unit", "to"]);
// 쓸 함수는 막기 전에 한 번 만들어 둔다(mathjs 는 처음 부를 때 만든다)
for (const f of FUNCS) void math[f];
parse("sqrt(4 m^2) to cm").evaluate(new Map());
math.import(Object.fromEntries(["import", "createUnit", "evaluate", "parse", "compile", "simplify", "simplifyConstant", "simplifyCore", "derivative",
  "resolve", "rationalize", "parser", "chain", "help"].map((n) => [n, blocked(n)])), { override: true });

/** 연산자(OperatorNode.fn) 허용 목록 */
const OPS = new Set(["add", "subtract", "multiply", "divide", "pow", "unaryMinus", "unaryPlus", "mod", "to", "equal", "unequal", "smaller", "larger", "smallerEq", "largerEq"]);
const NODES = new Set(["ConstantNode", "SymbolNode", "OperatorNode", "ParenthesisNode", "FunctionNode", "ConditionalNode", "RelationalNode"]);
const MAX_LINE = 500, MAX_LINES = 300, MAX_DEPTH = 8;
export const PRECISION = 4;

const GREEK = { alpha: "α", beta: "β", gamma: "γ", delta: "δ", epsilon: "ε", zeta: "ζ", eta: "η", theta: "θ", iota: "ι", kappa: "κ", lambda: "λ", mu: "μ",
  nu: "ν", xi: "ξ", pi: "π", rho: "ρ", sigma: "σ", tau: "τ", upsilon: "υ", phi: "φ", chi: "χ", psi: "ψ", omega: "ω",
  Gamma: "Γ", Delta: "Δ", Theta: "Θ", Lambda: "Λ", Xi: "Ξ", Pi: "Π", Sigma: "Σ", Phi: "Φ", Psi: "Ψ", Omega: "Ω" };
/** 내장 상수(단위는 mathjs 것을 그대로): g 는 중력가속도, 숫자 바로 뒤 g(`5 g`)는 그램 */
const CONSTS = [["π", math.pi], ["g", math.unit(9.80665, "m/s^2")]];

/** 이름 꾸미기: sigma → σ, sigma_allow → σ_allow (psi 처럼 단위인 이름은 그대로) */
export function prettyName(name) {
  const i = name.indexOf("_");
  const base = i < 0 ? name : name.slice(0, i);
  if (!GREEK[base] || math.Unit.isValuelessUnit(base)) return name;
  return GREEK[base] + (i < 0 ? "" : name.slice(i));
}

const SUP = { "0": "⁰", "1": "¹", "2": "²", "3": "³", "4": "⁴", "5": "⁵", "6": "⁶", "7": "⁷", "8": "⁸", "9": "⁹", "-": "⁻" };
const sup = (s) => [...s].map((c) => SUP[c] || c).join("");
/** 값 → 보이는 글(유효숫자 4, mm^2 → mm²) */
export function formatValue(v) {
  const s = typeof v === "function" ? "함수" : math.format(v, { precision: PRECISION });
  return s.replace(/\^\(?(-?\d+)\)?/g, (_, e) => sup(e));
}

const isAtom = (s) => /^[\p{L}\p{N}_.π√¹²³⁰⁴-⁹⁻]+$/u.test(s) && !/^-/.test(s);
/** 식 나무 → 보이는 글. sub: 이름 → 대입할 값 글(없으면 식 그대로) */
function show(n, sub, tight = false) {
  const wrap = (s) => (tight && !isAtom(s) ? `(${s})` : s);
  switch (n.type) {
    case "ParenthesisNode": return "(" + show(n.content, sub) + ")";
    case "ConstantNode": return typeof n.value === "string" ? `"${n.value}"` : String(n.value);
    case "SymbolNode": return sub && sub.has(n.name) ? wrap(sub.get(n.name)) : prettyName(n.name);
    case "FunctionNode": {
      const name = n.fn.name || "";
      if (name === "sqrt" && n.args.length === 1) return "√" + show(n.args[0], sub, true);
      return name + "(" + n.args.map((a) => show(a, sub)).join(", ") + ")";
    }
    case "OperatorNode": {
      if (n.args.length === 1) return wrap(n.op + show(n.args[0], sub, true));
      const [a, b] = n.args;
      if (n.fn === "pow") {
        const base = show(a, sub, true);
        const e = b.type === "ConstantNode" && Number.isInteger(b.value) ? String(b.value)
          : b.type === "OperatorNode" && b.fn === "unaryMinus" && b.args[0].type === "ConstantNode" && Number.isInteger(b.args[0].value) ? "-" + b.args[0].value : null;
        return e !== null ? base + sup(e) : base + "^" + show(b, sub, true);
      }
      if (n.fn === "multiply" && n.implicit) return wrap(show(a, sub, true) + " " + show(b, sub, true));
      const l = show(a, sub), r = show(b, sub);
      const sp = /\s/.test(l + r);
      if (n.fn === "multiply") return sp ? `${l} · ${r}` : `${l}·${r}`;
      if (n.fn === "divide") return sp ? `${l} / ${r}` : `${l}/${r}`;
      if (n.fn === "to") return `${l} → ${r}`;
      return `${l} ${n.op} ${r}`;
    }
    default: return n.toString();
  }
}

/** 나무 검사: 허용 밖 마디·함수·연산자면 이유 글, 괜찮으면 null */
function checkTree(root) {
  let why = null;
  root.traverse((n, path, parent) => {
    if (why) return;
    if (!NODES.has(n.type)) {
      why = { ArrayNode: "배열은 쓸 수 없어요", RangeNode: "범위(a:b)는 쓸 수 없어요", FunctionAssignmentNode: "함수 정의는 쓸 수 없어요", BlockNode: "한 줄에 식 하나만 써 주세요",
        AccessorNode: "속성 접근은 쓸 수 없어요", IndexNode: "속성 접근은 쓸 수 없어요", ObjectNode: "객체는 쓸 수 없어요", AssignmentNode: "대입은 줄 맨 앞에서만 할 수 있어요" }[n.type] || `쓸 수 없는 식: ${n.type}`;
    } else if (n.type === "FunctionNode" && (n.fn.type !== "SymbolNode" || !FUNCS.has(n.fn.name))) why = `쓸 수 없는 함수: ${n.fn.name || n.fn.toString()}`;
    else if (n.type === "OperatorNode" && !OPS.has(n.fn)) why = `쓸 수 없는 연산: ${n.op}`;
  });
  return why;
}

/** 계산용 나무: 이름 꾸미기를 맞추고(sigma 와 σ 는 같은 변수), 숫자 바로 뒤 g 는 그램으로 */
function forEval(root) {
  return root.transform((n, path, parent) => {
    if (n.type !== "SymbolNode" || (parent && parent.type === "FunctionNode" && path === "fn")) return n;
    if (n.name === "g" && parent && parent.type === "OperatorNode" && parent.implicit && path === "args[1]" && parent.args[0].type === "ConstantNode") return new math.SymbolNode("gram");
    const p = prettyName(n.name);
    return p === n.name ? n : new math.SymbolNode(p);
  });
}

function korean(e) {
  const m = String(e && e.message || e);
  let x;
  if (/Units do not match/.test(m)) return "단위 차원이 맞지 않아요 — 같은 차원끼리만 더하고 빼고 견줄 수 있어요";
  if ((x = /Undefined symbol (\S+)/.exec(m))) return `모르는 이름: ${x[1]}`;
  if ((x = /Unit "(.+?)" not found/.exec(m))) return `모르는 단위: ${x[1]}`;
  if (e && e.name === "SyntaxError") return `식을 읽지 못했어요 (${m})`;
  return m;
}

const USE_RE = /^use\s+\[\[([^\]|#\n]+)(?:#[^\]|\n]*)?(?:\|[^\]\n]*)?\]\]\s*$/i;

/** 노트 글 안의 ```calc 펜스 몸통들(위→아래). 다른 펜스 안은 건너뛴다 */
export function calcFences(text) {
  const out = [];
  const lines = String(text || "").split("\n").map((l) => l.replace(/\r$/, ""));
  for (let i = 0; i < lines.length; i++) {
    const m = /^ {0,3}(`{3,}|~{3,})\s*([\w-]*)/.exec(lines[i]);
    if (!m) continue;
    const close = new RegExp("^ {0,3}" + m[1][0] + "{" + m[1].length + ",}\\s*$");
    let j = i + 1;
    while (j < lines.length && !close.test(lines[j])) j++;
    if (m[2] === "calc") out.push(lines.slice(i + 1, j).join("\n"));
    i = j;
  }
  return out;
}

/** 한 줄 계산. scope: 이름 → 값(Map), vars: 사용자 변수 이름(Set) */
function evalLine(src, scope, vars) {
  const line = { src, kind: "calc", name: "", steps: [], error: "" };
  const t = src.trim();
  if (!t) return { ...line, kind: "blank" };
  if (/^(#|\/\/)/.test(t)) return { ...line, kind: "comment", text: t.replace(/^(#|\/\/)\s?/, "") };
  if (t.length > MAX_LINE) return { ...line, kind: "error", error: `줄이 너무 길어요(${MAX_LINE}자까지)` };
  const arrow = t.lastIndexOf("->");
  const body = arrow >= 0 ? t.slice(0, arrow) : t;
  const target = arrow >= 0 ? t.slice(arrow + 2).trim() : "";
  try {
    if (arrow >= 0 && !target) throw new Error("-> 뒤에 단위를 써 주세요");
    let root = parse(body);
    let name = "";
    if (root.type === "AssignmentNode") {
      if (root.object.type !== "SymbolNode" || root.index) throw new Error("대입은 이름 하나에만 할 수 있어요");
      name = prettyName(root.object.name);
      root = root.value;
    }
    line.name = name;
    const why = checkTree(root);
    if (why) throw new Error(why);
    const expr = show(root, null);
    const sub = new Map();
    root.traverse((n) => { if (n.type === "SymbolNode") { const p = prettyName(n.name); if (vars.has(p)) sub.set(n.name, formatValue(scope.get(p))); } });
    let v = forEval(root).evaluate(scope);
    if (typeof v === "function") throw new Error("함수는 값으로 쓸 수 없어요");
    if (target) {
      if (!math.isUnit(v)) throw new Error(`단위 없는 값은 ${target} 로 바꿀 수 없어요`);
      const from = formatValue(v);
      try { v = v.to(target); } catch (e) {
        const k = korean(e);
        throw new Error(k.startsWith("단위 차원이") ? `단위 차원이 맞지 않아요: ${from} → ${target}` : k);
      }
    }
    const steps = [expr];
    if (sub.size) steps.push(show(root, sub));
    steps.push(formatValue(v));
    line.steps = steps.filter((s, i) => i === 0 || s !== steps[i - 1]);
    if (name) { scope.set(name, v); vars.add(name); }
    return line;
  } catch (e) {
    return { ...line, kind: "error", error: korean(e) };
  }
}

/**
 * 한 노트의 calc 펜스들을 위→아래로 계산.
 * opts.path: 이 노트 경로 · opts.resolve(target, fromPath) → {path, text}|null (use [[노트]] 용) · opts.stack: 부른 노트 줄(순환 찾기)
 * 돌려줌 {blocks: [[줄 결과]], vars: Map(이름 → 값), cycle: 순환 글|""}
 * 줄 결과 {src, kind: calc|use|comment|blank|error, name, steps:[식, 대입, 결과], error}
 */
export function evalCalc(sources, opts = {}) {
  const path = opts.path || "", stack = opts.stack || [], resolve = opts.resolve || null;
  const scope = new Map(CONSTS), vars = new Set();
  let cycle = "";
  const blocks = sources.map((src) => String(src).split("\n")).map((lines) => lines.length > MAX_LINES
    // 잘라 계산하면 뒤 대입이 빠진 틀린 값이 정상처럼 보인다 — 펜스 전체를 오류로
    ? [{ src: lines[0], kind: "error", name: "", steps: [], error: `계산 줄이 너무 많아요(${MAX_LINES}줄까지)` }]
    : lines.map((ln) => {
    const u = USE_RE.exec(ln.trim());
    if (!u) return evalLine(ln, scope, vars);
    const target = u[1].trim();
    const line = { src: ln, kind: "use", name: "", steps: [], error: "", target };
    const info = resolve ? resolve(target, path) : null;
    if (!resolve) return { ...line, kind: "error", error: "다른 노트를 읽을 수 없어요" };
    if (!info) return { ...line, kind: "error", error: `없는 노트: ${target}` };
    const chain = [...stack, path];
    if (chain.includes(info.path)) {
      cycle = [...chain.slice(chain.indexOf(info.path)), info.path].join(" → ");
      return { ...line, kind: "error", error: `순환 참조: ${cycle}` };
    }
    if (chain.length > MAX_DEPTH) return { ...line, kind: "error", error: `use 가 너무 깊어요(${MAX_DEPTH}단까지)` };
    const r = evalCalc(calcFences(info.text), { path: info.path, resolve, stack: chain });
    if (r.cycle) { cycle = r.cycle; return { ...line, kind: "error", error: `순환 참조: ${r.cycle}` }; }
    for (const [k, v] of r.vars) { scope.set(k, v); vars.add(k); }
    line.names = [...r.vars.keys()];
    return line;
  }));
  return { blocks, vars: new Map([...vars].map((k) => [k, scope.get(k)])), cycle };
}
