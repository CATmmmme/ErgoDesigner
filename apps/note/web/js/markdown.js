// 마크다운 → HTML (CommonMark·GFM 의 자주 쓰는 부분 + [[위키 링크]]·#태그·==형광==·> [!알림]).
// 노트에 쓴 HTML 은 정화기를 거친다. 결과의 모든 글은 escape 된다.
import { escapeHtml, sanitizeHtml, safeUrl, ERGO_URL_RE, ergoApp } from "./sanitize.js";
import { highlight } from "./highlight.js";
import { NB_FENCES, nbFenceHtml, markAttr, cardHtml, calloutHead, imageAlias } from "./blocks/mdext.js"; // 3차 B: 색 표시·카드·목차/도식/진행도·콜아웃 아이콘
import { parseFrontmatter, splitWikiInner, isExternalUrl, replaceCodeSpans, scanMdLinks, splitMdHref } from "./links.js";
import { colSeps } from "./blocks/model.js";

const BLOCK_HTML = /^ {0,3}<\/?(address|article|aside|blockquote|center|details|div|dl|fieldset|figcaption|figure|footer|form|h[1-6]|header|hr|li|main|nav|ol|p|pre|section|summary|table|tbody|td|tfoot|th|thead|tr|ul|script|style|iframe|object|embed|svg|math|template|noscript|textarea)\b/i;
const LIST_RE = /^( *)([-*+]|\d{1,9}[.)])( +|$)(.*)$/;
const HR_RE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const FENCE_RE = /^( {0,3})(`{3,}(?!.*`)|~{3,})[ \t]*(\S*).*$/; // 정보 문자열의 백틱 금지는 백틱 펜스만(CommonMark 4.5)
const HEADING_RE = /^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$/;
const TABLE_DELIM = /^ *\|? *:?-+:? *(\| *:?-+:? *)*\|? *$/;
// 블록 id(줄 끝 ` ^id`, 또는 블록 뒤 따로 선 `^id` 줄) — 읽기 화면에선 감추고 data-block-id 로 단다(SPEC 5절)
const BLOCK_ID_END = /(?:^|[ \t])\^([A-Za-z0-9-]+)[ \t]*$/;
const BLOCK_ID_LINE = /^ {0,3}\^([A-Za-z0-9-]+)[ \t]*$/;
// 앱이 위젯을 얹는 펜스(파일은 그대로 md 코드 블록). 자리는 렌더할 때마다 새 표지(nonce)로 묶는다 —
// 노트에 직접 쓴 HTML 은 정화기가 class·data-* 를 지우므로 이 자리를 흉내 낼 수 없다.
export const WIDGET_FENCES = { odb: "odb", "odyssey-button": "button", "home-today": "home", "home-recent": "home", "home-favorites": "home", "home-changed": "home", "home-pages": "home", calc: "calc" }; // calc: 4차 계산식, home-*: 꾸미는 홈(사용자 2026-10-25)
let renderSeq = 0;

/** 문서 안에서 아직 안 쓴 제목 앵커(ATX·Setext 공용): 겹치면 -1, -2 …, 붙인 이름이 실제 제목과 겹쳐도 건너뛴다 */
function claimSlug(ctx, txt) {
  const base = slugify(txt) || "제목";
  let slug = base;
  for (let n = 1; ctx.slugs.has(slug); n++) slug = base + "-" + n;
  ctx.slugs.add(slug);
  return slug;
}

export function slugify(s) {
  return String(s).trim().toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, "").replace(/\s+/g, "-");
}

function splitRow(line) {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|") && !s.endsWith("\\|")) s = s.slice(0, -1);
  const cells = [];
  let cur = "", tick = false, wiki = 0;
  for (let i = 0; i < s.length; i++) {
    const ch = s[i];
    if (ch === "`") tick = !tick;
    if (!tick && s.startsWith("[[", i)) wiki++;
    if (!tick && s.startsWith("]]", i) && wiki) wiki--;
    if (ch === "|" && !tick && s[i - 1] !== "\\" && !wiki) { cells.push(cur); cur = ""; continue; }
    cur += ch;
  }
  cells.push(cur);
  return cells.map((c) => c.trim());
}

/**
 * 렌더러 만들기. opts:
 *  resolve(target, subpath) → 볼트 경로 또는 null (없는 노트 표시용)
 *  sourcePath: 지금 노트 경로
 */
