// 실시간 미리보기 분석(2차 A, 3차 B 넓힘 — 순수 함수): 줄마다 숨길 md 기호·꾸밈 클래스·대신 보일 위젯을 낸다.
// CodeMirror 쪽(livepreview.js)은 이 결과를 Decoration 으로 바꾸기만 한다. 글은 바꾸지 않는다.
// 3차 B: 줄 끝 숨은 표시({.red} 등)는 블록 전체에 색 클래스를 주고 표시 글자는 숨긴다. 카드 줄(끼움·그림·파일·페이지·북마크),
// 위젯 펜스(목차·Mermaid·진행도·버튼)·수식 블록은 자리(region)로 낸다. 콜아웃 [!종류|아이콘]·토글 제목(toggle-h1~3).
import { parseBlocks, flatBlocks, splitColumns } from "./model.js";
import { parseMarks, cardOf, TOGGLE_HEADINGS } from "./notion.js";
import { readColumns } from "./columns.js";
import { codeSpans } from "../links.js";

const CALLOUT_HEAD = /^( {0,3}> ?\[!([\w-]+)(?:\|([^\]\n]*))?\])([+-]?)([ \t]*)(.*)$/;
/** 카드 콜아웃(사용자 2026-10-24 노트 안 카드): 글 카드 [!card]·페이지 카드 [!card-page] */
export const CARD_KINDS = new Set(["card", "card-page"]);
const PAGE_LINK = /^\s*!?\[\[([^\]|#\n]+)(?:#[^\]|\n]*)?(?:\|([^\]\n]*))?\]\]\s*$/;
/** 페이지 카드 콜아웃 → {target, alias} (링크 하나만 있을 때) */
export function pageCardOf(lines, start, end) {
  const head = CALLOUT_HEAD.exec(lines[start]);
  if (!head || head[2].toLowerCase() !== "card-page") return null;
  const parts = [head[6]];
  for (let i = start + 1; i <= end; i++) parts.push(lines[i].replace(/^ {0,3}> ?/, ""));
  const filled = parts.filter((t) => t.trim());
  if (filled.length !== 1) return null;
  const m = PAGE_LINK.exec(filled[0]);
  return m ? { target: m[1].trim(), alias: (m[2] || "").trim() } : null;
}
export const CALLOUT_TITLES = { card: "제목", "card-page": "노트 이름을 쓰면 고르기", note: "메모", tip: "도움말", warning: "주의", info: "정보", danger: "위험", question: "질문", todo: "할 일", example: "예", "toggle-h1": "제목", "toggle-h2": "제목", "toggle-h3": "제목" };
/** 위젯으로 바꿔 보일 펜스 언어 → 자리 종류 */
export const WIDGET_LANGS = { toc: "toc", mermaid: "mermaid", diagram: "mermaid", progress: "progress", "odyssey-button": "button",
  // 꾸미는 홈의 살아 있는 블록(사용자 2026-10-25) — 그리기는 앱(blockHost.renderHomeBlock)
  "home-today": "home", "home-recent": "home", "home-favorites": "home", "home-changed": "home", "home-pages": "home",
  calc: "calc" }; // 4차 계산식: 결과·도구막대 위젯(calcview.js)

/**
 * 문서 전체를 한 번 훑어 줄마다 맥락을 단다.
 * 돌려줌 {info: [{ctx, kind, ...}], regions: [{type, start, end, ...}], lines}
 *  ctx: normal·fm·fence-open·fence·fence-close / callout: head·body / quote
 *  info 에 더 붙는 것: fg·bg(블록 색), mark([a,b] 숨길 표시 자리), card(카드 줄)
 *  regions.type: columns·fold·toc·mermaid·progress·button·math·pagecard·cardbox·table
 */
export function scanDoc(text) {
  const tree = parseBlocks(text);
  const n = tree.lines.length;
  const info = Array.from({ length: n }, () => ({ ctx: "normal" }));
  const regions = [];
  for (const b of flatBlocks(tree)) {
    if (b.kind === "frontmatter") for (let i = b.start; i <= b.end; i++) info[i] = { ctx: "fm" };
    else if (b.kind === "code" || b.kind === "columns" || b.kind === "db") {
      const closed = b.end > b.start && /^ *(`{3,}|~{3,})[ \t]*$/.test(tree.lines[b.end]);
      info[b.start] = { ctx: "fence-open", lang: b.lang || "" };
      for (let i = b.start + 1; i <= b.end; i++) info[i] = { ctx: "fence", lang: b.lang || "" };
      if (closed) info[b.end] = { ctx: "fence-close" };
      if (b.kind === "columns" && closed) {
        // parts: 열마다 원래 줄(앞뒤 빈 줄 포함)과 문서 속 첫 줄 번호 — 열 안 블록을 끌 때 줄 번호를 맞춘다
        const c = readColumns(tree.lines, b.start, b.end);
        const parts = [];
        let base = b.start + 1;
        for (const col of c.cols) { parts.push({ text: col.join("\n"), base }); base += col.length + 1; }
        regions.push({ type: "columns", start: b.start, end: b.end, cols: splitColumns(tree.lines.slice(b.start + 1, b.end).join("\n")), parts, widths: c.widths });
      }
      const w = WIDGET_LANGS[b.lang];
      if (w && closed) regions.push({ type: w, start: b.start, end: b.end, lang: b.lang, source: tree.lines.slice(b.start + 1, b.end).join("\n") });
    } else if (b.kind === "math") {
      const src = tree.lines.slice(b.start, b.end + 1).join("\n").replace(/^ {0,3}\$\$/, "").replace(/\$\$\s*$/, "").trim();
      const closed = b.end > b.start ? /\$\$\s*$/.test(tree.lines[b.end]) : /^ {0,3}\$\$.+\$\$\s*$/.test(tree.lines[b.start]);
      for (let i = b.start; i <= b.end; i++) info[i] = { ctx: "math" };
      if (closed) regions.push({ type: "math", start: b.start, end: b.end, source: src });
    } else if (b.kind === "callout") {
      const th = TOGGLE_HEADINGS[b.callout] || 0;
      const head = CALLOUT_HEAD.exec(tree.lines[b.start]);
      const box = CARD_KINDS.has(b.callout) ? b.callout : "";
      info[b.start] = { ctx: "callout", role: "head", kind: b.callout, fold: b.fold, first: true, last: b.end === b.start, th, box, icon: head && head[3] ? head[3] : "" };
      for (let i = b.start + 1; i <= b.end; i++) info[i] = { ctx: "callout", role: "body", kind: b.callout, last: i === b.end, th, box };
      // 글 카드(사용자 2026-10-25): 맨 위 층 [!card] 는 통째 위젯 자리 — '원문 고치기'로만 원문(원문 수정 켬이면 livepreview 가 뺀다)
      if (box === "card" && !b.parent) regions.push({ type: "cardbox", start: b.start, end: b.end, source: tree.lines.slice(b.start, b.end + 1).join("\n") });
      if (box === "card-page" && !b.parent) {
        const pc = pageCardOf(tree.lines, b.start, b.end);
        if (pc) regions.push({ type: "pagecard", start: b.start, end: b.end, target: pc.target, alias: pc.alias, icon: head && head[3] ? head[3] : "" });
      }
      if (b.fold === "-" && b.end > b.start) regions.push({ type: "fold", head: b.start, start: b.start + 1, end: b.end });
    } else if (b.kind === "table" && !b.parent) {
      regions.push({ type: "table", start: b.start, end: b.end, source: tree.lines.slice(b.start, b.end + 1).join("\n") }); // 사용자 2026-10-24 표 위젯
    } else if (b.kind === "quote") {
      for (let i = b.start; i <= b.end; i++) info[i] = { ctx: "quote" };
    } else if (b.kind === "paragraph" && b.start === b.end && !b.parent) {
      const card = cardOf(tree.lines[b.start]);
      if (card) info[b.start].card = card;
    }
  }
  // 블록 색: 첫 줄 끝 표시 → 블록 모든 줄(맨 위 층부터, 안쪽이 바깥을 덮는다)
  for (const b of flatBlocks(tree)) {
    if (b.kind === "frontmatter" || b.kind === "hr") continue;
    const mk = parseMarks(tree.lines[b.start]);
    if (!mk) continue;
    info[b.start].mark = [mk.from, mk.to];
    if (!mk.fg && !mk.bg) continue;
    for (let i = b.start; i <= b.end; i++) { if (mk.fg) info[i].fg = mk.fg; if (mk.bg) info[i].bg = mk.bg; }
  }
  return { info, regions, lines: tree.lines };
}

/** 줄 안 꾸밈: 숨길 범위 hide[[a,b]]·꾸밈 marks[[a,b,cls]]·바꿀 위젯 widgets[{from,to,type:"math-inline",source}] (줄 안 위치) */
export function inlineOps(text, from = 0, to = text.length) {
  const hide = [], marks = [], widgets = [];
  const taken = new Array(text.length).fill(false);
  for (let k = to; k < text.length; k++) taken[k] = true; // 줄 끝 표시 자리는 건드리지 않는다
  const free = (a, b) => { for (let k = a; k < b; k++) if (taken[k]) return false; return true; };
  const take = (a, b) => { for (let k = a; k < b; k++) taken[k] = true; };
  let m;
  // 1. 줄 안 코드
  // 정규식 되짚기는 닫히지 않은 긴 백틱에서 제곱 시간 — 읽기 화면과 같은 백틱 짝 찾기
  for (const [sa, sb, t] of codeSpans(text.slice(from))) {
    const a = from + sa, b = from + sb;
    if (!free(a, b)) continue;
    hide.push([a, a + t], [b - t, b]);
    marks.push([a + t, b - t, "cm-lp-code"]);
    take(a, b);
  }
  // 1-2. 줄 안 수식 $…$ → 수식 위젯(4차 ①, 읽기 화면 markdown.js 와 같은 규칙)
  const mathRe = /(?<![$\\])\$(?=\S)([^$\n]*?\S)\$(?![\d$])/g;
  mathRe.lastIndex = from;
  while ((m = mathRe.exec(text))) {
    const a = m.index, b = a + m[0].length;
    if (!free(a, b)) continue;
    widgets.push({ from: a, to: b, type: "math-inline", source: m[1] });
    take(a, b);
  }
  // 2. 위키 링크 [[대상#곳|별칭]] — 보이는 글만 남긴다
  const wikiRe = /(!?)\[\[([^\[\]\n]+?)\]\]/g;
  wikiRe.lastIndex = from;
  while ((m = wikiRe.exec(text))) {
    const a = m.index, b = a + m[0].length;
    if (!free(a, b)) continue;
    const inner = m[2];
    const open = a + m[1].length + 2;
    const bar = inner.search(/(?<!\\)\|/);
    if (bar >= 0) {
      hide.push([a, open + bar + 1]);
      marks.push([open + bar + 1, b - 2, "cm-lp-link"]);
    } else {
      hide.push([a, open]);
      marks.push([open, b - 2, "cm-lp-link"]);
    }
    hide.push([b - 2, b]);
    take(a, b);
  }
  // 3. md 링크 [글](주소)
  const linkRe = /(!?)\[([^\[\]\n]+)\]\(([^)\s]+)(?:\s+"[^"\n]*")?\)/g;
  linkRe.lastIndex = from;
  while ((m = linkRe.exec(text))) {
    const a = m.index, b = a + m[0].length;
    if (!free(a, b) || m[1]) continue;
    const labelEnd = a + 1 + m[2].length;
    hide.push([a, a + 1], [labelEnd, b]);
    marks.push([a + 1, labelEnd, "cm-lp-link"]);
    take(a, b);
  }
  // 4. 밑줄 <u>…</u> (서식 도구막대가 넣는 것)
  const uRe = /<u>(?=\S)(.+?)<\/u>/g;
  uRe.lastIndex = from;
  while ((m = uRe.exec(text))) {
    const a = m.index, b = a + m[0].length;
    if (!free(a, b)) continue;
    hide.push([a, a + 3], [b - 4, b]);
    marks.push([a + 3, b - 4, "cm-lp-u"]);
    take(a, a + 3); take(b - 4, b);
  }
  // 5. 강조: **굵게**·__굵게__·*기울임*·_기울임_·~~지움~~·==형광==
  const pairs = [
    [/\*\*(?=\S)(.+?\S)\*\*/g, 2, "cm-lp-strong"],
    [/(?<![\p{L}\p{N}_])__(?=\S)(.+?\S)__(?![\p{L}\p{N}_])/gu, 2, "cm-lp-strong"],
    [/~~(?=\S)(.+?\S)~~/g, 2, "cm-lp-strike"],
    [/==(?=\S)(.+?\S)==/g, 2, "cm-lp-mark"],
    [/(?<!\*)\*(?=[^\s*])(.+?[^\s*])\*(?!\*)/g, 1, "cm-lp-em"],
    [/(?<![\p{L}\p{N}_])_(?=[^\s_])(.+?[^\s_])_(?![\p{L}\p{N}_])/gu, 1, "cm-lp-em"],
  ];
  for (const [re, w, cls] of pairs) {
    re.lastIndex = from;
    while ((m = re.exec(text))) {
      const a = m.index, b = a + m[0].length;
      if (!free(a, a + w) || !free(b - w, b)) continue;
      if (a < from) continue;
      hide.push([a, a + w], [b - w, b]);
      marks.push([a + w, b - w, cls]);
      take(a, a + w); take(b - w, b);
    }
  }
  return { hide, marks, widgets };
}

/**
 * 한 줄의 꾸밈. info: scanDoc 의 줄 맥락.
 * 돌려줌 {cls: [줄 클래스], hide, marks, widgets: [{from,to,type,...}]} — 위치는 줄 안
 */
export function lineOps(text, info = { ctx: "normal" }) {
  const out = { cls: [], hide: [], marks: [], widgets: [] };
  const end = info.mark ? info.mark[0] : text.length;
  if (info.fg) out.cls.push("nc-fg-" + info.fg);
  if (info.bg) out.cls.push("nc-bg-" + info.bg);
  if (info.mark) out.hide.push([info.mark[0], info.mark[1]]);
  const inl = (from) => { const r = inlineOps(text, from, end); out.hide.push(...r.hide); out.marks.push(...r.marks); out.widgets.push(...r.widgets); };
  let m;
  switch (info.ctx) {
    case "fm":
      out.cls.push("cm-lp-fm");
      return out;
    case "fence-open":
      out.cls.push("cm-lp-fence", "cm-lp-fence-open");
      out.marks.push([0, end, "cm-lp-fence-mark"]);
      return out;
    case "fence":
      out.cls.push("cm-lp-codeline");
      return out;
    case "fence-close":
      out.cls.push("cm-lp-fence", "cm-lp-fence-close");
      out.marks.push([0, text.length, "cm-lp-fence-mark"]);
      return out;
    case "math":
      out.cls.push("cm-lp-mathline");
      return out;
    case "callout": {
      out.cls.push(info.th ? "cm-lp-toggleh" : "cm-lp-callout");
      if (info.box) out.cls.push("cm-lp-cardbox");
      if (info.first) out.cls.push("cm-lp-callout-first");
      if (info.last) out.cls.push("cm-lp-callout-last");
      if (info.role === "head") {
        m = CALLOUT_HEAD.exec(text);
        if (m) {
          out.cls.push("cm-lp-callout-head");
          if (info.th) out.cls.push("cm-lp-th" + info.th);
          const cut = m[1].length + m[4].length + m[5].length;
          out.widgets.push({ from: 0, to: cut, type: "callout-head", kind: m[2].toLowerCase(), fold: m[4], foldAt: m[4] ? m[1].length : -1, empty: !(info.mark ? text.slice(cut, info.mark[0]) : m[6]).trim(), icon: m[3] || "", th: info.th || 0 });
          inl(cut);
        }
        return out;
      }
      m = /^ {0,3}> ?/.exec(text);
      if (m) out.hide.push([0, m[0].length]);
      return bodyLine(text, m ? m[0].length : 0, out, inl);
    }
    case "quote": {
      out.cls.push("cm-lp-quote");
      m = /^ {0,3}> ?/.exec(text);
      if (m) out.hide.push([0, m[0].length]);
      return bodyLine(text, m ? m[0].length : 0, out, inl);
    }
    default:
      if (info.card) {
        out.cls.push("cm-lp-cardline");
        out.widgets.push({ from: 0, to: text.length, type: "card", card: info.card });
        return out;
      }
      return bodyLine(text, 0, out, inl);
  }
}

function bodyLine(text, base, out, inl) {
  const t = text.slice(base);
  let m;
  if ((m = /^( {0,3})(#{1,6})([ \t]+|$)/.exec(t))) {
    out.cls.push("cm-lp-h" + m[2].length);
    out.hide.push([base, base + m[0].length]);
    inl(base + m[0].length);
    return out;
  }
  if (/^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(t) && !/^ *[-*+] +\S/.test(t)) {
    out.cls.push("cm-lp-hr");
    out.widgets.push({ from: base, to: text.length, type: "hr" });
    return out;
  }
  if ((m = /^( *)([-*+]|\d{1,9}[.)]) +\[([ xX])\]( +|$)/.exec(t))) {
    const a = base + m[1].length, b = base + m[0].length;
    const done = m[3] !== " ";
    out.cls.push("cm-lp-task");
    if (done) out.cls.push("cm-lp-done");
    out.widgets.push({ from: a, to: b, type: "check", checked: done, at: base + m[0].indexOf("[") + 1 });
    inl(b);
    return out;
  }
  if ((m = /^( *)([-*+])( +)/.exec(t))) {
    const a = base + m[1].length;
    out.cls.push("cm-lp-li");
    out.widgets.push({ from: a, to: a + 1, type: "bullet", depth: Math.floor(m[1].length / 2) });
    inl(base + m[0].length);
    return out;
  }
  if ((m = /^( *)(\d{1,9}[.)])( +)/.exec(t))) {
    out.cls.push("cm-lp-li");
    out.marks.push([base + m[1].length, base + m[1].length + m[2].length, "cm-lp-num"]);
    inl(base + m[0].length);
    return out;
  }
  inl(base);
  return out;
}
