// 글 스타일·라벨 스타일·스타일 규칙(W7-10 P2-X4). 문서의 meta.styles(JSON 원문 문자열, Rust 는 그대로 보존)를 읽어 CSS 로 낸다.
// 순수 함수(parse·serialize·styleFor·cssText)는 DOM 이 없어 node 에서 시험한다(tests/styles.test.js). DOM 은 apply·manager 만 쓴다.
// 라벨은 새 문법 없이 화면 표시(색·글꼴)만이다(계획서 Q-LBL).
//
// [AI 제안] meta.styles 모양(깨지거나 없으면 기본 스타일, 모르는 키는 그대로 되쓴다):
//   { "version": 1,
//     "text":  [ { "name": "강조", "font": "serif", "size": 16, "weight": 700, "italic": false, "color": "primary-ink" } ],
//     "label": { "variable": { "font": "mono", "color": "text" }, "unit": {...}, "constant": {...}, "function": {...} },
//     "rules": { "kind": { "text": "강조" }, "region": { "r1": "강조" } } }
//   색은 tokens.css 의 이름만(어두운 판 하나 값이고 인쇄 화면은 print.css 의 종이 값으로 바뀌며 대비 4.5:1 인 글자색 변수), 크기는 px 8~96, 굵기는 400·700.
export const COLORS = Object.freeze({ text: "본문", "text-muted": "흐린 글", "primary-ink": "파랑", "ok-ink": "초록", "warn-ink": "주황", "error-ink": "빨강" });
// 글꼴 목록: 동봉 글꼴(KaTeX)·앱 기본 + CSS 일반 글꼴만. 시스템 글꼴 열거 API 는 쓰지 않는다(권한·CSP).
export const FONTS = Object.freeze({
  app: ["기본", "var(--font)"], mono: ["고정폭", "var(--font-mono)"], "sans-serif": ["고딕", "sans-serif"], serif: ["명조", "serif"],
  "system-ui": ["시스템", "system-ui"], KaTeX_Main: ["수식 본문(동봉)", "KaTeX_Main, serif"],
  KaTeX_SansSerif: ["수식 고딕(동봉)", "KaTeX_SansSerif, sans-serif"], KaTeX_Typewriter: ["수식 고정폭(동봉)", "KaTeX_Typewriter, monospace"],
});
export const LABELS = Object.freeze({ variable: "변수", unit: "단위", constant: "상수", function: "함수" });
export const KINDS = Object.freeze({ text: "글", math: "수식", table: "표", selector: "선정기" });
export const SIZE = Object.freeze({ min: 8, max: 96 });

const isObj = (v) => !!v && typeof v === "object" && !Array.isArray(v);
const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);

// CSS 문자열 리터럴: 따옴표·역슬래시·줄바꿈·< 와 제어문자를 이스케이프해 값이 문자열 밖으로 나가지 못한다.
export function cssString(s) {
  return `"${String(s).replace(/[\u0000-\u001f\u007f\\"<]/g, (c) => `\\${c.charCodeAt(0).toString(16)} `)}"`;
}
// 글꼴 id → font-family 값. 목록에 없는 이름(남이 만든 파일)은 따옴표 문자열 하나로만 쓴다.
export function cssFont(id) {
  if (typeof id !== "string" || !id) return FONTS.app[1];
  return own(FONTS, id) ? FONTS[id][1] : `${cssString(id.slice(0, 80))}, sans-serif`;
}
const cssColor = (c) => `var(--${own(COLORS, c) ? c : "text"})`;

const cleanFont = (f) => (typeof f === "string" && f && f.length <= 80 ? f : "app");
const cleanColor = (c) => (typeof c === "string" && own(COLORS, c) ? c : "text");
function cleanText(t) {
  if (!isObj(t) || typeof t.name !== "string" || !t.name.trim() || t.name.length > 40) return null;
  const size = typeof t.size === "number" && Number.isFinite(t.size) ? Math.min(SIZE.max, Math.max(SIZE.min, Math.round(t.size))) : 14;
  return { name: t.name, font: cleanFont(t.font), size, weight: t.weight === 700 ? 700 : 400, italic: t.italic === true, color: cleanColor(t.color) };
}
export const defaults = () => ({ text: [], label: {}, rules: { kind: {}, region: {} }, extra: {}, extraRules: {}, raw: "", dirty: false });

