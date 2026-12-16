// 문서 설정 대화상자(결과 서식·단위계·사용자 단위계·환율표·계산 옵션 TOL/CTOL·머리글/바닥글). 값은 모두 이미 파일에 있는 meta 키다:
// units_system · calc_options(tol·ctol·result_format·currency·custom_units) · header_footer. 순수 함수(read·toOps)는 DOM 이 없어 node 에서 시험한다(tests/docopts.test.js).
// 저장은 바뀐 칸마다 편집 하나(set_custom_units·set_units_system·set_calc_options·set_currency·set_result_format·set_header_footer)를 batch 하나로 묶어 보내 되돌리기·저널·잠금이 다른 편집과 같은 길이다.
import { DEFAULT_HF } from "./toc.js";

export const SYSTEMS = Object.freeze({ SI: "SI (m·kg·s)", USCS: "USCS (ft·lb·s)", CGS: "CGS (cm·g·s)" });
// 단위계 칸의 넷째 보기: 문서에 정한 사용자 단위계(이름은 아래 사용자 단위계 칸). 편집으로 보낼 때 그 이름으로 바뀐다.
export const CUSTOM = "custom";
export const SYSTEMS_WITH_CUSTOM = Object.freeze({ ...SYSTEMS, [CUSTOM]: "사용자 단위계 (아래에서 정한 것)" });
// 환율표 화폐(pad-units CURRENCIES). 기준 화폐는 환율 1 로 고정이라 칸이 없다.
export const CURRENCIES = Object.freeze(["KRW", "USD", "EUR", "JPY"]);
// 결과 서식 notation 이름은 pad-core Value::parse_result_format 의 것이다.
export const NOTATIONS = Object.freeze({ auto: "자동", fixed: "고정 소수점", sig: "유효 숫자", sci: "과학 표기", eng: "공학 표기", fraction: "분수", radix: "진법" });
export const BASES = Object.freeze({ 2: "2진수", 8: "8진수", 16: "16진수" });
export const TOL_DEFAULT = 0.001; // 시스템 변수 TOL 의 평가기 기본값(Mathcad 1e-3) — 칸이 비었을 때 보이는 안내
const SLOTS = ["left", "center", "right"];
const SLOT_LABEL = { left: "왼쪽", center: "가운데", right: "오른쪽" };

const str = (v) => (v === undefined || v === null ? "" : String(v));
const isObj = (v) => !!v && typeof v === "object" && !Array.isArray(v);
const slotOf = (v) => {
  const o = typeof v === "string" ? { left: v } : isObj(v) ? v : {};
  return Object.fromEntries(SLOTS.map((k) => [k, str(o[k])]));
};
// 저장된 머리글·바닥글 원문 → { stored: 객체 | null(없음 = 기본), off }. 인쇄가 읽는 규칙(toc.js resolveHF)과 같다:
// 빈 글·없음 = 기본, JSON 이 아닌 글 = 머리글 한 칸, 객체가 아닌 값(false·null·숫자)과 enabled:false = 끔.
const storedHF = (raw) => {
  let v = raw;
  if (typeof v === "string") {
    if (v.trim() === "") return { stored: null, off: false };
    try { v = JSON.parse(v); } catch { return { stored: { header: v }, off: false }; }
  }
  if (v === undefined || Array.isArray(v)) return { stored: null, off: false };
  return isObj(v) ? { stored: v, off: v.enabled === false } : { stored: null, off: true };
};

const fmtModel = (f) => ({ notation: Object.hasOwn(NOTATIONS, f.notation) ? f.notation : "auto", digits: str(f.digits), base: str(f.base || 16), max_den: str(f.max_den), zero_below: str(f.zero_below) });

