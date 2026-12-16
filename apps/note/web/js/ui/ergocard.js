// 앱 사이 링크 카드(R0726 연동 2단계, ErgoDesigner docs/연동.md §2·§8 N2): 패드·허브 링크 조각을 누르면 지금 값·상태를 작은 카드로 보여 주고, 패드 값이 바뀌었으면 [새 값으로] 로 이름표만 고쳐 쓴다.
// 값은 껍데기 `ergo_peek(uri)` 가 카드를 열 때 한 번만 가져온다(마우스를 올려도 부르지 않는다 — 사용자 답 2026-12-04). 저절로 고쳐 쓰지 않는다: 마크다운이 동기화 충돌을 덜 만들고, 폰·단독판에서도 같은 글이 보이고, 계산서가 지워져도 값이 남는다.
// 이 파일의 순수 함수(`normLabel`·`cardModel`·`replaceLinkLabel`)는 DOM 없이 시험한다(tests/js/ergocard.test.mjs).

import { ymd } from "../datefmt.js"; // 날짜 글은 한 곳(datefmt)에서만 만든다
import { maskCode, scanMdLinks } from "../links.js"; // 코드·머리말·주석을 가리는 노트의 글 읽기(링크 찾기와 같은 자리)

/** 이름표 비교용: 공백을 한 칸으로 줄이고 앞뒤를 뗀다(패드 `[링크 복사]` 가 이름표를 같은 규칙으로 만든다) */
export const normLabel = (s) => String(s ?? "").replace(/\s+/g, " ").trim();

const unescapeMd = (s) => String(s).replace(/\\(.)/g, "$1");
// 이름표의 마크다운 기호(`\ [ ] * ` $ = ~ _`)는 이스케이프한다 — 패드 값(`d = 50 mm`·`a_b`)이 굵게·수식·취소선으로 읽히지 않게. 읽을 때는 `unescapeMd` 가 되돌린다.
const escLabel = (label) => String(label).replace(/[\\[\]*`$=~_]/g, "\\$&").replace(/\s+/g, " ").trim() || "링크";

/** `ergo_peek` 답과 눌린 조각(앱·링크 글자·보이는 이름표)으로 카드에 쓸 모양을 만든다.
 *  state: `same`(값이 같음)·`changed`(패드 값 바뀜 — `newLabel` 이 새 이름표)·`gone`(문서·영역·항목이 없음)·`error`·`none`(보여 줄 값 없음)·`info`(허브 항목 상태)·`doc`(문서 링크).
 *  `lines` 는 카드에 한 줄씩 쓰는 글, `where` 는 값이 어디서 왔는지(열린 화면·저장된 문서). */
export function cardModel(app, peek, chip) {
  let label = normLabel(chip?.label);
  if (!peek || typeof peek !== "object") return { state: "error", lines: ["답을 받지 못했어요"] };
  if (app === "pad") {
    if (!peek.found) return { state: "gone", lines: ["패드 문서를 찾을 수 없어요"] };
    if (peek.region_found === false) return { state: "gone", lines: ["문서에 그 영역이 없어요"] };
    const hasRegion = /#./.test(String(chip?.uri ?? ""));
    if (!hasRegion) return { state: "doc", lines: [peek.open ? "문서가 열려 있어요" : "패드 문서 링크예요"] };
    if (peek.needs_open) return { state: "none", lines: ["패드에서 열어야 구할 수 있어요", "기호·파이썬 계산은 [열기]로 패드에서 확인하세요"] }; // 닫힌 문서의 기호·파이썬 영역(저장된 답이 없을 때)
    if (peek.error) return { state: "error", lines: ["지금 값을 구하지 못했어요", String(peek.error)] };
    if (peek.label == null) return { state: "none", lines: ["이 영역은 보여 줄 값이 없어요"] };
    const where = peek.open ? "열려 있는 화면의 값" : "저장된 문서에서 계산한 값";
    // 같은 링크가 글에 여럿이면 원문 이름표 중 하나라도 새 값과 다를 때 '값 바뀜'(화면 순번에 기대지 않는다 — 실시간 미리보기의 본문 링크는 조각이 아니다)
    const stale = (Array.isArray(chip?.labels) && chip.labels.length ? chip.labels : [chip?.label]).map(normLabel).find((l) => l !== normLabel(peek.label));
    if (stale === undefined) return { state: "same", lines: [`지금 값: ${peek.label}`, "링크의 이름표와 같아요"], where };
    label = stale;
    return { state: "changed", lines: [`링크: ${label}`, `지금: ${peek.label}`], where, newLabel: peek.label };
  }
  // 허브: 상태만 보인다(이름표를 고쳐 쓰지 않는다)
  if (!peek.found) return { state: "gone", lines: ["허브에서 찾을 수 없어요"] };
  const kind = { task: "할 일", memo: "메모", meeting: "회의", schedule: "일정" }[peek.kind] || "항목";
  if (peek.deleted) return { state: "gone", lines: [`${kind}: ${peek.title || ""}`.trim(), "휴지통에 있어요"] };
  const lines = [`${kind}: ${peek.title || "(제목 없음)"}`];
  if (peek.kind === "task") {
    lines.push(`${peek.done ? "완료" : "진행 중"}${peek.column ? ` · ${peek.column}` : ""}`);
    if (peek.due) lines.push(`마감 ${peek.due}`);
  } else {
    const when = [peek.date, [peek.start, peek.end].filter(Boolean).join("–")].filter(Boolean).join(" ");
    if (when) lines.push(when);
  }
  return { state: "info", lines };
}

/** 링크 비교용 글: 머리글(`ergo://`)과 앱 이름만 소문자로, 퍼센트 부호화의 16진수는 대문자로 맞춘다. **경로 글자는 대소문자를 구분한다**(`a.md` 와 `A.md` 는 다른 노트·문서). */
export function normUri(h) {
  return String(h).trim().replace(/^<|>$/g, "").replace(/ /g, "%20").replace(/^ergo:\/\/(\w+)\//i, (_, app) => `ergo://${app.toLowerCase()}/`).replace(/%[0-9a-f]{2}/gi, (m) => m.toUpperCase());
}

// 4칸·탭으로 들여 쓴 코드 블록 줄인가: 앞 줄이 빈 줄이거나 같은 코드 블록이고, 목록 항목 안의 이어 쓴 줄이 아닐 때
function indentedCodeLines(text) {
  const lines = String(text).split("\n");
  const code = new Set();
  let inList = false, prevBlank = true, inCode = false;
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i];
    const blank = !l.trim();
    const indented = /^(?: {4}|\t)/.test(l);
    if (!blank && indented && (prevBlank || inCode) && !inList) { code.add(i); inCode = true; }
    else if (!blank) {
      inCode = false;
      if (!indented) inList = /^\s{0,3}(?:[-*+]|\d+[.)])\s/.test(l) ? true : (prevBlank ? false : inList);
    }
    prevBlank = blank;
  }
  return code;
}