// meta.styles 원문 → 모델. 빈 값·깨진 값·모양 밖은 기본 스타일이고 원문은 raw 에 남아, 고치기 전까지 serialize 가 그대로 돌려준다.
export function parse(raw) {
  const m = defaults();
  m.raw = typeof raw === "string" ? raw : "";
  let v;
  try { v = m.raw ? JSON.parse(m.raw) : null; } catch { return m; }
  if (!isObj(v)) return m;
  const seen = new Set();
  for (const t of Array.isArray(v.text) ? v.text : []) {
    const c = cleanText(t);
    if (c && !seen.has(c.name)) { seen.add(c.name); m.text.push(c); }
  }
  for (const k of Object.keys(LABELS)) if (isObj(v.label) && isObj(v.label[k])) m.label[k] = { font: cleanFont(v.label[k].font), color: cleanColor(v.label[k].color) };
  const rules = isObj(v.rules) ? v.rules : {};
  for (const [scope, allowed] of [["kind", KINDS], ["region", null]]) {
    if (!isObj(rules[scope])) continue;
    for (const [k, name] of Object.entries(rules[scope])) if (typeof name === "string" && seen.has(name) && (!allowed || own(allowed, k))) m.rules[scope][k] = name;
  }
  for (const [k, x] of Object.entries(v)) if (!["version", "text", "label", "rules"].includes(k)) m.extra[k] = x;
  m.extraRules = Object.fromEntries(Object.entries(rules).filter(([k]) => k !== "kind" && k !== "region"));
  return m;
}
// 모델 → 원문. 고친 적 없으면(dirty 아님) 받은 원문 그대로(깨진 값도 보존). 다 비면 "" (키를 쓰지 않음).
export function serialize(m) {
  if (!m.dirty) return m.raw;
  if (!m.text.length && !Object.keys(m.label).length && !Object.keys(m.extra).length && !Object.keys(m.extraRules).length) return "";
  return JSON.stringify({ version: 1, ...m.extra, text: m.text, label: m.label, rules: { ...m.extraRules, kind: m.rules.kind, region: m.rules.region } });
}

// 영역에 걸 스타일 이름: 개별 지정 > 영역 종류 > 기본(없음 = null). 지워진 이름은 parse 가 이미 걸러 낸다.
export function styleFor(m, region) {
  if (own(m.rules.region, region.id)) return m.rules.region[region.id];
  return own(m.rules.kind, region.kind) ? m.rules.kind[region.kind] : null;
}

// CSS 본문. 글 스타일은 [data-pst="이름"], 라벨은 .pad-label-<종류>(수식 정적 렌더가 단 인라인 기본 색·글꼴보다 문서 스타일이 앞서도록 !important). 이름·글꼴은 cssString 으로만 들어간다.
export function cssText(m) {
  const out = m.text.map((t) => `[data-pst=${cssString(t.name)}]{font-family:${cssFont(t.font)};font-size:${t.size}px;font-weight:${t.weight};font-style:${t.italic ? "italic" : "normal"};color:${cssColor(t.color)}}`);
  for (const [k, l] of Object.entries(m.label)) out.push(`.pad-label-${k}{font-family:${cssFont(l.font)} !important;color:${cssColor(l.color)} !important}`);
  return out.join("\n");
}

// 화면 적용: <style id="pad-styles"> 하나를 갈아 끼운다. 영역 줄의 data-pst 는 app.js 가 줄을 만들 때 styleFor 로 건다(가상화로 떼어진 줄도 같다).
const sheets = new WeakMap();
export function apply(document, m) {
  // 인라인 <style> 은 CSP(style-src)가 막는다 — 만들기식 스타일시트(CSSOM)로 낸다(걷은 newsheet.js 와 같던 길 — 판 5단계). 시험용 가짜 DOM 에는 없어 <style> 로 대신한다.
  if (typeof CSSStyleSheet === "function" && "adoptedStyleSheets" in document) {
    let sheet = sheets.get(document);
    if (!sheet) {
      sheet = new CSSStyleSheet();
      sheets.set(document, sheet);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
    }
    sheet.replaceSync(cssText(m));
    return;
  }
  let s = document.getElementById("pad-styles");
  if (!s) { s = document.createElement("style"); s.id = "pad-styles"; document.head.append(s); }
  s.textContent = cssText(m);
}