// 요약의 settings → 화면 모델(모두 글 칸). 머리글·바닥글 원문이 없으면 인쇄가 쓰는 기본 칸을 그대로 보여 준다.
export function read(settings = {}) {
  const f = isObj(settings.result_format) ? settings.result_format : {};
  const { stored, off } = storedHF(settings.header_footer), hf = stored ?? DEFAULT_HF;
  const first = isObj(hf.first) ? hf.first : {};
  const cu = isObj(settings.custom_units) ? settings.custom_units : {};
  const cur = isObj(settings.currency) ? settings.currency : {};
  const rates = isObj(cur.rates) ? cur.rates : {};
  const name = str(cu.name);
  return {
    units: Object.hasOwn(SYSTEMS, settings.units_system) ? settings.units_system : name !== "" && settings.units_system === name ? CUSTOM : "SI",
    custom: { name, parent: Object.hasOwn(SYSTEMS, cu.parent) ? cu.parent : "SI", picks: (Array.isArray(cu.picks) ? cu.picks : []).join(", ") },
    currency: { base: CURRENCIES.includes(cur.base) ? cur.base : "", rates: Object.fromEntries(CURRENCIES.map((c) => [c, str(rates[c])])) },
    tol: str(settings.tol),
    ctol: str(settings.ctol),
    fmt: fmtModel(f),
    hf: { enabled: !off, first_page_different: hf.first_page_different === true, continuous: hf.continuous === true, header: slotOf(hf.header), footer: slotOf(hf.footer), firstHeader: slotOf(first.header), firstFooter: slotOf(first.footer) },
    hfRaw: stored,
  };
}

// 빈 칸 = null(지움). 수가 아닌 글은 글 그대로 보내 Rust 검사가 이유를 말하게 한다(NaN 이 null 로 바뀌어 조용히 지워지지 않게).
const num = (t) => (str(t).trim() === "" ? null : Number.isFinite(Number(t)) ? Number(t) : String(t));
// 결과 서식 칸 → result_format 객체(칸을 다 비우고 자동이면 null = 문서 기본 없음).
export function formatOf(f) {
  const out = { notation: f.notation };
  if (num(f.digits) !== null) out.digits = num(f.digits);
  if (f.notation === "radix") out.base = Number(f.base);
  if (f.notation === "fraction" && num(f.max_den) !== null) out.max_den = num(f.max_den);
  if (num(f.zero_below) !== null) out.zero_below = num(f.zero_below);
  return Object.keys(out).length === 1 && out.notation === "auto" ? null : out;
}

// 머리글·바닥글 칸 → header_footer 객체. 원문(hfRaw)에서 시작해 대화상자가 다루는 칸만 바꾼다 — 모르는 키(header.futureStyle 등)와
// 꺼 둔 first(첫 쪽) 내용은 그대로 보낸다. 켜짐·이어 보기·첫 쪽 다르게는 처음 값과 달라졌을 때만 그 키를 고친다.
export function hfOf(m) {
  const h = m.hf, raw = m.hfRaw ?? {}, out = { ...raw };
  const slot = (orig, vals) => ({ ...(isObj(orig) ? orig : {}), ...vals });
  const flag = (key, now, was) => { if (now !== was) { if (now) out[key] = true; else delete out[key]; } };
  out.header = slot(raw.header, h.header);
  out.footer = slot(raw.footer, h.footer);
  if (h.enabled !== (raw.enabled !== false)) { if (h.enabled) delete out.enabled; else out.enabled = false; }
  flag("continuous", h.continuous, raw.continuous === true);
  flag("first_page_different", h.first_page_different, raw.first_page_different === true);
  const first = isObj(raw.first) ? raw.first : {};
  const firstChanged = JSON.stringify([h.firstHeader, h.firstFooter]) !== JSON.stringify([slotOf(first.header), slotOf(first.footer)]);
  if (h.first_page_different || firstChanged) out.first = { ...first, header: slot(first.header, h.firstHeader), footer: slot(first.footer, h.firstFooter) };
  return out;
}

