// ```calc 결과 그리기(4차 ②): 읽기 화면 자리(nonce 로 묶인 widget-slot)·편집기 위젯 공용. 글은 textContent 로만 넣는다.
import { isImeKeyEvent } from "../ime.js";
import { evalCalc } from "./calc.js";
import { blockHost } from "./host.js";
import { mk } from "../dom.js";


/** 글을 넣되 이름의 _아래첨자(σ_allow)는 <sub> 로 */
function textInto(doc, box, s) {
  const re = /(?<=[\p{L}\p{N}])_([\p{L}\p{N}]+)/gu;
  let at = 0, m;
  while ((m = re.exec(s))) {
    if (m.index > at) box.append(doc.createTextNode(s.slice(at, m.index)));
    box.append(mk(doc, "sub", "", m[1]));
    at = m.index + m[0].length;
  }
  if (at < s.length) box.append(doc.createTextNode(s.slice(at)));
  return box;
}

/** use [[노트]] 가 읽을 노트: 앱 고리(pageInfo)로 {path, text} */
export function calcResolver() {
  return (target, from) => { const i = blockHost().pageInfo?.(target, from); return i && i.path ? { path: i.path, text: i.text || "" } : null; };
}

/** `이름 = 수 [단위]` 줄이면 [앞, 수, 뒤]. shortcut: 단위는 한 낱말만, 식(2*3)·지수(1e3) 값은 손잡이 없음.
 *  소수는 100자리까지 — knobStep 의 toFixed 가 0~100자리만 받는다(MDN Number.prototype.toFixed) */
export function knobParts(src) {
  const m = /^([^=]+=\s*)(-?\d+(?:\.\d{1,100})?)(\s*[\p{L}\p{M}°%]*\s*)$/u.exec(src || "");
  return m ? [m[1], m[2], m[3]] : null;
}

/** 손잡이 한 칸 움직임: 소수 자리에 맞춘 간격 */
export function knobStep(num, n) {
  const d = (num.split(".")[1] || "").length;
  return (Number(num) + n * 10 ** -d).toFixed(d);
}

/** 값 손잡이: 좌우로 끌면 바뀌고(Shift 10배), 누르면 칸에 써서 Enter. setter(i) 는 누른 순간 한 번 → set(수 글) */
function knobInto(doc, span, num, setter) {
  span.classList.add("nb-calc-knob");
  span.title = "좌우로 끌어 바꾸기 · 눌러서 쓰기";
  span.addEventListener("dblclick", (e) => e.stopPropagation());
  span.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault(); e.stopPropagation();
    const set = setter();
    if (!set) return;
    const x0 = e.clientX, win = doc.defaultView;
    let moved = false, last = num;
    // 끄는 동안 위젯이 새로 그려져도 이어지게 창에 단다
    const move = (ev) => {
      const n = Math.trunc((ev.clientX - x0) / 4) * (ev.shiftKey ? 10 : 1);
      if (!moved && Math.abs(ev.clientX - x0) < 3) return;
      moved = true;
      const v = knobStep(num, n);
      if (v !== last) { last = v; set(v); }
    };
    const up = () => {
      win.removeEventListener("pointermove", move);
      win.removeEventListener("pointerup", up);
      doc.body.classList.remove("is-knobbing");
      if (!moved) typeInto(doc, span, num, set);
    };
    doc.body.classList.add("is-knobbing");
    win.addEventListener("pointermove", move);
    win.addEventListener("pointerup", up);
  });
}

function typeInto(doc, span, num, set) {
  const inp = mk(doc, "input", "nb-calc-input");
  inp.value = num;
  inp.size = Math.max(3, num.length + 1);
  inp.setAttribute("aria-label", "값");
  let done = false;
  const end = (ok) => {
    if (done) return;
    done = true;
    const v = inp.value.trim();
    if (ok && v !== num && /^-?\d+(?:\.\d+)?$/.test(v)) set(v); else inp.replaceWith(span);
  };
  inp.addEventListener("keydown", (e) => {
    e.stopPropagation();
    if (isImeKeyEvent(e)) return;
    if (e.key === "Enter") end(true);
    else if (e.key === "Escape") end(false);
    else if (e.key === "ArrowUp" || e.key === "ArrowDown") { e.preventDefault(); inp.value = knobStep(/^-?\d+(?:\.\d+)?$/.test(inp.value) ? inp.value : num, e.key === "ArrowUp" ? 1 : -1); }
  });
  inp.addEventListener("blur", () => end(true));
  span.replaceWith(inp);
  inp.focus();
  inp.select();
}

