// 쪽 나눔·머리글/바닥글·자동 목차의 순수 계산(P2-X3, 계획서 Q-H). DOM 을 만지는 일은 print.js 가 하고, 여기는 값만 다룬다 — node 에서 그대로 시험한다.
// 쪽은 인쇄 창이 직접 나눈다: 영역 높이를 재어(print.js) paginate 로 쪽 번호를 정하고, 머리글·바닥글·목차 쪽 번호가 그 쪽과 일치한다.

export const BREAK_TAG = "쪽나눔"; // 이 태그가 붙은 영역은 새 쪽에서 시작한다 [사용자 2026-11-09]
export const TOC_TAG = "목차"; // 이 태그가 붙은 영역 자리에 자동 목차를 그린다 [사용자 2026-11-09]
export const MARGIN_MM = 15; // pad-app/src/print.rs MARGIN 과 같아야 한다
export const HF_MM = 8; // 머리글·바닥글 띠 높이 [사용자 2026-11-09]
export const SLACK_MM = 1; // 쪽 본문 높이에서 빼는 여유(측정 오차로 빈 쪽이 생기지 않게) [사용자 2026-11-09]
const PX_PER_MM = 96 / 25.4;

export const mmToPx = (mm) => mm * PX_PER_MM;

// 쪽 본문(머리·바닥 띠 사이)에 쓸 수 있는 높이(px).
export const bodyHeightPx = (pageHeightMm) => mmToPx(pageHeightMm - 2 * MARGIN_MM - 2 * HF_MM - SLACK_MM);

const slot = (v) => ({ left: "", center: "", right: "", ...(typeof v === "string" ? { left: v } : v && typeof v === "object" ? v : {}) });

// Q-H ①: 머리 왼쪽 제목·오른쪽 '쪽 n / N', 바닥 왼쪽 저장 날짜. Q-H ②(비움)는 false·null·enabled:false.
export const DEFAULT_HF = { header: { left: "{title}", right: "쪽 {page} / {pages}" }, footer: { left: "{saved}" } };

// 문서 meta.header_footer(JSON 원문 글 또는 값) → { header, footer, firstDifferent, first:{header,footer}, continuous }.
// 없음(undefined·빈 글)은 기본값, JSON 이 아닌 글은 머리글 왼쪽 글.
export function resolveHF(raw) {
  let v = raw;
  if (typeof v === "string") {
    try {
      v = v.trim() === "" ? DEFAULT_HF : JSON.parse(v);
    } catch {
      v = { header: v };
    }
  }
  if (v === undefined) v = DEFAULT_HF;
  const off = !v || typeof v !== "object" || v.enabled === false;
  const o = off ? {} : v;
  const first = o.first || {};
  return {
    header: slot(o.header),
    footer: slot(o.footer),
    firstDifferent: !off && !!o.first_page_different,
    first: { header: slot(first.header), footer: slot(first.footer) },
    continuous: !off && !!o.continuous,
  };
}

// 쪽 번호 page(1부터)에 쓸 머리·바닥 칸.
export const hfFor = (cfg, page) => (page === 1 && cfg.firstDifferent ? cfg.first : cfg);

export function expand(text, vars) {
  return String(text).replace(/\{(title|page|pages|saved)\}/g, (_, k) => String(vars[k] ?? ""));
}