// 사용자 단위계 칸 → custom_units 객체(이름이 비면 null = 정하지 않음). 단위 목록은 쉼표·세미콜론으로 나눈다.
export function customOf(c) {
  const name = c.name.trim();
  if (name === "") return null;
  return { name, parent: c.parent, picks: c.picks.split(/[,;，]/).map((p) => p.trim()).filter((p) => p !== "") };
}
// 환율표 칸 → currency 객체(기준 화폐를 안 고르면 null). 빈 칸·기준 화폐 칸은 보내지 않는다(없는 환율은 쓰면 오류). 수가 아닌 글은 글 그대로 보내 Rust 검사가 이유를 말한다.
export function currencyOf(c) {
  if (c.base === "") return null;
  const rates = {};
  for (const code of CURRENCIES) if (code !== c.base && num(c.rates[code]) !== null) rates[code] = num(c.rates[code]);
  return { base: c.base, rates };
}
// 기준 화폐를 `to` 로 바꿀 때 다른 환율을 새 기준으로 다시 계산한다(결함 찾기 1회차 M4, 2026-11-20 `[AI 제안]`). 환율은 `1 c = r_c × 기준` 이라
// 새 기준 B 로는 `r_c / r_B`, 옛 기준 A 는 `1 / r_B` 다(B 칸은 비움). 새 기준의 환율이 비어 있거나 0 이하·수가 아니면 계산할 수 없어 칸을 모두 지운다(`cleared`: 지울 값이 있었을 때만).
// 기준을 끄는 것("")·처음 고르는 것(옛 기준 없음)은 칸을 그대로 둔다. 반올림은 12자리 유효 숫자(부동소수점 꼬리 제거).
const rateText = (x) => String(Number(x.toPrecision(12)));
export function rebase(cur, to) {
  const from = cur.base, rates = { ...cur.rates };
  if (to === from || from === "" || to === "") return { base: to, rates, cleared: false, rebased: false };
  const r = num(rates[to]);
  if (typeof r !== "number" || !(r > 0)) {
    const cleared = CURRENCIES.some((c) => c !== from && str(rates[c]).trim() !== "");
    return { base: to, rates: Object.fromEntries(CURRENCIES.map((c) => [c, ""])), cleared, rebased: false };
  }
  const out = {};
  for (const c of CURRENCIES) {
    const n = num(rates[c]);
    out[c] = c === to ? "" : c === from ? rateText(1 / r) : typeof n === "number" ? rateText(n / r) : str(rates[c]);
  }
  return { base: to, rates: out, cleared: false, rebased: CURRENCIES.some((c) => c !== to && out[c] !== "") };
}
// 저장 전에 알릴 문제(L7): '사용자 단위계'를 골랐는데 이름이 비면 저장하면 조용히 SI 가 되므로 먼저 알린다.
export const problemOf = (m) => (m.units === CUSTOM && customOf(m.custom) === null ? "사용자 단위계를 골랐지만 이름이 비어 있습니다 — 이름을 적거나 다른 단위계를 고르세요" : null);
// 실제로 보낼 단위계 이름: '사용자 단위계'를 골랐는데 이름이 없으면 SI.
const systemOf = (m) => (m.units === CUSTOM ? customOf(m.custom)?.name ?? "SI" : m.units);

// 처음 모델과 고친 모델을 견줘 바뀐 칸마다 편집 하나. 안 바뀌면 빈 배열(편집·저널 없음).
// 사용자 단위계 정의는 그 이름을 고르는 단위계 편집보다 앞에, 선택 중인 정의를 지우거나 이름을 바꿀 때는 단위계 편집이 정의 편집보다 앞에 보낸다.
export function toOps(a, b) {
  const ops = [];
  const [ca, cb, to] = [customOf(a.custom), customOf(b.custom), systemOf(b)];
  let system = systemOf(a);
  const custom = JSON.stringify(ca) !== JSON.stringify(cb);
  // 지금 고른 사용자 단위계의 정의를 지우거나 이름을 바꾸면 Rust 가 거절한다(L1) — 단위계를 먼저 옮긴 뒤 정의를 고친다.
  if (custom && ca && system === ca.name && cb?.name !== ca.name) { system = Object.hasOwn(SYSTEMS, to) ? to : "SI"; ops.push({ op: "set_units_system", system }); }
  if (custom) ops.push({ op: "set_custom_units", custom_units: cb });
  if (system !== to) ops.push({ op: "set_units_system", system: to });
  const calc = {};
  for (const k of ["tol", "ctol"]) if (a[k] !== b[k]) calc[k] = num(b[k]);
  if (Object.keys(calc).length) ops.push({ op: "set_calc_options", ...calc });
  if (JSON.stringify(currencyOf(a.currency)) !== JSON.stringify(currencyOf(b.currency))) ops.push({ op: "set_currency", currency: currencyOf(b.currency) });
  if (JSON.stringify(a.fmt) !== JSON.stringify(b.fmt)) ops.push({ op: "set_result_format", format: formatOf(b.fmt) });
  if (JSON.stringify(a.hf) !== JSON.stringify(b.hf)) ops.push({ op: "set_header_footer", header_footer: hfOf(b) });
  return ops;
}

