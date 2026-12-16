// HTML 정화기 — 노트 안에 쓴 HTML 을 허용 목록(태그·속성·주소 방식)만 남기고 나머지는 지운다.
// DOM 없이 돌아가게(node 시험) 글자 단위로 읽는다. 허용하지 않는 것은 지우거나 글로 바꾼다.

const ALLOWED = {
  a: ["href", "title"], abbr: ["title"], b: [], blockquote: [], br: [], code: [], dd: [], del: [], details: ["open"],
  div: [], dl: [], dt: [], em: [], h1: [], h2: [], h3: [], h4: [], h5: [], h6: [], hr: [], i: [], img: ["src", "alt", "title", "width", "height"],
  ins: [], kbd: [], li: [], mark: [], ol: ["start"], p: [], pre: [], q: [], s: [], samp: [], small: [], span: [], strong: [],
  sub: [], summary: [], sup: [], table: [], tbody: [], td: ["align", "colspan", "rowspan"], tfoot: [], th: ["align", "colspan", "rowspan"],
  thead: [], tr: [], u: [], ul: [], center: [], figure: [], figcaption: [], cite: [], var: [],
};
const VOID = new Set(["br", "hr", "img"]);
// 안의 내용까지 통째로 버리는 태그
const DROP_WITH_CONTENT = new Set(["script", "style", "iframe", "object", "embed", "template", "noscript", "textarea", "title",
  "svg", "math", "frameset", "frame", "applet", "xmp", "noembed", "noframes", "plaintext", "select"]);
const URL_ATTRS = new Set(["href", "src"]);
const SAFE_SCHEMES = new Set(["http", "https", "mailto"]);
/** 제어 문자(Cc)와 보이는 글을 속이는 문자만 — 방향 제어(U+200E·200F·202A–202E·2066–2069·061C)·폭 없는 공백(U+200B)·BOM(U+FEFF)·줄/문단 구분자. ZWJ·ZWNJ·변형 선택자·태그 문자·소프트 하이픈은 이모지·이름에 쓰이니 받는다(R0726 2회차 1) */
const ERGO_BAD_CHARS = /[\u0000-\u001f\u007f-\u009f\u061c\u200b\u200e\u200f\u2028-\u202e\u2066-\u2069\ufeff]/;
/** 앱 사이 링크(R0726, ErgoDesigner `ergo://note|pad|hub/…`) — 스킴 `ergo` 는 이 꼴만 받는다. 앱 이름·`/` 가 없는 `ergo:foo`·`ergo://viewer/…` 는 거른다.
 *  note·pad·hub 는 첫 글자만 본다(경로 규칙은 껍데기 `links.rs` 가 한다). 앱 이름과 `ergo://` 머리는 대소문자를 가리지 않는다.
 *  (요청함·자료실 `ergo://inbox|library` 는 R0739 로 걷었다 — 옛 글 속 그 링크는 링크가 아닌 글자로 남는다.) */
const ci = (w) => [...w].map((c) => `[${c}${c.toUpperCase()}]`).join("");
export const ERGO_URL_RE = new RegExp(`^${ci("ergo")}:\\/\\/(?:${ci("note")}|${ci("pad")}|${ci("hub")})\\/\\S`);

const NAMED = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", colon: ":", tab: "\t", newline: "\n", nbsp: " ", sol: "/", lpar: "(", rpar: ")" };

export function decodeEntities(s) {
  return s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+);?/gi, (m, e) => {
    if (e[0] === "#") {
      const n = e[1] === "x" || e[1] === "X" ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
      return Number.isFinite(n) && n > 0 && n < 0x110000 ? String.fromCodePoint(n) : "";
    }
    const v = NAMED[e.toLowerCase()];
    return v !== undefined ? v : m;
  });
}