export function savedDate(ms) {
  const d = new Date(ms);
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}`;
}

// items: [{ h: 높이 px, brk: 새 쪽에서 시작 }]. 한 쪽(avail px)에 위에서 아래로 채운다. 영역은 쪼개지 않고, 쪽보다 큰 영역은 혼자 여러 쪽을 쓴다.
// 반환 { start: 영역별 시작 쪽(1부터), pages: 전체 쪽 수 }. 영역이 없으면 1쪽.
export function paginate(items, avail) {
  let page = 1;
  let y = 0;
  const start = [];
  for (const { h, brk, pages } of items) {
    if (y > 0 && (brk || y + h > avail)) {
      page += 1;
      y = 0;
    }
    start.push(page);
    if (pages > 1) { // 쪽 수를 이미 정수로 센 덩이(자유 배치 구역): px 로 곱했다 나누며 생기는 부동소수 오차로 빈 쪽이 붙지 않게 한다
      page += pages - 1;
      y = avail;
    } else if (h > avail) {
      const extra = Math.ceil(h / avail) - 1;
      page += extra;
      y = h - extra * avail;
    } else y += h;
  }
  return { start, pages: page };
}

// 자유 배치 구역 한 덩이를 쪽에 놓는다(mm). items: [{ y, h }](구역 안 위에서 잰 자리·잰 높이), avail: 쪽 본문 높이.
// 화면 자리 그대로 y 를 쪽 높이로 나눠 쪽을 정하고, 쪽 끝에 걸치는 영역은 자르지 않고 다음 쪽 맨 위로 넘긴다. 쪽보다 큰 영역은 맨 위에서 아래 쪽으로 이어진다.
// 반환 { pages, at: [{ page(0부터), top }] }. 넘겨진 영역이 그 쪽의 다른 영역과 겹치는 것은 막지 않는다(겹침 막기는 안 하는 결정).
export function layoutCanvas(items, avail) {
  let pages = 1;
  const at = items.map(({ y, h }) => {
    let page = Math.max(0, Math.floor(y / avail));
    let top = y - page * avail;
    if (top > 0 && top + h > avail) {
      page += 1;
      top = 0;
    }
    pages = Math.max(pages, page + Math.max(1, Math.ceil((top + h) / avail - 1e-9))); // 쪽 경계에 딱 맞는 높이가 부동소수 오차로 한 쪽 더 세이지 않게
    return { page, top };
  });
  return { pages, at };
}

// 자유 배치 구역에서 자리(canvas)가 없는 영역을 맨 아래 빈 자리에 쌓아 보여 줄 자리를 계산한다. 편집(set_layout)은 만들지 않는다 — 화면·인쇄가 같은 자리를 쓰고,
// 사용자가 그 영역을 옮기거나 크기를 바꿀 때 이 자리를 기준으로 set_layout 한 번이 나간다.
// items: 구역 영역들 [{ id, canvas, h }](h 는 실제 그려진 높이 mm, 못 쟀으면 없음 — 놓인 영역도 저장된 canvas.h 보다 크면 실제 높이로 바닥을 잡는다). 반환 Map(id → canvas), 자리 없는 영역만.
export const FREE_W_MM = 170; // 새 영역 기본 폭 [AI 제안]
export const FREE_H_MM = 20; // 높이를 못 쟀을 때 [AI 제안]
export const FREE_GAP_MM = 5; // 쌓을 때 띄우는 간격 [AI 제안]
const mm1 = (n) => Math.round(n * 10) / 10;
const placedCanvas = (c) => !!c && [c.x, c.y, c.w, c.h].every(Number.isFinite) && c.w >= 0 && c.h >= 0;
export function stackFree(items) {
  let y = 0;
  for (const it of items) if (placedCanvas(it.canvas)) y = Math.max(y, it.canvas.y + Math.max(it.canvas.h, Number.isFinite(it.h) ? it.h : 0));
  const out = new Map();
  for (const it of items) {
    if (placedCanvas(it.canvas)) continue;
    const h = Number.isFinite(it.h) && it.h > 0 ? mm1(it.h) : FREE_H_MM;
    const top = y ? mm1(y + FREE_GAP_MM) : 0;
    out.set(it.id, { x: 0, y: top, w: FREE_W_MM, h });
    y = top + h;
  }
  return out;
}

// 글 영역 body(ProseMirror JSON)의 제목 노드 →[{ level, text }]. 글 속 인라인 수식은 latex 로 대신한다.
export function headingsOfBody(body) {
  const out = [];
  const textOf = (n) => (n.type === "text" ? n.text || "" : n.type === "math_inline" ? n.attrs?.latex || "" : (n.content || []).map(textOf).join(""));
  const walk = (n) => {
    if (!n) return;
    if (n.type === "heading") {
      const text = textOf(n).trim();
      if (text) out.push({ level: Number(n.attrs?.level) || 1, text });
    } else (n.content || []).forEach(walk);
  };
  walk(body);
  return out;
}

// 문서 전체 제목 목록: [{ level, text, regionId }]. 목차 자리 영역 자신은 건너뛴다.
export function headingsOf(regions) {
  const out = [];
  for (const r of regions) {
    if ((r.tags || []).includes(TOC_TAG) || !r.body) continue;
    for (const h of headingsOfBody(r.body)) out.push({ ...h, regionId: r.id });
  }
  return out;
}