// 영역 하나의 결과 서식(W6-5 나머지): 영역에 저장된 서식(settings.region_formats[id])이 문서 기본을 이긴다. 없으면 문서 기본을 따른다(useDefault).
// 영역에서 고른 '자동'은 서식 없음이 아니라 문서 기본을 이기는 notation:auto 객체다 — 그래서 formatOf 의 null 을 { notation: "auto" } 로 바꿔 보낸다.
export function readRegion(settings = {}, id) {
  const stored = settings.region_formats?.[id], own = isObj(stored);
  return { useDefault: !own, fmt: own ? fmtModel(stored) : read(settings).fmt };
}
export function regionOps(id, a, b) {
  const was = a.useDefault ? null : formatOf(a.fmt) ?? { notation: "auto" };
  const now = b.useDefault ? null : formatOf(b.fmt) ?? { notation: "auto" };
  return JSON.stringify(was) === JSON.stringify(now) ? [] : [{ op: "set_result_format", region: id, format: now }];
}

// 서식 칸 여섯 개(문서 설정·영역 결과 서식이 같이 쓴다). 칸 모델 f 를 직접 고치고, setOff(true) 면 모든 칸을 잠근다(영역이 문서 기본을 따를 때).
function ui(document) {
  const h = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) k === "text" ? (e.textContent = v) : e.setAttribute(k, v);
    e.append(...kids);
    return e;
  };
  const row = (label, ...ctl) => h("label", { class: "bg-knob" }, h("span", { text: label }), ...ctl);
  const note = (text) => h("p", { class: "bg-note", text });
  const select = (label, map, value, set) => {
    const s = h("select", { "aria-label": label }, ...Object.entries(map).map(([k, v]) => h("option", { value: k, text: v })));
    s.value = value; s.onchange = () => set(s.value);
    return s;
  };
  const field = (label, value, set, attrs = {}) => {
    const i = h("input", { type: "text", "aria-label": label, ...attrs });
    i.value = value; i.onchange = () => set(i.value);
    return i;
  };
  const check = (label, on, set) => {
    const c = h("input", { type: "checkbox", "aria-label": label });
    c.checked = on; c.onchange = () => set(c.checked);
    return c;
  };
  return { h, row, note, select, field, check };
}
function fmtRows(U, f) {
  let off = false;
  const base = U.select("진법", BASES, f.base, (v) => { f.base = v; sync(); });
  const maxDen = U.field("분모 상한", f.max_den, (v) => { f.max_den = v; }, { inputmode: "numeric", placeholder: "예 1000" });
  const digits = U.field("자리 수(유효 숫자·소수 자리)", f.digits, (v) => { f.digits = v; }, { inputmode: "numeric", placeholder: "자동" });
  const zero = U.field("0 으로 볼 값(이보다 작으면 0)", f.zero_below, (v) => { f.zero_below = v; }, { inputmode: "decimal", placeholder: "없음" });
  const notation = U.select("결과 표기", NOTATIONS, f.notation, (v) => { f.notation = v; sync(); });
  const sync = () => {
    notation.disabled = digits.disabled = zero.disabled = off;
    base.disabled = off || f.notation !== "radix"; maxDen.disabled = off || f.notation !== "fraction";
  };
  sync();
  return { rows: [U.row("표기", notation), U.row("자리 수", digits), U.row("진법", base), U.row("분모 상한", maxDen), U.row("0 으로 볼 값", zero)], setOff: (v) => { off = v; sync(); } };
}

// 영역 결과 서식 대화상자 본문. '문서 기본 따르기'를 켜면 칸이 잠기고 저장하면 영역 서식이 지워진다(되돌리기 한 번에 풀림 — op 하나).
export function regionDialog(document, settings, id) {
  const start = readRegion(settings, id), draft = JSON.parse(JSON.stringify(start)), U = ui(document);
  const { rows, setOff } = fmtRows(U, draft.fmt);
  const follow = U.check("문서 기본 따르기", draft.useDefault, (v) => { draft.useDefault = v; setOff(v); });
  setOff(draft.useDefault);
  const el = U.h("div", { class: "bg-settings", role: "group", "aria-label": "영역 결과 서식" },
    U.note("이 영역의 결과 서식 — 문서 기본보다 앞섭니다(값은 그대로, 보이는 글만 바뀝니다)"),
    U.row("문서 기본 따르기", follow), ...rows);
  return { el, ops: () => regionOps(id, start, draft), model: draft };
}