/** 한 펜스의 줄 결과 → DOM. knob(i): i번째 줄 값을 바꿀 setter 를 돌려준다(없으면 손잡이 없음) */
export function calcBoxDom(doc, lines, knob) {
  const box = mk(doc, "div", "nb-calc");
  (lines || []).forEach((l, li) => {
    if (l.kind === "blank") return;
    const row = mk(doc, "div", "nb-calc-line is-" + l.kind);
    if (l.kind === "comment") row.append(mk(doc, "span", "nb-calc-note", l.text));
    else if (l.kind === "use") row.append(mk(doc, "span", "nb-calc-use", `가져옴: ${l.target}` + (l.names && l.names.length ? ` (${l.names.join(", ")})` : " (변수 없음)")));
    else if (l.kind === "error") {
      row.append(mk(doc, "code", "nb-calc-src", l.src.trim()), mk(doc, "span", "nb-calc-why", l.error));
    } else {
      const parts = (l.name ? [l.name] : []).concat(l.steps);
      parts.forEach((p, i) => {
        if (i) row.append(mk(doc, "span", "nb-calc-eq", " = "));
        const last = i === parts.length - 1 && (i > 0 || !l.name);
        const span = textInto(doc, mk(doc, "span", l.name && i === 0 ? "nb-calc-name" : last ? "nb-calc-val" : "nb-calc-step"), p);
        const kp = knob && last && l.name && l.steps.length === 1 && knobParts(l.src);
        if (kp) knobInto(doc, span, kp[1], () => knob(li));
        row.append(span);
      });
    }
    box.append(row);
  });
  if (!box.children.length) box.append(mk(doc, "div", "nb-calc-empty", "식이 없어요. 한 줄에 식 하나(예: F = 1 kN)"));
  return box;
}

/** 수식 도구막대 단추: 넣을 글과 넣은 뒤 커서 자리(넣은 글 안 위치) */
export const CALC_TOOLS = [
  { label: "a/b", title: "분수", text: "()/()", caret: 1 },
  { label: "√", title: "근호", text: "sqrt()", caret: 5 },
  { label: "x²", title: "제곱", text: "^2", caret: 2 },
  { label: "→단위", title: "단위 바꾸기", text: " -> ", caret: 4 },
  ...["σ", "τ", "ε", "δ", "Δ", "π", "μ", "θ", "α", "ρ"].map((g) => ({ label: g, title: "그리스 문자 " + g, text: g, caret: g.length })),
];

/** 도구막대 DOM. onPick(tool) */
export function calcToolbarDom(doc, onPick) {
  const bar = mk(doc, "div", "nb-calc-tools");
  bar.setAttribute("role", "toolbar");
  bar.setAttribute("aria-label", "수식 넣기");
  for (const t of CALC_TOOLS) {
    const b = mk(doc, "button", "nb-calc-tool", t.label);
    b.type = "button";
    b.title = t.title;
    b.setAttribute("aria-label", t.title);
    b.addEventListener("mousedown", (e) => e.preventDefault()); // 편집기 커서를 잃지 않게
    b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); onPick(t); });
    bar.append(b);
  }
  return bar;
}

/** 읽기 화면: 이 렌더 결과(result.nonce)가 낸 calc 자리만 채운다. 펜스끼리 위→아래로 변수가 이어진다 */
export function mountCalc(root, result, fromPath) {
  if (!result || !result.nonce || !result.calc || !result.calc.length) return 0;
  const slots = [...root.querySelectorAll(`.widget-slot[data-widget="calc"][data-slot^="${result.nonce}:"]`)];
  if (!slots.length) return 0;
  const r = evalCalc(result.calc.map((c) => c.source), { path: fromPath || "", resolve: calcResolver() });
  for (const slot of slots) {
    const k = Number(slot.dataset.slot.slice(result.nonce.length + 1));
    if (r.blocks[k]) slot.replaceChildren(calcBoxDom(slot.ownerDocument, r.blocks[k]));
  }
  return slots.length;
}