// 스타일 관리자 본문(ask 대화상자 content). 목록·더하기·지우기·고치기·글꼴·라벨·규칙. 키보드만으로 되고, 초점 가두기는 ask 가 맡는다.
// save() 는 새 원문을 돌려주고, 취소는 그냥 버리면 된다(draft 는 복사본).
export function manager(document, model) {
  const draft = JSON.parse(JSON.stringify(model));
  const h = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) k === "text" ? (e.textContent = v) : e.setAttribute(k, v);
    e.append(...kids);
    return e;
  };
  const opts = (map, blank) => [...(blank ? [h("option", { value: "", text: blank })] : []), ...Object.entries(map).map(([k, v]) => h("option", { value: k, text: Array.isArray(v) ? v[0] : v }))];
  const sel = (label, map, blank) => h("select", { "aria-label": label }, ...opts(map, blank));
  const touch = () => { draft.dirty = true; };
  const names = () => Object.fromEntries(draft.text.map((t) => [t.name, t.name]));
  const eachRule = (name, fn) => { for (const scope of ["kind", "region"]) for (const [k, v] of Object.entries(draft.rules[scope])) if (v === name) fn(scope, k); };
  const list = h("select", { size: "5", "aria-label": "글 스타일 목록" });
  const name = h("input", { type: "text", maxlength: "40", "aria-label": "스타일 이름" });
  const font = sel("글꼴", FONTS), color = sel("색", COLORS);
  const size = h("input", { type: "number", min: String(SIZE.min), max: String(SIZE.max), step: "1", "aria-label": "크기(px)" });
  const bold = h("input", { type: "checkbox", "aria-label": "굵게" }), italic = h("input", { type: "checkbox", "aria-label": "기울임" });
  const add = h("button", { type: "button", class: "btn", text: "더하기" }), del = h("button", { type: "button", class: "btn", text: "지우기" });
  const cur = () => draft.text[list.selectedIndex] ?? null;
  const fields = [name, font, size, bold, italic, color];
  const kindRows = Object.entries(KINDS).map(([k, label]) => ({ k, label, s: sel(`${label} 영역 기본 스타일`, {}, "없음") }));
  const labelRows = Object.entries(LABELS).map(([k, label]) => ({ k, label, f: sel(`${label} 글꼴`, FONTS, "기본"), c: sel(`${label} 색`, COLORS, "기본") }));
  function fill(keep) {
    list.replaceChildren(...draft.text.map((t) => h("option", { text: t.name })));
    list.selectedIndex = Math.min(keep ?? list.selectedIndex, draft.text.length - 1);
    const t = cur();
    fields.forEach((f) => { f.disabled = !t; });
    del.disabled = !t;
    if (t) { name.value = t.name; font.value = own(FONTS, t.font) ? t.font : "app"; size.value = String(t.size); bold.checked = t.weight === 700; italic.checked = t.italic; color.value = t.color; }
    for (const r of kindRows) { r.s.replaceChildren(...opts(names(), "없음")); r.s.value = draft.rules.kind[r.k] ?? ""; }
    for (const r of labelRows) { r.f.value = draft.label[r.k]?.font ?? ""; r.c.value = draft.label[r.k]?.color ?? ""; }
  }
  list.onchange = () => fill();
  add.onclick = () => {
    let n = 1; while (draft.text.some((t) => t.name === `스타일 ${n}`)) n++;
    draft.text.push({ name: `스타일 ${n}`, font: "app", size: 14, weight: 400, italic: false, color: "text" }); touch();
    fill(draft.text.length - 1); name.focus(); name.select();
  };
  del.onclick = () => {
    const t = cur(); if (!t) return;
    draft.text.splice(list.selectedIndex, 1);
    eachRule(t.name, (scope, k) => { delete draft.rules[scope][k]; });
    touch(); fill(list.selectedIndex); (cur() ? list : add).focus();
  };
  name.onchange = () => {
    const t = cur(), next = name.value.trim();
    if (!t || !next || next === t.name || draft.text.some((x) => x.name === next)) { name.value = t?.name ?? ""; return; }
    eachRule(t.name, (scope, k) => { draft.rules[scope][k] = next; });
    t.name = next; touch(); fill();
  };
  font.onchange = () => { cur().font = font.value; touch(); };
  color.onchange = () => { cur().color = color.value; touch(); };
  size.onchange = () => { const t = cur(), v = Math.round(Number(size.value)); if (Number.isFinite(v)) t.size = Math.min(SIZE.max, Math.max(SIZE.min, v)); size.value = String(t.size); touch(); };
  bold.onchange = () => { cur().weight = bold.checked ? 700 : 400; touch(); };
  italic.onchange = () => { cur().italic = italic.checked; touch(); };
  for (const r of kindRows) r.s.onchange = () => { if (r.s.value) draft.rules.kind[r.k] = r.s.value; else delete draft.rules.kind[r.k]; touch(); };
  for (const r of labelRows) r.f.onchange = r.c.onchange = () => {
    if (r.f.value || r.c.value) draft.label[r.k] = { font: r.f.value || "app", color: r.c.value || "text" }; else delete draft.label[r.k];
    touch();
  };
  const row = (label, ...ctl) => h("label", { class: "bg-knob" }, h("span", { text: label }), ...ctl);
  const el = h("div", { class: "bg-settings", role: "group", "aria-label": "스타일 관리자" },
    list, h("div", {}, add, del), row("이름", name), row("글꼴", font), row("크기(px)", size), row("굵게", bold), row("기울임", italic), row("색", color),
    h("p", { class: "bg-note", text: "영역 종류별 기본 스타일(영역 하나만 따로 지정하면 그게 이깁니다)" }),
    ...kindRows.map((r) => row(r.label, r.s)),
    h("p", { class: "bg-note", text: "라벨 스타일(화면 표시만, 식 문법은 그대로)" }),
    ...labelRows.map((r) => row(r.label, r.f, r.c)));
  fill(0);
  return { el, save: () => serialize(draft), model: draft };
}
// app.js 는 padText·padMath 처럼 window 로만 본다(이 모듈이 안 올라오면 스타일 없이 동작).
if (typeof window !== "undefined") window.padStyles = { parse, serialize, styleFor, apply, manager };