export function renderMarkdown(text, opts = {}) {
  const fm = parseFrontmatter(text);
  const bodyStart = fm.present ? text.slice(0, fm.end).split("\n").length - 1 : 0;
  const lines = text.slice(fm.end).split("\n").map((l) => l.replace(/\r$/, ""));
  const ctx = { opts, headings: [], slugs: new Set(), nonce: "r" + (++renderSeq), odb: [], buttons: [], home: [], calc: [] };
  const html = renderBlocks(lines, bodyStart, ctx, 0);
  return { html, headings: ctx.headings, frontmatter: fm, nonce: ctx.nonce, odb: ctx.odb, buttons: ctx.buttons, home: ctx.home, calc: ctx.calc };
}

function isBlockStart(line) {
  return HEADING_RE.test(line) && /^ {0,3}#{1,6}([ \t]|$)/.test(line) || FENCE_RE.test(line) || /^ {0,3}>/.test(line)
    || HR_RE.test(line) || LIST_RE.test(line) || BLOCK_HTML.test(line) || /^ {0,3}\$\$/.test(line);
}

function renderBlocks(lines, lineBase, ctx, depth) {
  let out = "";
  let i = 0;
  let lastStart = -1;
  while (i < lines.length) {
    const line = lines[i];
    const ln = lineBase + i;
    if (!line.trim()) { i++; continue; }
    // 따로 선 ^id 줄 — 바로 앞 블록에 단다
    const bid = BLOCK_ID_LINE.exec(line);
    if (bid && lastStart >= 0) {
      out = out.slice(0, lastStart) + out.slice(lastStart).replace(/^<([a-zA-Z0-9]+)/, `<$1 data-block-id="${escapeHtml(bid[1])}"`);
      i++;
      continue;
    }
    lastStart = out.length;

    // 울타리 코드
    let m = FENCE_RE.exec(line);
    if (m) {
      const fence = m[2], lang = m[3] || "";
      const body = [];
      i++;
      while (i < lines.length && !new RegExp(`^ {0,3}${fence[0]}{${fence.length},}[ \\t]*$`).test(lines[i])) body.push(lines[i++]);
      i++;
      const code = body.join("\n");
      // 열(2차 A): ```columns 안 ---col--- 로 나눈 md 를 나란히(다른 앱에선 코드 블록)
      if (lang === "columns" && depth < 8) {
        // 폭(사용자 2026-10-24 열 경계 끌기): 여는 줄 w=30,70 — 개수가 맞을 때만, 아니면 같은 폭. 클래스 nb-cw-N(CSP: 인라인 style 없음)
        const seps = colSeps(body), nCols = 1 + seps.filter(Boolean).length;
        const wm = /[ \t]w=(\d{1,3}(?:,\d{1,3})+)(?=[ \t]|$)/.exec(line);
        const ws = wm ? wm[1].split(",").map(Number) : null;
        const wcls = (k) => (ws && ws.length === nCols && ws[k] >= 5 && ws[k] <= 95 && ws[k] % 5 === 0 ? ` nb-cw-${ws[k]}` : "");
        let colStart = ln + 1, cur = [], html = "", colK = 0;
        const flush = (endLn) => { html += `<div class="column${wcls(colK++)}">${renderBlocks(cur, colStart, ctx, depth + 1)}</div>`; cur = []; colStart = endLn + 1; };
        body.forEach((b, k) => { if (seps[k]) flush(ln + 1 + k); else cur.push(b); });
        flush(ln + body.length);
        out += `<div class="columns" data-line="${ln}">${html}</div>`;
        continue;
      }
      if (NB_FENCES.has(lang)) { out += nbFenceHtml(lang, code, ln, escapeHtml); continue; }
      const widget = WIDGET_FENCES[lang];
      if (widget) {
        // 위젯 자리: 앱이 붙이기 전(캔버스 카드·내보내기)에는 원문 코드가 그대로 보인다
        const list = widget === "odb" ? ctx.odb : widget === "home" ? ctx.home : widget === "calc" ? ctx.calc : ctx.buttons;
        list.push({ source: code, line: ln, lang });
        out += `<div class="widget-slot ${widget}-slot" data-widget="${widget}" data-slot="${ctx.nonce}:${list.length - 1}" data-line="${ln}">`
          + `<pre class="code-block"><code class="lang-${escapeHtml(lang)}">${highlight(code, lang)}</code></pre></div>`;
        continue;
      }
      out += `<pre class="code-block" data-line="${ln}"><code class="lang-${escapeHtml(lang)}">${highlight(code, lang)}</code>`
        + `<button class="copy-code" type="button" aria-label="코드 복사">복사</button></pre>`;
      continue;
    }
    // 수식 블록(1차는 글 그대로)
    if (/^ {0,3}\$\$/.test(line)) {
      const body = [line.replace(/^ {0,3}\$\$/, "")];
      i++;
      if (!/\$\$\s*$/.test(line.trim().slice(2)) || line.trim() === "$$") {
        while (i < lines.length && !/\$\$\s*$/.test(lines[i])) body.push(lines[i++]);
        if (i < lines.length) body.push(lines[i++].replace(/\$\$\s*$/, ""));
      }
      out += `<pre class="math-block" data-line="${ln}">${escapeHtml(body.join("\n").replace(/\$\$\s*$/, "").trim())}</pre>`;
      continue;
    }
    // 제목
    m = HEADING_RE.exec(line);
    if (m && /^ {0,3}#{1,6}([ \t]|$)/.test(line)) {
      const level = m[1].length, hm = markAttr((m[2] || "").trim()), txt = hm.text.trim();
      const slug = claimSlug(ctx, txt);
      ctx.headings.push({ level, text: txt, line: ln, slug });
      out += `<h${level}${hm.cls ? ` class="${hm.cls.trim()}"` : ""} id="h-${escapeHtml(slug)}" data-line="${ln}">${inline(txt, ctx)}</h${level}>`;
      i++;
      continue;
    }
    if (HR_RE.test(line) && !LIST_RE.test(line.replace(/^ +/, "")) || /^ {0,3}(\*\s*){3,}$/.test(line)) {
      out += `<hr data-line="${ln}">`;
      i++;
      continue;
    }
    // 인용·알림
    if (/^ {0,3}>/.test(line)) {
      const body = [];
      const start = i;
      while (i < lines.length && lines[i].trim() && (/^ {0,3}>/.test(lines[i]) || i > start && !isBlockStart(lines[i]))) {
        body.push(lines[i].replace(/^ {0,3}> ?/, ""));
        i++;
      }
      const qm = markAttr(body[0] || ""); // 3차 B: 줄 끝 색 표시
      body[0] = qm.text;
      const c = calloutHead(body[0]);
      if (c) {
        const kind = c.kind;
        // 페이지 카드(사용자 2026-10-24): > [!card-page] [[노트]] — 링크 하나만 있으면 홈 카드 모양 자리(채우기는 preview3 fillPageCard)
        if (kind === "card-page") {
          const filled = [c.title, ...body.slice(1)].filter((t) => t.trim());
          const pm = filled.length === 1 ? /^\s*!?\[\[([^\]|#\n]+)(?:#[^\]|\n]*)?(?:\|([^\]\n]*))?\]\]\s*$/.exec(filled[0]) : null;
          if (pm) {
            const target = pm[1].trim(), alias = (pm[2] || "").trim();
            out += `<div class="callout nb-pagecard-box${qm.cls}" data-callout="card-page" data-line="${lineBase + start}"><a class="internal-link nb-pagecard" data-href="${escapeHtml(target)}" data-alias="${escapeHtml(alias)}" data-icon="${escapeHtml(c.icon)}" href="#"><span class="nb-pc-title">${escapeHtml(alias || target)}</span></a></div>`;
            continue;
          }
        }
        const th = /^toggle-h([1-3])$/.exec(kind); // 3차 B: 토글 제목
        const title = c.title.trim() || (th || kind === "card" || kind === "card-page" ? "" : ({ note: "메모", tip: "도움말", warning: "주의", info: "정보", danger: "위험", question: "질문", todo: "할 일", example: "예" }[kind] || kind));
        const extra = (th ? ` toggle-heading th${th[1]}` : "") + (c.icon ? " has-icon" : "") + qm.cls;
        const head = (c.icon ? `<span class="callout-icon">${escapeHtml(c.icon)}</span>` : "") + inline(title, ctx);
        const inner = `<div class="callout-body">${depth < 8 ? renderBlocks(body.slice(1), lineBase + start + 1, ctx, depth + 1) : ""}</div>`;
        // 토글(끝 - 접힘 / + 펼침): 읽기 화면은 details 로 접고 편다(2차 A)
        if (c.fold) out += `<details class="callout is-foldable${extra}" data-callout="${escapeHtml(kind)}" data-fold="${c.fold}" data-line="${lineBase + start}"${c.fold === "+" ? " open" : ""}><summary class="callout-title">${head}</summary>${inner}</details>`;
        else out += `<div class="callout${extra}" data-callout="${escapeHtml(kind)}" data-line="${lineBase + start}"><div class="callout-title">${head}</div>${inner}</div>`;
      } else {
        out += `<blockquote${qm.cls ? ` class="${qm.cls.trim()}"` : ""} data-line="${lineBase + start}">${depth < 8 ? renderBlocks(body, lineBase + start, ctx, depth + 1) : escapeHtml(body.join("\n"))}</blockquote>`;
      }
      continue;
    }
    // 목록
    if (LIST_RE.test(line)) {
      const r = renderList(lines, i, lineBase, ctx, depth);
      out += r.html;
      i = r.next;
      continue;
    }
    // 표
    if (line.includes("|") && i + 1 < lines.length && TABLE_DELIM.test(lines[i + 1]) && lines[i + 1].includes("-")) {
      const head = splitRow(line);
      const aligns = splitRow(lines[i + 1]).map((c) => (/^:-+:$/.test(c) ? "center" : /^-+:$/.test(c) ? "right" : /^:-+$/.test(c) ? "left" : ""));
      const al = (k) => (aligns[k] ? ` align="${aligns[k]}"` : "");
      let t = `<div class="table-wrap" data-line="${ln}"><table><thead><tr>${head.map((c, k) => `<th${al(k)}>${inline(c, ctx)}</th>`).join("")}</tr></thead><tbody>`;
      i += 2;
      while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
        const cells = splitRow(lines[i]);
        t += `<tr data-line="${lineBase + i}">${head.map((_, k) => `<td${al(k)}>${inline(cells[k] || "", ctx)}</td>`).join("")}</tr>`;
        i++;
      }
      out += t + "</tbody></table></div>";
      continue;
    }
    // HTML 블록 — 정화해서
    if (BLOCK_HTML.test(line) || /^ {0,3}<!--/.test(line)) {
      const body = [];
      while (i < lines.length && lines[i].trim()) body.push(lines[i++]);
      out += `<div class="html-block" data-line="${ln}">${sanitizeHtml(body.join("\n"))}</div>`;
      continue;
    }
    // 문단
    const para = [];
    const start = i;
    const SETEXT = /^ {0,3}(=+|-+)[ \t]*$/;
    // 문단 다음 --- 는 구분선보다 setext 밑줄이 먼저(CommonMark 4.3), 밑줄에서 문단이 끝난다
    while (i < lines.length && lines[i].trim() && (i === start || !isBlockStart(lines[i]) || SETEXT.test(lines[i]))) {
      if (i > start && i + 1 < lines.length && lines[i].includes("|") && TABLE_DELIM.test(lines[i + 1]) && lines[i + 1].includes("-")) break;
      para.push(lines[i++]);
      if (para.length >= 2 && SETEXT.test(para[para.length - 1])) break;
    }
    // setext 제목(=== / ---)
    if (para.length >= 2 && /^ {0,3}(=+|-+)[ \t]*$/.test(para[para.length - 1])) {
      const level = para[para.length - 1].trim()[0] === "=" ? 1 : 2;
      const txt = para.slice(0, -1).join(" ").trim();
      const slug = claimSlug(ctx, txt);
      ctx.headings.push({ level, text: txt, line: lineBase + start, slug });
      out += `<h${level} id="h-${escapeHtml(slug)}" data-line="${lineBase + start}">${inline(txt, ctx)}</h${level}>`;
      continue;
    }
    const pid = BLOCK_ID_END.exec(para[para.length - 1]);
    if (pid) {
      para[para.length - 1] = para[para.length - 1].slice(0, pid.index);
      if (!para[para.length - 1].trim() && para.length > 1) para.pop();
    }
    // 3차 B: 한 줄 카드(페이지·북마크·그림 크기·파일)와 줄 끝 색 표시
    const card = para.length === 1 && depth === 0 ? cardHtml(para[0], lineBase + start, { esc: escapeHtml, safeUrl, resolve: (t) => (ctx.opts.resolve || (() => null))(t) }) : null;
    if (card) { out += pid ? card.replace(/^<div /, `<div data-block-id="${escapeHtml(pid[1])}" `) : card; continue; }
    const pm = markAttr(para[0]);
    para[0] = pm.text;
    out += `<p${pm.cls ? ` class="${pm.cls.trim()}"` : ""} data-line="${lineBase + start}"${pid ? ` data-block-id="${escapeHtml(pid[1])}"` : ""}>${para.map((p) => inline(p.replace(/^ {0,3}/, ""), ctx)).join("<br>")}</p>`;
  }
  return out;
}

function renderList(lines, i, lineBase, ctx, depth) {
  const first = LIST_RE.exec(lines[i]);
  const indent = first[1].length;
  const ordered = /\d/.test(first[2]);
  const startNum = ordered ? parseInt(first[2], 10) : 1;
  const items = [];
  while (i < lines.length) {
    const m = LIST_RE.exec(lines[i]);
    if (m && m[1].length === indent && /\d/.test(m[2]) === ordered) {
      const item = { line: lineBase + i, text: [m[4]], children: "" };
      i++;
      const contentIndent = indent + m[2].length + Math.max(1, Math.min(4, m[3].length || 1));
      // 이어지는 줄·하위 목록
      while (i < lines.length) {
        const l = lines[i];
        if (!l.trim()) {
          // 빈 줄 다음이 더 들여 쓴 줄이면 이어진다
          if (i + 1 < lines.length && lines[i + 1].trim() && /^ */.exec(lines[i + 1])[0].length > indent) { i++; continue; }
          break;
        }
        const sub = LIST_RE.exec(l);
        const ind = /^ */.exec(l)[0].length;
        if (sub && ind > indent) {
          const r = renderList(lines, i, lineBase, ctx, depth + 1);
          item.children += r.html;
          i = r.next;
          continue;
        }
        if (sub && ind <= indent) break;
        if (ind >= contentIndent || ind > indent) {
          const f = FENCE_RE.exec(l.slice(Math.min(ind, contentIndent)));
          if (f) {
            const body = [];
            const fence = f[2];
            i++;
            while (i < lines.length && !new RegExp(`^ *${fence[0]}{${fence.length},}[ \\t]*$`).test(lines[i])) body.push(lines[i++].slice(contentIndent));
            i++;
            item.children += `<pre class="code-block"><code>${highlight(body.join("\n"), f[3])}</code></pre>`;
            continue;
          }
          item.text.push(l.trim());
          i++;
          continue;
        }
        if (isBlockStart(l)) break;
        item.text.push(l.trim()); // 게으른 이어 쓰기
        i++;
      }
      items.push(item);
      continue;
    }
    break;
  }
  const tag = ordered ? "ol" : "ul";
  const startAttr = ordered && startNum !== 1 ? ` start="${startNum}"` : "";
  let html = `<${tag}${startAttr} data-line="${items[0].line}">`;
  for (const it of items) {
    const task = /^\[([ xX])\][ \t]+/.exec(it.text[0]) || (/^\[([ xX])\]$/.test(it.text[0]) ? [it.text[0], it.text[0][1]] : null);
    let body = it.text.slice();
    let cls = "", box = "", liId = "";
    for (let k = body.length - 1; k >= 0; k--) {
      const m = BLOCK_ID_END.exec(body[k]);
      if (m) { body[k] = body[k].slice(0, m.index); liId = ` data-block-id="${escapeHtml(m[1])}"`; break; }
    }
    if (task) {
      const done = task[1] !== " ";
      body[0] = body[0].slice(task[0].length);
      cls = ` class="task-item${done ? " is-done" : ""}"`;
      box = `<input type="checkbox" class="task-box" data-line="${it.line}"${done ? " checked" : ""} aria-label="할 일 끝냄"> `;
    }
    const lm = markAttr(body[0] || ""); // 3차 B: 줄 끝 색 표시
    if (lm.text !== body[0]) {
      body[0] = lm.text;
      if (lm.cls) cls = cls ? cls.replace(/"$/, lm.cls + '"') : ` class="${lm.cls.trim()}"`;
    }
    html += `<li${cls} data-line="${it.line}"${liId}>${box}${body.map((t) => inline(t, ctx)).join("<br>")}${it.children}</li>`;
  }
  html += `</${tag}>`;
  return { html, next: i };
}

// ---------- 줄 안 ----------

function linkDisplay(p) {
  if (p.alias) return p.alias;
  const name = p.target.replace(/\.md$/i, "").split("/").pop();
  if (!p.target && p.subpath) return p.subpath.replace(/^\^/, "");
  return p.subpath ? `${name} > ${p.subpath}` : name;
}

const IMG_EXT = /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/i;

// 마크다운 링크 자리를 fn(링크) 결과로 바꾼다 — 찾기는 links.js scanMdLinks(추출과 같은 파서)
function replaceMdLinks(s, fn) {
  let out = "", pos = 0;
  for (const l of scanMdLinks(s)) { out += s.slice(pos, l.start) + fn(l, s.slice(l.start, l.end)); pos = l.end; }
  return out + s.slice(pos);
}

// ph: 맡겨 둔 HTML 자리 — 라벨을 다시 부를 때 같이 넘겨 바깥 표지(\u0001n\u0002)를 안쪽이 자기 것으로 읽지 않게
export function inline(src, ctx = { opts: {} }, ph = []) {
  const hold = (html) => { ph.push(html); return `\u0001${ph.length - 1}\u0002`; };
  const resolve = ctx.opts.resolve || (() => null);
  let s = src;
  // 1. 코드
  s = replaceCodeSpans(s, (_, code) => hold(`<code>${escapeHtml(code.replace(/^ (.*[^ ].*) $/, "$1"))}</code>`));
  // 1-2. 줄 안 수식 $…$ — 위키 링크·이스케이프·강조보다 먼저 맡겨 TeX 기호(\{ _ *)가 깨지지 않게(4차 ①)
  s = s.replace(/(^|[^$\\])\$(?=\S)([^$\n]*?\S)\$(?![\d$])/g, (_, pre, tex) => pre + hold(`<span class="math-inline">${escapeHtml(tex)}</span>`));
  // 2. 위키 링크·심기(표 안 \| 를 먼저 받으려고 이스케이프보다 앞)
  s = s.replace(/(!?)\[\[([^\[\]\n]+?)\]\]/g, (_, bang, inner) => {
    const p = splitWikiInner(inner.replace(/\\\|/g, "|"));
    const href = p.target + (p.subpath ? "#" + p.subpath : "");
    const resolved = resolve(p.target, p.subpath);
    if (bang) {
      if (IMG_EXT.test(p.target)) {
        // ![[그림|300]] · ![[그림|캡션]] · ![[그림|캡션|300]] (사용자 2026-10-24 그림 크기·캡션)
        const { caption, width } = imageAlias(p.alias);
        return hold(`<img class="embed-image" alt="${escapeHtml(caption || p.target)}" data-vault-src="${escapeHtml(resolved || p.target)}"${width ? ` width="${width}"` : ""}>` + (caption ? `<span class="nb-caption">${escapeHtml(caption)}</span>` : ""));
      }
      return hold(`<div class="embed-note${resolved ? "" : " is-unresolved"}" data-embed="${escapeHtml(href)}"><a class="internal-link" data-href="${escapeHtml(href)}" href="#">${escapeHtml(linkDisplay(p))}</a></div>`);
    }
    return hold(`<a class="internal-link${resolved || !p.target ? "" : " is-unresolved"}" data-href="${escapeHtml(href)}" href="#">${escapeHtml(linkDisplay(p))}</a>`);
  });
  // 3. 이스케이프
  s = s.replace(/\\([!-/:-@\[-`{-~])/g, (_, c) => hold(escapeHtml(c)));
  // 4. 마크다운 그림·링크
  s = replaceMdLinks(s, ({ bang, label, href, title }, raw) => {
    const t = title ? ` title="${escapeHtml(title)}"` : "";
    if (bang && /^ergo:/i.test(href)) return hold(escapeHtml(raw)); // 그림 문법에 ergo 링크는 링크로 그리지 않고 쓴 글 그대로 — 제목·꺾쇠 포함(R0726 결함 찾기 11, 2회차 4)
    if (/^ergo:/i.test(href)) { // 앱 사이 링크(R0726): `ergo://(note|pad|hub)/…` 만 — 새 창 대신 껍데기가 건너간다(단독판은 눌러도 아무 일 없는 글). 그 밖의 ergo: 는 글만
      const u = safeUrl(href);
      return u === null || !ERGO_URL_RE.test(u) ? hold(escapeHtml(label)) : hold(`<a class="ergo-link" data-ergo="${escapeHtml(u)}" data-ergo-app="${ergoApp(u)}" href="#"${t}>${inline(label || u, ctx, ph)}</a>`);
    }
    if (isExternalUrl(href) || href.startsWith("//")) {
      const u = safeUrl(href);
      if (u === null) return hold(escapeHtml(label)); // javascript: 같은 주소는 글만 남긴다
      if (bang) return hold(`<a class="external-link" href="${escapeHtml(u)}" target="_blank" rel="noopener noreferrer"${t}>[그림: ${escapeHtml(label || u)}]</a>`);
      return hold(`<a class="external-link" href="${escapeHtml(u)}" target="_blank" rel="noopener noreferrer"${t}>${inline(label, ctx, ph)}</a>`);
    }
    const { target, subpath } = splitMdHref(href);
    const full = target + (subpath === null ? "" : "#" + subpath);
    if (bang) return hold(`<img class="embed-image" alt="${escapeHtml(label)}" data-vault-src="${escapeHtml(resolve(target) || full)}"${t}>`);
    const resolved = resolve(target);
    return hold(`<a class="internal-link${resolved ? "" : " is-unresolved"}" data-href="${escapeHtml(full)}" href="#"${t}>${inline(label, ctx, ph)}</a>`);
  });
  // 5. 자동 링크
  s = s.replace(/<(https?:\/\/[^\s<>]+)>/g, (_, u) => hold(`<a class="external-link" href="${escapeHtml(u)}" target="_blank" rel="noopener noreferrer">${escapeHtml(u)}</a>`));
  s = s.replace(/(^|[\s(])(https?:\/\/[^\s<>\u0001\u0002]*[^\s<>.,;:!?)\]'"\u0001\u0002])/g, (_, pre, u) => pre + hold(`<a class="external-link" href="${escapeHtml(u)}" target="_blank" rel="noopener noreferrer">${escapeHtml(u)}</a>`));
  // 6. 줄 안 HTML(정화)
  s = s.replace(/<\/?[a-zA-Z][^<>]*>/g, (tag) => hold(sanitizeHtml(tag)));
  // 7. 태그
  s = s.replace(/(^|[\s(,;])#([\p{L}\p{N}_\-/]*[\p{L}_\-/][\p{L}\p{N}_\-/]*)/gu, (_, pre, tag) => pre + hold(`<a class="tag" data-tag="${escapeHtml(tag)}" href="#">#${escapeHtml(tag)}</a>`));
  // 8. 나머지 글 escape
  s = escapeHtml(s).replace(/&#39;/g, "'");
  // 9. 강조
  s = s.replace(/\*\*\*(?=\S)([\s\S]*?\S)\*\*\*/g, "<strong><em>$1</em></strong>")
    .replace(/\*\*(?=\S)([\s\S]*?\S)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^\p{L}\p{N}_])__(?=\S)([\s\S]*?\S)__(?![\p{L}\p{N}_])/gu, "$1<strong>$2</strong>")
    .replace(/\*(?=[^\s*])([\s\S]*?[^\s*])\*/g, "<em>$1</em>")
    .replace(/(^|[^\p{L}\p{N}_])_(?=\S)([\s\S]*?\S)_(?![\p{L}\p{N}_])/gu, "$1<em>$2</em>")
    .replace(/~~(?=\S)([\s\S]*?\S)~~/g, "<del>$1</del>")
    .replace(/==(?=\S)([\s\S]*?\S)==/g, "<mark>$1</mark>");
  // 10. 맡겨 둔 것 되돌리기(겹친 것까지)
  for (let k = 0; k < 4 && /\u0001\d+\u0002/.test(s); k++) s = s.replace(/\u0001(\d+)\u0002/g, (_, n) => ph[+n]);
  return s;
}
