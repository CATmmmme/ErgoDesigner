// 읽기 화면용 3차 B 조각(markdown.js 가 부른다 — 순수 함수, DOM 없음).
// 줄 끝 숨은 표시는 지우고 클래스로, 카드 줄(페이지·북마크·그림 크기/맞춤·파일)은 카드 HTML 로, 새 위젯 펜스는 자리로 낸다.
// 모든 글은 esc 를 거친다. 주소는 safeUrl(http·https·mailto) 만.
import { stripMarks, cardOf, bookmarkParts } from "./notion.js";

/** 앱이 그려 넣는 3차 B 펜스(파일은 보통 코드 블록 — 다른 앱에선 코드로 보인다) */
export const NB_FENCES = new Set(["toc", "mermaid", "diagram", "progress"]); // diagram: 도식 짧은 문법(mermaid 와 같은 그리기)

/** 너비로 읽히는 alias(300, 300x200) */
export const NUM_ALIAS = /^\d+(?:x\d+)?$/;

/** 그림 alias → {caption, width}: ![[a.png|300]] · ![[a.png|캡션]] · ![[a.png|캡션|300]] · ![[a.png|2026|]](숫자 캡션) — 읽기 화면·카드·편집 공용 */
export function imageAlias(alias) {
  const a = String(alias || "");
  const m = /^(?:(.*?)\|)?(\d+)(?:x\d+)?$/.exec(a);
  return m ? { caption: (m[1] || "").trim(), width: Number(m[2]) } : { caption: a.replace(/\|$/, "").trim(), width: 0 };
}

/** 줄 끝 표시 → {text(표시 뺀 줄), cls(앞 공백 포함 클래스 글, 없으면 "")} */
export function markAttr(line) {
  const { text, marks } = stripMarks(line);
  if (!marks) return { text: line, cls: "" };
  const c = [];
  if (marks.fg) c.push("nc-fg-" + marks.fg);
  if (marks.bg) c.push("nc-bg-" + marks.bg);
  return { text, cls: c.length ? " " + c.join(" ") : "" };
}

/** 위젯 펜스 자리: 원문은 숨은 nb-src 로 남겨 앱 밖(내보내기)에서도 읽힌다 */
export function nbFenceHtml(lang, code, ln, esc) {
  return `<div class="nb-widget nb-fence-${lang}" data-nb="${lang}" data-line="${ln}"><pre class="nb-src">${esc(code)}</pre></div>`;
}

/**
 * 한 줄 문단이 카드면 HTML, 아니면 null. resolve(target) → 볼트 경로|null
 * 표시 없는 ![[노트]] 끼움은 원래 길(embed-note)로 둔다.
 */
export function cardHtml(line, ln, { esc, safeUrl, resolve }) {
  const c = cardOf(line);
  if (!c) return null;
  const mk = c.marks || {};
  const cls = (mk.width ? " nb-" + mk.width : "") + (mk.align ? " nb-align-" + mk.align : "") + (mk.fg ? " nc-fg-" + mk.fg : "") + (mk.bg ? " nc-bg-" + mk.bg : "");
  const open = `<div class="nb-card nb-card-${c.type}${cls}" data-line="${ln}">`;
  if (c.type === "page") {
    const r = resolve(c.target);
    return open + `<a class="internal-link nb-page-card${r ? "" : " is-unresolved"}" data-href="${esc(c.target)}" href="#"><span class="nb-page-icon">📄</span><span class="nb-page-title">${esc(c.title || c.target)}</span></a></div>`;
  }
  if (c.type === "bookmark") {
    const u = safeUrl(c.url);
    const p = bookmarkParts(c.url);
    if (u === null || !p) return open + `<span class="nb-bookmark is-bad">${esc(c.title || c.url)}</span></div>`;
    return open + `<a class="external-link nb-bookmark" href="${esc(u)}" target="_blank" rel="noopener noreferrer"><span class="nb-bm-title">${esc(c.title || p.host)}</span><span class="nb-bm-url">${esc(p.host + (p.path === "/" ? "" : p.path))}</span></a></div>`;
  }
  if (c.type === "image") {
    if (!c.marks) return null;
    const r = resolve(c.target);
    const { caption, width } = imageAlias(c.title);
    return open + `<img class="embed-image" alt="${esc(caption || c.target)}" data-vault-src="${esc(r || c.target)}"${width ? ` width="${width}"` : ""}>` + (caption ? `<span class="nb-caption">${esc(caption)}</span>` : "") + "</div>";
  }
  if (c.type === "file") {
    const r = resolve(c.target);
    // {.file} 표시 없는 ![[책.pdf]]·![[노래.mp3]] 는 앱이 카드 밑에 보기를 붙인다(data-file-embed, 사용자 2026-10-25)
    const fe = mk.kind === "file" ? "" : ` data-file-embed="${esc(c.target + (c.sub ? "#" + c.sub : ""))}"`;
    return open.slice(0, -1) + fe + `><a class="internal-link nb-file-card${r ? "" : " is-unresolved"}" data-href="${esc(c.target)}" href="#"><span class="nb-file-icon">📎</span><span class="nb-file-name">${esc(c.title || c.target)}</span><span class="nb-file-size" data-vault-file="${esc(r || "")}"></span></a></div>`;
  }
  return null; // embed: 원래 길
}

/** 콜아웃 머리 `[!종류|아이콘]+ 제목` 읽기(인용 기호 뺀 글). 돌려줌 {kind, icon, fold, title} | null */
export function calloutHead(s) {
  const m = /^\[!([\w-]+)(?:\|([^\]\n]*))?\]([+-]?)\s*(.*)$/.exec(s || "");
  if (!m) return null;
  return { kind: m[1].toLowerCase(), icon: (m[2] || "").trim(), fold: m[3], title: m[4] };
}