/** 글 속 마크다운 링크 중 **코드(줄 안·울타리 ``` 와 ~~~ 어느 길이든·들여 쓴 것)·머리말·HTML 주석 안이 아닌** 것만(노트의 `maskCode`·`scanMdLinks` 가 준 범위). 그림(`![`)은 뺀다. */
export function linksIn(text) {
  const src = String(text);
  const lineAt = (pos) => { let n = 0; for (let i = src.indexOf("\n"); i >= 0 && i < pos; i = src.indexOf("\n", i + 1)) n++; return n; };
  const indented = indentedCodeLines(src);
  // 백슬래시로 이스케이프한 백틱(`\``)은 코드 표지가 아니다(마크다운 규칙) — 가리기 전에 같은 길이의 다른 글자로 바꿔 두고, 이름표·주소 글은 원문에서 다시 읽는다
  const masked = maskCode(src.replace(/\\`/g, "\\_"));
  return scanMdLinks(masked).filter((l) => !l.bang && !indented.has(lineAt(l.start))).map((l) => {
    const raw = src.slice(l.destStart, l.destEnd);
    return { ...l, label: src.slice(l.start + l.bang.length + 1, l.start + l.bang.length + 1 + l.label.length), href: raw.startsWith("<") ? raw.slice(1, -1) : raw };
  });
}

/** 글에서 `uri` 를 가리키는 모든 링크의 이름표 **원문**(마크다운 소스, 이스케이프를 푼 글) 목록 — 카드가 '값 바뀜' 을 이 글로 가린다(렌더된 글이 아니라). 없으면 빈 목록. */
export function findLinkLabels(text, uri) {
  const want = normUri(uri);
  return linksIn(text).filter((l) => normUri(l.href) === want).map((l) => unescapeMd(l.label));
}

/** 노트 글에서 `uri` 를 가리키는 마크다운 링크의 이름표를 `newLabel` 로 고쳐 쓴다(다른 글자는 그대로). 같은 링크가 여럿이면 모두 고친다 — [새 값으로] 가 한 번의 편집이라 한 곳만 고르는 길이 없다.
 *  같은 링크는 **모두** 고친다(화면 순번으로 한 조각만 고르면 본문 링크·카드 조각이 어긋난다). `패드 YYYY-MM-DD` 꼴 이름표(제목)는 오늘 날짜로 갱신한다. 코드(줄 안·울타리·들여 쓴 것)·머리말·HTML 주석 안은 건드리지 않는다. 돌려주는 값: `{text, count}`(고친 곳 수). */
export function replaceLinkLabel(text, uri, newLabel, now = new Date()) {
  const src = String(text);
  const want = normLabel(newLabel), target = normUri(uri);
  const hits = linksIn(src).filter((l) => normUri(l.href) === target && normLabel(unescapeMd(l.label)) !== want);
  let out = src;
  for (const l of hits.reverse()) { // 뒤에서부터 고쳐 앞 자리가 안 밀린다
    const labelAt = l.start + l.bang.length + 1;
    const tail = out.slice(l.destEnd, l.end).replace(/"패드 \d{4}-\d{2}-\d{2}"/, `"패드 ${ymd(now)}"`);
    out = out.slice(0, labelAt) + escLabel(newLabel) + out.slice(labelAt + l.label.length, l.destEnd) + tail + out.slice(l.end);
  }
  return { text: out, count: hits.length };
}

/** 카드 DOM 을 만든다(요소 만들기·붙이기는 호출한 쪽 몫). `model` 은 `cardModel` 의 답, `act` 는 {open, newValue, close}. */
export function cardBody(doc, app, model, act) {
  const mk = (tag, cls, text) => { const e = doc.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const root = mk("div", `ergo-card state-${model.state}`);
  root.setAttribute("role", "dialog");
  root.setAttribute("aria-label", `${app === "pad" ? "패드" : "허브"} 링크 상태`);
  if (model.state === "changed") root.append(mk("div", "ergo-card-flag", "값 바뀜"));
  for (const l of model.lines) root.append(mk("div", "ergo-card-line", l));
  if (model.where) root.append(mk("div", "ergo-card-where", model.where));
  const row = mk("div", "ergo-card-actions");
  const btn = (label, kind, fn) => { const b = mk("button", `ghost-btn${kind ? " " + kind : ""}`, label); b.type = "button"; b.addEventListener("click", fn); row.append(b); return b; };
  if (model.state === "changed") btn("새 값으로", "primary", () => act.newValue(model.newLabel));
  btn("열기", "", () => act.open());
  btn("닫기", "", () => act.close());
  root.append(row);
  return root;
}

/** 조각 `a` 아래에 카드를 띄운다. `deps`: peek(uri) → 답, open(uri), newValue({uri,label}) → 고쳐 썼는지, toast(글, 종류). 한 번에 카드 하나 — 다른 조각을 누르거나 Esc·바깥 누름·스크롤이면 닫는다. */
export function showErgoCard(w, a, deps) {
  const doc = w.document;
  closeErgoCard(w);
  const uri = a.dataset.ergo || a.getAttribute("href");
  const app = a.dataset.ergoApp || (/^ergo:\/\/(\w+)\//i.exec(uri) || [])[1]?.toLowerCase();
  const labels = deps.sourceLabels ? deps.sourceLabels(uri) : null; // 이 노트 글 속 같은 링크의 이름표 원문 모두(없으면 눌린 조각의 보이는 글로)
  const chip = { uri, label: a.textContent, labels }; // 이름표 원문(마크다운 소스)이 있으면 그것으로 견준다 — 렌더된 글은 굵게·수식 표시가 빠진다
  const card = doc.createElement("div");
  card.className = "ergo-card state-wait";
  card.setAttribute("role", "dialog");
  card.textContent = "값을 확인하는 중…";
  doc.body.append(card);
  w.__ergoCard = { el: card, a };
  const place = (el) => {
    const r = a.getBoundingClientRect();
    const vw = w.innerWidth || 800, vh = w.innerHeight || 600;
    el.style.left = `${Math.max(8, Math.min(r.left, vw - (el.offsetWidth || 260) - 8))}px`;
    const below = r.bottom + 6, h = el.offsetHeight || 120;
    el.style.top = `${below + h > vh - 8 ? Math.max(8, r.top - h - 6) : below}px`;
  };
  place(card);
  const alive = () => w.__ergoCard && w.__ergoCard.el === card;
  const act = {
    open: () => { closeErgoCard(w); Promise.resolve(w.__ergo.invoke("ergo_open", { uri })).catch((e) => deps.toast(`링크를 열지 못했어요: ${(e && e.message) || e}`, "warn", 6000)); },
    close: () => closeErgoCard(w),
    newValue: async (label) => {
      let ok = false;
      try { ok = await deps.newValue({ uri, label }); } catch (e) { deps.toast(`이름표를 고치지 못했어요: ${(e && e.message) || e}`, "warn", 6000); }
      if (ok) closeErgoCard(w);
    },
  };
  Promise.resolve().then(() => deps.peek(uri)).then(
    (peek) => ({ ok: true, peek }),
    (e) => ({ ok: false, e }),
  ).then((r) => {
    if (!alive()) return; // 그 사이 닫혔거나 다른 조각을 눌렀다
    const msg = r.ok ? "" : String((r.e && r.e.message) || r.e);
    const model = r.ok ? cardModel(app, r.peek, chip)
      : /패드 문서가 없어요|문서를 찾을 수 없/.test(msg) ? { state: "gone", lines: ["패드 문서를 찾을 수 없어요"] } // 지워졌거나 옮겨진 문서 — 오류가 아니라 '없음'
      : { state: "error", lines: ["지금 값을 가져오지 못했어요", msg] };
    const next = cardBody(doc, app, model, act);
    card.replaceWith(next);
    w.__ergoCard = { el: next, a };
    place(next);
    const first = next.querySelector("button");
    if (first && first.focus) first.focus();
  });
  return card;
}

/** 떠 있는 카드를 닫는다(없으면 아무 일 없음) */
export function closeErgoCard(w) {
  const c = w.__ergoCard;
  if (!c) return false;
  w.__ergoCard = null;
  if (c.el && c.el.remove) c.el.remove();
  if (c.a && c.a.focus && c.a.isConnected) c.a.focus();
  return true;
}