// 대화상자 본문(ask 의 content). 취소는 그냥 버리면 되고(draft 는 복사본), ops() 가 저장할 편집을 돌려준다.
// `keep` 은 저장을 막은 뒤 다시 열 때 고치던 모델(칸을 그대로 둔다).
export function dialog(document, settings, keep = null) {
  const start = read(settings), draft = keep ?? JSON.parse(JSON.stringify(start)), U = ui(document);
  const { h, row, note, select, field, check } = U;
  const slots = (label, obj) => h("div", { class: "dopt-slots", role: "group", "aria-label": label }, ...SLOTS.map((k) => field(`${label} ${SLOT_LABEL[k]}`, obj[k], (v) => { obj[k] = v; }, { placeholder: SLOT_LABEL[k] })));
  const fmt = fmtRows(U, draft.fmt);
  const tolAttrs = { inputmode: "decimal", placeholder: String(TOL_DEFAULT) };
  // 환율표: 기준 화폐 칸은 환율 1 로 고정이라 잠근다(기준을 바꾸면 그 칸의 글은 보내지 않는다).
  const cur = draft.currency;
  const rateFields = Object.fromEntries(CURRENCIES.map((c) => [c, field(`환율 ${c}`, cur.rates[c], (v) => { cur.rates[c] = v; }, { inputmode: "decimal", placeholder: "기준 화폐 몇 단위" })]));
  const syncRates = () => CURRENCIES.forEach((c) => { rateFields[c].disabled = cur.base === "" || cur.base === c; });
  const rateNote = h("p", { class: "bg-note", role: "status", "aria-label": "환율표 안내" });
  const showRateNote = (text) => { rateNote.textContent = text; rateNote.hidden = text === ""; };
  showRateNote("");
  // 기준 화폐를 바꾸면 다른 환율을 새 기준으로 다시 계산해 칸에 보인다(rebase). 계산할 수 없으면 비우고 알린다.
  const currencyBase = select("기준 화폐", { "": "환율표 안 씀", ...Object.fromEntries(CURRENCIES.map((c) => [c, c])) }, cur.base, (v) => {
    const from = cur.base, r = rebase(cur, v);
    cur.base = r.base; cur.rates = r.rates;
    for (const c of CURRENCIES) rateFields[c].value = cur.rates[c];
    showRateNote(r.cleared ? `기준 화폐를 ${v} 로 바꿨는데 ${v} 환율이 비어 있어 환율 칸을 모두 비웠습니다 — 새 기준에 맞춰 다시 적으세요` : r.rebased ? `기준 화폐를 ${from} 에서 ${v} 로 바꿔 다른 환율을 ${v} 기준으로 다시 계산했습니다` : "");
    syncRates();
  });
  syncRates();
  const unitsNote = h("p", { class: "bg-note", role: "status", "aria-label": "단위계 안내" });
  const syncUnitsNote = () => { const t = problemOf(draft); unitsNote.textContent = t ?? ""; unitsNote.hidden = t === null; };
  syncUnitsNote();
  const el = h("div", { class: "bg-settings", role: "group", "aria-label": "문서 설정" },
    note("결과 서식 — 문서 전체 기본(영역마다 따로 정한 서식이 있으면 그게 이깁니다)"),
    ...fmt.rows,
    note("단위계 — 결과를 보여 주는 단위(값은 그대로)"),
    row("단위계", select("단위계", SYSTEMS_WITH_CUSTOM, draft.units, (v) => { draft.units = v; syncUnitsNote(); })),
    unitsNote,
    note("사용자 단위계 — 차원마다 결과를 보일 단위를 쉼표로 적습니다(예: mm, kN, MPa). 적은 차원만 바뀌고 나머지는 바탕 단위계를 따릅니다. 위 단위계에서 '사용자 단위계'를 고르면 쓰입니다"),
    row("이름", field("사용자 단위계 이름", draft.custom.name, (v) => { draft.custom.name = v; syncUnitsNote(); }, { placeholder: "예 구조" })),
    row("바탕", select("사용자 단위계 바탕", SYSTEMS, draft.custom.parent, (v) => { draft.custom.parent = v; })),
    row("단위 목록", field("사용자 단위계 단위 목록", draft.custom.picks, (v) => { draft.custom.picks = v; }, { placeholder: "mm, kN, MPa" })),
    note("환율표 — 기준 화폐를 고르고, 아래 화폐 1 단위가 기준 화폐 몇 단위인지 손으로 적습니다(인터넷 조회 없음). 표에 없는 화폐 단위를 쓰면 계산이 오류가 됩니다"),
    row("기준 화폐", currencyBase),
    rateNote,
    ...CURRENCIES.map((c) => row(`1 ${c} =`, rateFields[c])),
    note("계산 옵션 — 비우면 기본값, 수식에서 TOL·CTOL 이름으로 읽고 근 찾기·적분·미분 허용오차로 쓰입니다(0 초과 1 이하)"),
    row("TOL", field("TOL 허용오차", draft.tol, (v) => { draft.tol = v; }, tolAttrs)),
    row("CTOL", field("CTOL 수렴 허용오차", draft.ctol, (v) => { draft.ctol = v; }, { inputmode: "decimal", placeholder: "기본" })),
    note("머리글·바닥글 — {title} 제목 · {page} 쪽 · {pages} 전체 쪽 · {saved} 저장 날짜"),
    row("사용", check("머리글·바닥글 사용", draft.hf.enabled, (v) => { draft.hf.enabled = v; })),
    slots("머리글", draft.hf.header),
    slots("바닥글", draft.hf.footer),
    row("첫 쪽 다르게", check("첫 쪽 머리글·바닥글을 다르게", draft.hf.first_page_different, (v) => { draft.hf.first_page_different = v; })),
    slots("첫 쪽 머리글", draft.hf.firstHeader),
    slots("첫 쪽 바닥글", draft.hf.firstFooter),
    row("이어 보기", check("쪽 나누지 않고 이어 보기", draft.hf.continuous, (v) => { draft.hf.continuous = v; })));
  return { el, ops: () => toOps(start, draft), problem: () => problemOf(draft), model: draft };
}
// 대화상자를 여는 한 흐름: 저장은 batch 하나(= 한 번에 적용·한 번에 되돌리기)로 보내고, 앞 저장의 응답이 오기 전에는 열지 않는다
// (응답이 settings 를 새 값으로 맞춘 뒤에 열어야 옛 값을 보고 다시 저장해 앞 저장을 덮는 일이 없다). 결과: "saved"·"same"·"cancel"·"no-doc".
// 대화상자 안 Tab 순환 목록: 꺼진(disabled) 칸은 초점을 못 받아 Tab 이 거기서 멈추므로 뺀다(문서 설정·영역 결과 서식 공용, app.js ask 가 씀).
export const tabStops = (content, buttons) => [...(content ? content.querySelectorAll("input, select, button") : []), ...buttons].filter((e) => !e.disabled);
export function flow({ document, settings, edit, ask, docId = () => null }) {
  let saving = Promise.resolve();
  return async function open(region) { // region 이 있으면 그 수식 영역의 결과 서식 대화상자(편집 op 하나), 없으면 문서 설정
    await saving;
    const current = settings();
    if (!current) return "no-doc";
    let d = region ? regionDialog(document, current, region) : dialog(document, current);
    const openedOn = docId();
    for (;;) {
      if ((await ask(d.el, region)) !== "저장") return "cancel";
      if (region || !d.problem()) break;
      d = dialog(document, current, d.model); // 알릴 문제가 있으면 저장하지 않고 고치던 칸 그대로 다시 연다(안내는 칸 위에 보인다)
    }
    if (docId() !== openedOn) return "stale"; // 떠 있는 사이 문서가 바뀌면 같은 id 의 다른 문서 영역에 들어가므로 보내지 않는다
    const ops = d.ops();
    if (!ops.length) return "same";
    saving = Promise.resolve(edit(region ? ops[0] : { op: "batch", ops })).catch(() => {});
    await saving;
    return "saved";
  };
}
if (typeof window !== "undefined") window.padDocOpts = { tabStops, read, toOps, dialog, flow, readRegion, regionOps, regionDialog, rebase };