export function escapeHtml(s) {
  return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

/** `ergo://app/…` 링크의 앱(note|pad|hub), 아니면 null */
export const ergoApp = (url) => ERGO_URL_RE.test(String(url)) ? /^ergo:\/\/([a-z]+)\//i.exec(url)[1].toLowerCase() : null;

/** 글 속의 & 는 이미 쓴 문자 참조는 살리고 나머지만 바꾼다. */
function escapeText(s) {
  return s.replace(/&(?!(#x[0-9a-f]+|#\d+|[a-z][a-z0-9]*);)/gi, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

/** 주소가 안전한가: http·https·mailto·`ergo://(note|pad|hub)/…` 또는 상대 주소만. */
export function safeUrl(raw) {
  const d = decodeEntities(String(raw)).trim();
  // 앱 사이 링크(R0726)는 글자를 지우지 않는다: 공백은 %20 으로 바꾸고(꺾쇠 `(<ergo://note/설계 초안.md>)` 꼴), 제어·서식 문자(Cc·Cf)가 있으면 링크를 거절한다 — 지워서 다른 주소로 읽히게 두지 않는다.
  if (/^ergo:/i.test(d)) return ERGO_BAD_CHARS.test(d) ? null : ERGO_URL_RE.test(d.replace(/ /g, "%20")) ? d.replace(/ /g, "%20") : null;
  const v = d.replace(/[\u0000- \u007f-\u009f]/g, "");
  const m = /^([a-z][a-z0-9+.\-]*):/i.exec(v);
  if (m) return m[1].toLowerCase() === "ergo" ? null : SAFE_SCHEMES.has(m[1].toLowerCase()) ? v : null; // `er\ngo:` 처럼 지워야 ergo 가 되는 글은 링크가 아니다
  if (/^[\\/]{2}/.test(v)) return "https:" + v.replace(/\\/g, "/"); // //주소 는 https 로
  return v;
}

const TAG_RE = /^<(\/?)([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s"'>\/=]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*(\/?)>/;
const ATTR_RE = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;

export function sanitizeHtml(html) {
  let out = "";
  let i = 0;
  const s = String(html);
  while (i < s.length) {
    const lt = s.indexOf("<", i);
    if (lt < 0) { out += escapeText(s.slice(i)); break; }
    out += escapeText(s.slice(i, lt));
    i = lt;
    if (s.startsWith("<!--", i)) {
      const end = s.indexOf("-->", i + 4);
      i = end < 0 ? s.length : end + 3;
      continue;
    }
    if (/^<[!?]/.test(s.slice(i, i + 2))) {
      const end = s.indexOf(">", i);
      i = end < 0 ? s.length : end + 1;
      continue;
    }
    const m = TAG_RE.exec(s.slice(i));
    if (!m) { out += "&lt;"; i += 1; continue; }
    i += m[0].length;
    const closing = !!m[1];
    const name = m[2].toLowerCase();
    if (DROP_WITH_CONTENT.has(name)) {
      if (!closing && !m[4]) {
        const re = new RegExp("</" + name + "\\s*>", "i");
        const rest = s.slice(i);
        const e = re.exec(rest);
        i = e ? i + e.index + e[0].length : s.length;
      }
      continue;
    }
    const allowed = Object.hasOwn(ALLOWED, name) && ALLOWED[name]; // 자기 키만: constructor 같은 상속 속성은 허용 태그가 아니다
    if (!allowed) continue; // 태그만 지우고 안의 글은 남긴다
    if (closing) { if (!VOID.has(name)) out += `</${name}>`; continue; }
    let attrs = "";
    let hasHref = false;
    ATTR_RE.lastIndex = 0;
    let a;
    while ((a = ATTR_RE.exec(m[3]))) {
      const an = a[1].toLowerCase();
      if (!allowed.includes(an)) continue;
      let val = a[2] ?? a[3] ?? a[4] ?? "";
      if (URL_ATTRS.has(an)) {
        const u = safeUrl(val);
        if (u === null) continue;
        if (an === "src" && /^[a-z][a-z0-9+.\-]*:/i.test(u)) continue; // 바깥 그림은 불러오지 않는다(추적 막기)
        val = u;
        if (an === "href") hasHref = true;
      } else {
        val = decodeEntities(val);
        if ((an === "width" || an === "height" || an === "colspan" || an === "rowspan" || an === "start") && !/^\d{1,5}%?$/.test(val)) continue;
        if (an === "align" && !/^(left|right|center)$/i.test(val)) continue;
      }
      attrs += ` ${an}="${escapeHtml(val)}"`;
    }
    if (name === "a" && hasHref) {
      const href = /href="([^"]*)"/.exec(attrs)[1];
      if (ERGO_URL_RE.test(href)) attrs = attrs.replace(/ href="([^"]*)"/, ` class="ergo-link" data-ergo="$1" data-ergo-app="${ergoApp(href)}" href="#"`); // 앱 사이 링크(R0726): 새 창이 아니라 껍데기가 건너간다
      else if (/^[a-z][a-z0-9+.\-]*:/i.test(href)) attrs += ' class="external-link" target="_blank" rel="noopener noreferrer"';
      else attrs = attrs.replace(/ href="([^"]*)"/, ' class="internal-link" data-href="$1" href="#"');
    }
    if (name === "img") attrs = attrs.replace(/ src="/, ' data-vault-src="');
    out += `<${name}${attrs}>`;
  }
  return out;
}
