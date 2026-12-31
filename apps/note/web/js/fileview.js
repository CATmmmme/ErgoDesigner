// 노트 아닌 파일 보기·고치기(사용자 2026-10-25 "옵시디언처럼 pdf나 다른 파일이 보였으면" "그보다 뛰어나야" "편집도 가능한 정도").
// PDF 는 로컬 PDF.js 글자층·강조층과 옆 메모 노트로. 설치형만 내장 보기 전환, 웹은 원본 내려받기.
// 그림은 확대·끌기·실제 크기·같은 폴더 앞뒤 + 돌리기·뒤집기·자르기(canvas, 사본 저장 또는 확인 뒤 덮어쓰기 — 원본은 .trash 에 먼저 둠).
// 소리·영상은 내장 재생기(재생 위치 기억), csv 는 칸 고치기 표, html 은 sandbox iframe 에 그려진 모습(설치형), 모르는 형식은 크기·시각 + 기본 앱으로 열기(설치형).
// 순수 함수(파일 종류·csv·PDF 메모·그림 좌표)는 DOM 없이 node 시험(tests/js/fileview.test.mjs).
import { isImeKeyEvent } from "./ime.js";
import { h, icon, toast, dialog, fmtBytes, fmtTime } from "./ui.js";
import { foldLine } from "./ui/foldline.js";
import { extname, basename, dirname } from "./links.js";
import { parseHighlights, writeHighlight, eraseHighlight, samePdf } from "./pdfhighlights.js";
import { pdfRenderer, pageNumber } from "./pdfviewer.js";

const KINDS = {
  image: ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"],
  pdf: ["pdf"],
  audio: ["mp3", "wav", "ogg", "oga", "m4a", "flac", "opus", "aac"],
  video: ["mp4", "m4v", "webm", "ogv", "mov", "mkv", "3gp"], // webm·3gp 는 소리만 든 것도 video 요소가 튼다
  csv: ["csv", "tsv"],
  html: ["html", "htm"], // 설치형은 그려진 모습(htmlView), 원문 전환·웹판은 글 편집기(R0690)
  text: ["txt", "json", "jsonc", "css", "scss", "less", "log", "js", "mjs", "cjs", "ts", "tsx", "jsx", "py", "rs", "go", "java", "kt", "c", "h", "cpp", "hpp", "cs",
    "rb", "php", "lua", "r", "swift", "dart", "sh", "ps1", "bat", "cmd", "sql", "xml", "vue", "yaml", "yml", "toml", "ini", "cfg", "conf",
    "tex", "bib", "gitignore", "env", "base"],
};
const BY_EXT = new Map(Object.entries(KINDS).flatMap(([k, list]) => list.map((e) => [e, k])));

/** 'note'·'canvas'·'image'·'pdf'·'audio'·'video'·'csv'·'html'·'text'·'other' */
export function fileKind(p) {
  const e = extname(p);
  if (e === "md") return "note";
  if (e === "canvas") return "canvas";
  return BY_EXT.get(e) || "other";
}

const MIME = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml", bmp: "image/bmp", avif: "image/avif",
  pdf: "application/pdf", mp3: "audio/mpeg", wav: "audio/wav", ogg: "audio/ogg", oga: "audio/ogg", opus: "audio/ogg", m4a: "audio/mp4", flac: "audio/flac", aac: "audio/aac",
  mp4: "video/mp4", m4v: "video/mp4", webm: "video/webm", ogv: "video/ogg", mov: "video/quicktime", mkv: "video/x-matroska", "3gp": "video/3gpp" };
export const mimeOf = (p) => MIME[extname(p)] || "application/octet-stream";

const ARCHIVE = new Set(["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz"]);
const ICON_OF = { note: "note", canvas: "canvas", image: "image", pdf: "f-pdf", audio: "f-audio", video: "f-video", csv: "f-table", html: "f-code", text: "f-code", other: "file" };
/** 트리·탭·즐겨찾기 아이콘 이름(ui.js ALIAS) */
export const fileIcon = (p) => (ARCHIVE.has(extname(p)) ? "f-other" : ICON_OF[fileKind(p)]);

/** 글로 열 상한 — 넘으면 '모르는 형식' 보기(편집기가 멈추지 않게). shortcut: 크기만 봄, 큰 로그 보기가 필요하면 조각 읽기로 */
export const TEXT_MAX = 8 * 1024 * 1024;
/** PDF·소리·영상을 통째로 메모리에 올리는 상한(웹판·asset 주소 못 받은 때). 설치판은 STREAM_MIN 넘는 소리·영상과 이 상한 넘는 PDF 를 asset 주소(Range)로 */
export const BLOB_MAX = 512 * 1024 * 1024;
/** 설치판에서 소리·영상을 통째로 읽지 않고 asset 주소로 트는 크기 */
export const STREAM_MIN = 64 * 1024 * 1024;

/** 바이트 → {text, bom, bad}: UTF-8 이 아니면 bad(편집하면 깨지므로 읽기만), 앞 BOM 은 저장 때 되살린다 */
export function decodeText(bytes) {
  const b = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const bom = b.length >= 3 && b[0] === 0xef && b[1] === 0xbb && b[2] === 0xbf;
  try { return { text: new TextDecoder("utf-8", { fatal: true }).decode(b), bom, bad: false }; } // 기본 디코더가 앞 BOM 을 뺀다
  catch { return { text: new TextDecoder("utf-8").decode(b), bom, bad: true }; }
}

// ---------- CSV ----------
/** 구분자: tsv 는 탭, 아니면 첫 레코드의 따옴표 밖에서 ; 가 , 보다 많으면 ; */
export function csvDelim(path, text) {
  if (extname(path) === "tsv") return "\t";
  let semi = 0, comma = 0, q = false;
  for (const c of String(text)) {
    if (c === '"') q = !q; // "" 는 두 번 뒤집혀 그대로
    else if (q) continue;
    else if (c === "\n" || c === "\r") break;
    else if (c === ";") semi++;
    else if (c === ",") comma++;
  }
  return semi > comma ? ";" : ",";
}
/** 줄 끝(\r\n 또는 \n)·끝 줄바꿈 있음 */
export function csvMeta(text) { return { eol: /\r\n/.test(text) ? "\r\n" : "\n", trailing: /\r?\n$/.test(text) }; }
/** RFC 4180 읽기(따옴표 안 구분자·줄바꿈·"" 허용). 줄 길이가 달라도 그대로. 닫히지 않은 따옴표·닫는 따옴표 뒤 글자는 Error(고쳐 쓰면 원문이 바뀌므로) */
export function parseCsv(text, d = ",") {
  const rows = [];
  let row = [], f = "", q = false, quoted = false, open = 0;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) {
      if (c === '"') { if (text[i + 1] === '"') { f += '"'; i++; } else q = false; }
      else f += c;
    } else if (quoted && c !== d && c !== "\n" && c !== "\r") throw new Error(`${i + 1}번째 글자: 닫는 따옴표 뒤에는 구분자나 줄바꿈만 와요.`);
    else if (c === '"' && f === "" && !quoted) { q = true; quoted = true; open = i; }
    else if (c === d) { row.push(f); f = ""; quoted = false; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && text[i + 1] === "\n") i++;
      row.push(f); rows.push(row); row = []; f = ""; quoted = false;
    } else f += c;
  }
  if (q) throw new Error(`${open + 1}번째 글자의 따옴표가 닫히지 않았어요.`);
  if (f !== "" || quoted || row.length) { row.push(f); rows.push(row); }
  return rows;
}
/** 표 → 글(필요한 칸만 따옴표) */
export function toCsv(rows, d = ",", { eol = "\n", trailing = true } = {}) {
  // 첫 줄의 , ; 도 감싼다 — csvDelim 이 첫 레코드 따옴표 밖만 세므로 다시 열 때 구분자가 바뀌지 않게
  const q = (s, head) => (s.includes(d) || /["\r\n]/.test(s) || head && d !== "\t" && /[,;]/.test(s) ? '"' + s.replace(/"/g, '""') + '"' : s);
  return rows.map((r, i) => r.map((c) => q(String(c ?? ""), i === 0)).join(d)).join(eol) + (trailing && rows.length ? eol : "");
}

/** 되돌리기 기록(글 판 목록) — 표 고치기용 */
export class TextHistory {
  constructor(text) { this.list = [text]; this.at = 0; }
  push(text) { if (text === this.list[this.at]) return; this.list = this.list.slice(0, this.at + 1); this.list.push(text); if (this.list.length > 200) this.list.shift(); this.at = this.list.length - 1; }
  undo() { if (this.at > 0) this.at--; return this.list[this.at]; }
  redo() { if (this.at < this.list.length - 1) this.at++; return this.list[this.at]; }
}

// ---------- PDF ----------
/** '#page=3&height=400' 의 뒤쪽('page=3&height=400') → {page, height}(없으면 0) */
export function pdfRef(sub) {
  const o = { page: 0, height: 0 };
  for (const part of String(sub || "").split("&")) {
    const m = /^(page|height)=(\d+)$/.exec(part.trim());
    if (m) o[m[1]] = Number(m[2]);
  }
  return o;
}
/** PDF 메모 노트 경로: '폴더/책.pdf' → '폴더/책.pdf 메모.md'(이름이 '책.pdf' 와 달라 [[책.pdf]] 가 노트로 풀리지 않음) */
export const memoPath = (pdf) => pdf + " 메모.md";
const MEMO_RE = /^\s*[-*]\s+\[\[([^\[\]|#\n]+)#page=(\d+)(?:\|[^\[\]\n]*)?\]\]\s*(.*)$/;
/** 메모 노트 글 → 이 PDF 를 가리키는 줄 [{line, page, text}](쪽 순) */
export function parseMemos(text, pdfPath) {
  const out = [];
  String(text || "").split("\n").forEach((l, line) => {
    const m = MEMO_RE.exec(l.replace(/\r$/, "")); // CRLF 메모도 같은 줄 번호로 읽는다
    if (m && samePdf(m[1].trim(), String(pdfPath))) out.push({ line, page: Number(m[2]), text: m[3].trim() });
  });
  return out.sort((a, b) => a.page - b.page || a.line - b.line);
}
/** 메모 한 줄 더한 글: '- [[책.pdf#page=3]] 메모' — 쪽 링크라 백링크·그래프에도 잡힌다 */
export function addMemo(text, link, page, memo) {
  const head = String(text || "").trim() ? String(text).replace(/\n*$/, "\n") : `# ${basename(link)} 메모\n\n`;
  return head + `- [[${link}#page=${pageNumber(page)}]] ${String(memo).replace(/\s*\n\s*/g, " ").trim()}\n`;
}
/** line 번째 줄 지운 글 */
export function removeLine(text, line) { const ls = String(text).split("\n"); ls.splice(line, 1); return ls.join("\n"); }

// ---------- 그림 좌표 ----------
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
/** 상자에 맞추는 배율(작은 그림은 키우지 않음) */
export function fitScale(nw, nh, bw, bh) { return nw > 0 && nh > 0 && bw > 0 && bh > 0 ? Math.min(1, bw / nw, bh / nh) : 1; }
/** 보기 v{s,x,y}(그림 왼쪽 위가 상자의 x,y, 배율 s)를 상자 안 점 px,py 를 고정점으로 f 배 */
export function zoomAt(v, f, px, py) {
  const s = clamp(v.s * f, 0.02, 32), k = s / v.s;
  return { s, x: px - (px - v.x) * k, y: py - (py - v.y) * k };
}
/** 상자 좌표 사각형 r{x,y,w,h}(음수 폭 허용) → 그림 픽셀 사각형(그림 안으로 자름), 너무 작으면 null */
export function toSrcRect(r, v, nw, nh) {
  const x0 = clamp(Math.round((Math.min(r.x, r.x + r.w) - v.x) / v.s), 0, nw), x1 = clamp(Math.round((Math.max(r.x, r.x + r.w) - v.x) / v.s), 0, nw);
  const y0 = clamp(Math.round((Math.min(r.y, r.y + r.h) - v.y) / v.s), 0, nh), y1 = clamp(Math.round((Math.max(r.y, r.y + r.h) - v.y) / v.s), 0, nh);
  return x1 - x0 < 2 || y1 - y0 < 2 ? null : { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
}
/** 같은 폴더 그림 중 앞·뒤(이름순, 끝에서 돌아감). 하나뿐이면 null */
export function imageNeighbors(paths, path) {
  const sib = [...paths].filter((p) => dirname(p) === dirname(path) && fileKind(p) === "image").sort((a, b) => a.localeCompare(b));
  const i = sib.indexOf(path), n = sib.length;
  if (i < 0 || n < 2) return { prev: null, next: null, index: i, count: n };
  return { prev: sib[(i - 1 + n) % n], next: sib[(i + 1) % n], index: i, count: n };
}
/** 편집 저장 형식: png·jpg·webp 는 그대로, 그 밖(bmp·avif)은 png 사본. gif(움직임)·svg(벡터)는 편집 안 함 */
export function editFormat(path) {
  const e = extname(path);
  if (e === "gif" || e === "svg") return null;
  if (e === "png" || e === "webp") return { mime: "image/" + e, ext: e, overwrite: true };
  if (e === "jpg" || e === "jpeg") return { mime: "image/jpeg", ext: e, overwrite: true };
  return { mime: "image/png", ext: "png", overwrite: false };
}
/** 사본 이름: '폴더/사진.jpg' → '폴더/사진 편집.jpg'(겹치면 uniquePath 가 ' 1' …) */
export function editedName(path, ext) {
  const b = basename(path), dot = b.lastIndexOf(".");
  return (dirname(path) ? dirname(path) + "/" : "") + (dot > 0 ? b.slice(0, dot) : b) + " 편집." + (ext || extname(path));
}

/** 설치형 '기본 앱으로 열기'에서 막는 형식(실행되는 파일) — Rust vault_open_path 와 같은 목록 */
export const RUNNABLE = new Set(["exe", "com", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msi", "msp", "scr", "lnk", "url", "hta", "cpl", "reg", "jar", "pif", "msc", "appref-ms", "application", "gadget", "inf", "sct", "chm", "dll", "sys", "xll", "website",
  "py", "pyw", "pyc", "pyz", "pyzw", "sh", "bash", "ahk", "au3", "pl", "rb"]);

// ---------- 화면 조각 ----------
const btn = (ic, label, fn, attrs = {}) => h("button", { type: "button", class: "ib", title: label, "aria-label": label, on: { click: fn }, ...attrs }, icon(ic));
const bar = (...kids) => h("div", { class: "fv-bar", role: "toolbar" }, ...kids);
const blobUrl = (bytes, path) => URL.createObjectURL(new Blob([bytes], { type: mimeOf(path) }));

/** 모르는 형식(또는 너무 큰 파일): 크기·수정 시각 + 기본 앱·폴더·글로 열기 */
export function otherView({ path, stat, note = "", openExternal, asText }) {
  const facts = h("dl", { class: "fv-facts" },
    h("dt", { text: "형식" }), h("dd", { text: extname(path) ? extname(path).toUpperCase() : "확장자 없음" }),
    h("dt", { text: "크기" }), h("dd", { text: stat ? fmtBytes(stat.size) : "?" }),
    h("dt", { text: "수정" }), h("dd", { text: stat && stat.mtime ? fmtTime(stat.mtime) : "?" }),
    h("dt", { text: "경로" }), h("dd", { text: path }));
  const acts = h("div", { class: "fv-acts" });
  if (openExternal) {
    if (!RUNNABLE.has(extname(path))) acts.append(h("button", { type: "button", class: "btn primary", on: { click: () => openExternal(false) } }, icon("open-ext"), "기본 앱으로 열기"));
    acts.append(h("button", { type: "button", class: "btn", on: { click: () => openExternal(true) } }, icon("reveal-ext"), "폴더에서 보기"));
  }
  if (asText) acts.append(h("button", { type: "button", class: "btn", title: "글 파일이면 편집기로 — 아니면 깨져 보여요(읽기만)", on: { click: asText } }, icon("f-code"), "글로 열기"));
  const el = h("div", { class: "doc-scroll" }, h("div", { class: "page fv-other" },
    h("div", { class: "fv-other-ico" }, icon(fileIcon(path))), h("h2", { class: "fv-other-name", text: basename(path) }),
    note ? h("p", { class: "muted", text: note }) : null, facts, acts,
    openExternal && RUNNABLE.has(extname(path)) ? h("p", { class: "muted small", text: "실행되는 파일이라 앱에서 열지 않아요." }) : null));
  return { el, destroy() {} };
}

/** 소리·영상: 내장 재생기, 재생 위치 기억(pos·savePos) */
export function mediaView({ path, bytes, stream, kind, pos = 0, savePos, fallback }) {
  const url = stream || blobUrl(bytes, path); // stream: asset 주소(큰 파일, 지울 것 없음 — revoke 는 blob: 아니면 아무 일 안 함)
  const m = h(kind === "audio" ? "audio" : "video", { class: "fv-" + kind, controls: true, preload: "metadata", src: url });
  let last = 0;
  m.addEventListener("loadedmetadata", () => { if (pos > 1 && pos < m.duration - 1) m.currentTime = pos; }, { once: true });
  m.addEventListener("timeupdate", () => { if (savePos && Math.abs(m.currentTime - last) > 10) { last = m.currentTime; savePos(m.currentTime); } });
  m.addEventListener("error", () => { if (stream && fallback) return fallback(); el.append(h("p", { class: "badge warn", text: "이 기기에서 이 형식(코덱)을 틀지 못해요." })); });
  const rate = h("select", { class: "input fv-rate", "aria-label": "재생 속도", title: "재생 속도", on: { change: () => { m.playbackRate = Number(rate.value); } } },
    ...[0.5, 0.75, 1, 1.25, 1.5, 2].map((r) => h("option", { value: String(r), text: r + "×", ...(r === 1 ? { selected: true } : {}) })));
  const el = h("div", { class: "fv-wrap fv-media-wrap" }, bar(h("span", { class: "fv-title", text: basename(path) }), h("span", { class: "grow" }), rate), h("div", { class: "fv-media-box" }, m));
  return { el, destroy() { if (savePos && m.currentTime) savePos(m.currentTime); m.pause(); m.removeAttribute("src"); URL.revokeObjectURL(url); } };
}

/**
 * .html·.htm 그려진 모습(R0690): `sandbox` iframe 에 Rust `ergohtml` 주소를 건다 — 문서가 자기 응답 머리의 CSP(바깥 주소 없음·인라인 style 허용)를 받으므로
 * 노트 본체 CSP 는 그대로다(blob·srcdoc 문서는 본체 CSP 를 물려받아 style 이 막힘 — tests/js/htmlview_screen.mjs 가 그 길을 실제로 보여 준다).
 * env: {path, url(scripts) → Promise<주소>, openExternal, scripts(처음 켬 여부, 기본 true), onScripts(켬 여부) — 끈 선택을 앱이 경로 기준으로 기억}.
 * 스크립트는 기본 켜짐(R0690 후속, 사용자 2026-12-05 — 단계별 대화형 교재가 바로 움직여야 한다). 안전 근거: 문서 CSP 가 `default-src 'none'`(연결·틀·폼·base 없음, 스크립트는
 * 인라인만·eval 없음, crates/ergo-note-plugin/src/html_serve.rs `csp`)이고 iframe 은 `sandbox="allow-scripts"` 만(`allow-same-origin` 없음 = 같은 출처 아님)이라
 * 스크립트가 볼트·앱·바깥에 닿지 못한다(격리 시험 표: docs/설계도.md '.html 그려 보기'). 스위치로 끄면 `sandbox=""`+스크립트 없음으로 다시 그리고,
 * 끈 선택은 앱이 경로 기준 세션 메모리(htmlscripts.js)에 기억해 보기를 새로 만들어도(이름 바꾸기·바깥 변경·탭 전환) 유지하고, 파일에는 저장하지 않는다(앱을 끄면 사라짐).
 * 예외: 앱을 켤 때 '지난 탭 다시 열기'로 열리는 .html 은 스크립트를 끈 채로 연다 — 끝나지 않는 스크립트가 출처 다른 sandbox 틀에서도 부모 메인 스레드를 멈추는 것을
 * WebKitGTK 2.52 에서 쟀고(바쁜 반복 15초), 끄는 스위치도 그 멈춘 화면 안에 있어서다. 켜 두고 멈추면 다음 시작 때 다시 꺼진 채로 열려 되풀이가 끊긴다(막대에 "켜면 움직여요"). 링크: 같은 문서 # 이동만 된다. 바깥 주소는 본체 frame-src 가, 다른 파일은 처리기가 막고,
 * 틀이 한 번 더 불러지면(막힌 이동 때문에 문서가 안내 쪽·오류 쪽으로 바뀜) 원래 문서를 다시 그리며 알린다.
 */
export function htmlView(env) {
  let scripts = env.scripts !== false, dead = false, serial = 0, restores = 0, frame = null;
  const box = h("div", { class: "fv-html-box" });
  const status = h("p", { class: "badge warn fv-html-status", role: "status", hidden: true });
  const fail = (msg) => { status.textContent = msg; status.hidden = false; };
  const draw = async () => {
    const id = ++serial;
    status.hidden = true;
    let src;
    try { src = await env.url(scripts); } catch (e) { if (!dead && id === serial) fail("그려 볼 주소를 받지 못했어요: " + (e && e.message || e)); return; }
    if (dead || id !== serial) return;
    // 틀을 새로 만든다 — sandbox 속성은 불러오기 전에 정해져야 하고, 옛 문서의 스크립트가 남지 않게
    const fr = h("iframe", { class: "fv-html", title: basename(env.path) + " — 그려진 모습", sandbox: scripts ? "allow-scripts" : "", referrerpolicy: "no-referrer", src });
    let loads = 0;
    fr.addEventListener("load", () => {
      if (dead || fr !== frame) return;
      try { if (fr.contentWindow.location.href === "about:blank") return; } catch { /* 다른 출처 문서 — 정상 */ }
      if (++loads < 2) return;
      if (++restores > 3) { fail("문서가 스스로 다른 곳으로 가려 해서 멈췄어요. '다시 그리기'를 눌러 주세요."); return; }
      toast("이 보기에서는 바깥 주소·다른 파일로 이동하지 않아요.", "info");
      draw();
    });
    frame = fr;
    box.replaceChildren(fr);
  };
  const again = () => { restores = 0; draw(); };
  const hint = h("span", { class: "fv-hint muted small", text: "켜면 움직여요", hidden: scripts });
  const sw = h("input", { type: "checkbox", class: "switch", role: "switch", "aria-label": "스크립트 실행", checked: scripts,
    title: "이 문서의 인라인 스크립트 실행 — 끄면 앱을 끌 때까지 이 파일은 꺼진 채 열려요. 문서 안에서만 돌아요: 바깥 주소·앱·볼트 파일에는 닿지 못해요",
    on: { change: () => { scripts = sw.checked; hint.hidden = scripts; env.onScripts?.(scripts); again(); } } });
  const head = bar(h("span", { class: "grow" }), hint, h("label", { class: "fv-switch" }, sw, h("span", { text: "스크립트 실행" })),
    btn("sync", "다시 그리기", again),
    env.openExternal ? btn("open-ext", "기본 앱으로 열기", () => env.openExternal(false)) : null);
  head.title = "그려진 모습 · 바깥 주소·다른 파일 링크는 열리지 않아요"; // 파일 이름은 탭·제목 줄에 이미 있다
  const el = h("div", { class: "fv-wrap fv-html-wrap" }, head, status, box);
  draw();
  return { el, destroy() { dead = true; ++serial; box.replaceChildren(); frame = null; }, get scripts() { return scripts; } };
}

/**
 * PDF: 현재 쪽의 글자 선택·4색 강조 + 메모 칸(옆 노트 '책.pdf 메모.md').
 * 설치형 readRange 는 원본을 통째로 읽지 않는다. stream 은 설치형 내장 보기에서만 사용한다.
 */
export function pdfView(env) {
  let url = env.stream || null, dead = false, native = false, count = 0, text = "", marks = [], writing = Promise.resolve();
  let page = env.page || 1, reader;
  const frameBox = h("div", { class: "fv-pdf-box" });
  const showNative = async () => {
    if (!url && !env.bytes && env.size > BLOB_MAX) throw new Error("큰 PDF 기본 보기 주소가 없어요.");
    if (!url) url = env.stream || blobUrl(env.bytes || await env.readRange(0, env.size), env.path);
    if (!dead && native) frameBox.replaceChildren(h("iframe", { class: "fv-pdf", src: url + "#page=" + page, title: basename(env.path) + " PDF 기본 보기" }));
  };
  const pageIn = h("input", { class: "input fv-page", type: "number", min: "1", value: String(page), "aria-label": "쪽", title: "쪽 번호 — Enter 로 이동" });
  const pageCount = h("span", { class: "muted small", text: "/ …" });
  const updatePage = (n, total) => { page = n; pageIn.value = String(page); memoPage.value = String(page); env.setPage(page); if (total) { count = total; pageIn.max = String(total); pageCount.textContent = "/ " + total; } };
  const go = (n) => { updatePage(pageNumber(n, count || Number.MAX_SAFE_INTEGER), count); if (native) showNative().catch(() => toast("기본 보기를 열지 못했어요.", "warn")); else reader?.go(page); };
  pageIn.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) go(Number(pageIn.value)); });
  const list = h("div", { class: "fv-memo-list" });
  const memoPage = h("input", { class: "input fv-page", type: "number", min: "1", value: String(page), "aria-label": "메모 쪽" });
  const memoText = h("input", { class: "input fv-memo-text", placeholder: "이 쪽 메모 (Enter)", "aria-label": "메모 글" });
  const draw = async () => {
    text = await env.memos.read();
    if (dead) return;
    marks = parseHighlights(text, env.path, count || Number.MAX_SAFE_INTEGER);
    const items = parseMemos(text, env.path);
    const snapshot = text;
    const byLine = new Map(marks.map((m) => [m.line, m]));
    list.replaceChildren(...(items.length ? items.map((m) => h("div", { class: "fv-memo" },
      h("button", { type: "button", class: "fv-memo-go", title: m.page + "쪽으로", on: { click: () => go(m.page) } }, h("span", { class: "fv-memo-page", text: "p." + m.page }), h("span", { text: byLine.has(m.line) ? `강조 · ${byLine.get(m.line).text}` : m.text.replace(/ <!-- odyssey-pdf-highlight:.*$/, "") || "(빈 메모)" })),
      btn("x", "이 메모 지우기", () => change((t) => byLine.has(m.line) ? eraseHighlight(t, env.path, byLine.get(m.line).key) :
        // 옆에서 편집되어 줄이 밀렸으면 다른 줄을 지우지 않는다.
        (String(t).split("\n")[m.line] === String(snapshot).split("\n")[m.line] ? removeLine(t, m.line) : t)))))
      : [h("p", { class: "muted small", text: "아직 메모가 없어요. 쪽 번호와 글을 넣고 Enter — '" + basename(memoPath(env.path)) + "' 노트에 [[쪽 링크]]로 쌓여 백링크·찾기에도 잡혀요." })]));
    reader?.redraw();
  };
  // 연달아 색을 누르거나 메모를 더해도 읽기→고치기→쓰기 한 묶음을 순서대로 처리한다.
  const change = (fn) => {
    writing = writing.then(async () => { const before = await env.memos.read(); const after = fn(before); if (before !== after) await env.memos.write(after); await draw(); return true; })
      .catch(() => { toast("메모를 저장하지 못했어요. 다시 시도해 주세요.", "warn"); return false; });
    return writing;
  };
  const add = async () => {
    const t = memoText.value.trim();
    if (!t) return;
    const n = Math.min(count || Number.MAX_SAFE_INTEGER, Math.max(1, Number(memoPage.value) || page));
    if (await change((before) => addMemo(before, env.memos.link, n, t))) memoText.value = "";
  };
  memoText.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); add(); } });
  const side = h("aside", { class: "fv-memos", "aria-label": "PDF 메모" },
    h("div", { class: "fv-memos-head" }, h("strong", { text: "메모" }), h("span", { class: "grow" }), btn("note", "메모 노트 열기", () => env.memos.open())),
    h("div", { class: "fv-memo-add" }, memoPage, memoText), list);
  const memoBtn = btn("memo", "메모 칸 보이기·숨기기", () => { side.hidden = !side.hidden; memoBtn.setAttribute("aria-pressed", String(!side.hidden)); }, { "aria-pressed": "true" });
  // 서버의 frame-src 'none'과 설치형의 blob/asset 허용 정책은 다르다.
  // 웹에서는 iframe을 만들지 않고 원본 파일 내려받기를 제공한다(CSP 변경 없음).
  const toggle = env.openExternal ? h("button", { type: "button", class: "btn small", text: "기본 보기로 열기", on: { click: async () => {
    native = !native; reader?.destroy(); reader = null;
    toggle.textContent = native ? "강조 보기로 돌아가기" : "기본 보기로 열기";
    hint.textContent = native ? "기본 보기의 형광펜은 메모 노트에 저장되지 않아요." : "글자를 골라 4색 강조 · 강조를 누르면 지우기";
    if (native) { try { await showNative(); } catch { toast("기본 보기를 열지 못했어요.", "warn"); } } else mount();
  } } }) : env.bytes ? h("a", { class: "btn small", href: url ||= blobUrl(env.bytes, env.path), download: basename(env.path), text: "PDF 내려받기" }) : null;
  const hint = h("span", { class: "fv-hint muted small", text: "글자를 골라 4색 강조 · 강조를 누르면 지우기" });
  const mount = () => {
    reader = pdfRenderer({ ...env, page, marks: () => marks, pageChanged: updatePage, loaded: async (n) => { count = n; await draw(); }, openMemo: (line) => env.memos.open(line),
      change: (value, key) => change((before) => value ? writeHighlight(before, env.memos.link, value, count) : eraseHighlight(before, env.path, key)) });
    frameBox.replaceChildren(reader.el);
  };
  const zoomOut = btn("zoom-out", "PDF 축소", () => reader?.zoom(1 / 1.2)), zoomIn = btn("zoom-in", "PDF 확대", () => reader?.zoom(1.2));
  const ext = env.openExternal ? btn("open-ext", "기본 앱으로 열기", () => env.openExternal(false)) : null;
  const el = h("div", { class: "fv-wrap fv-pdf-wrap" },
    foldLine(bar(btn("prev", "앞 쪽", () => go(page - 1)), pageIn, pageCount, btn("chev", "다음 쪽", () => go(page + 1)),
      zoomOut, zoomIn, hint, h("span", { class: "grow" }), toggle, ext, memoBtn), [hint, toggle, ext, zoomOut, zoomIn]),
    h("div", { class: "fv-pdf-main" }, frameBox, side));
  mount();
  return { el, go, destroy() { dead = true; reader?.destroy(); if (url) URL.revokeObjectURL(url); } };
}

/**
 * 그림: 확대(휠·단추)·끌기·맞춤·실제 크기(더블클릭 전환)·앞뒤(←→) + 돌리기·뒤집기·자르기, Ctrl+Z 되돌리기, Ctrl+S 저장.
 * env: {path, bytes, neighbors{prev,next,index,count}, open(p), save(bytes, {overwrite}) → Promise, markDirty(on)}
 */
export function imageView(env) {
  const url = blobUrl(env.bytes, env.path);
  const fmt = editFormat(env.path);
  const img = h("img", { class: "fv-img", src: url, alt: basename(env.path), draggable: "false" });
  const stage = h("div", { class: "fv-stage", tabindex: "0", "aria-label": basename(env.path) + " 그림 — 휠 확대, 끌어 옮기기, ←→ 앞뒤" }, img);
  let shown = img, nw = 0, nh = 0, v = { s: 1, x: 0, y: 0 }, cur = null, saved = null, undo = [], cropMode = false, cropEl = null, cropRect = null;
  const pct = h("span", { class: "fv-zoom", text: "100%" });
  const chip = h("span", { class: "fv-dirty", hidden: true, text: "저장 안 됨" });
  const apply = () => { shown.style.transform = `translate(${v.x}px, ${v.y}px) scale(${v.s})`; pct.textContent = Math.round(v.s * 100) + "%"; };
  const box = () => stage.getBoundingClientRect();
  const fit = () => { const b = box(); const s = fitScale(nw, nh, b.width - 32, b.height - 32); v = { s, x: (b.width - nw * s) / 2, y: (b.height - nh * s) / 2 }; apply(); };
  const actual = () => { const b = box(); v = { s: 1, x: (b.width - nw) / 2, y: (b.height - nh) / 2 }; apply(); };
  const zoom = (f, px, py) => { const b = box(); v = zoomAt(v, f, px ?? b.width / 2, py ?? b.height / 2); apply(); };
  img.addEventListener("load", () => { nw = img.naturalWidth || 300; nh = img.naturalHeight || 150; fit(); });
  const ro = new ResizeObserver(() => { if (nw && !cropMode) fit(); });
  ro.observe(stage);
  stage.addEventListener("wheel", (e) => { e.preventDefault(); const b = box(); zoom(e.deltaY < 0 ? 1.15 : 1 / 1.15, e.clientX - b.left, e.clientY - b.top); }, { passive: false });
  stage.addEventListener("dblclick", () => (Math.abs(v.s - 1) < 0.01 ? fit() : actual()));
  stage.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    stage.focus();
    const b = box(), sx = e.clientX, sy = e.clientY, v0 = { ...v };
    stage.setPointerCapture(e.pointerId);
    if (cropMode) {
      cropRect = { x: sx - b.left, y: sy - b.top, w: 0, h: 0 };
      if (!cropEl) { cropEl = h("div", { class: "fv-crop" }); stage.append(cropEl); }
    }
    const move = (ev) => {
      if (cropMode) {
        cropRect.w = ev.clientX - sx; cropRect.h = ev.clientY - sy;
        Object.assign(cropEl.style, { left: Math.min(cropRect.x, cropRect.x + cropRect.w) + "px", top: Math.min(cropRect.y, cropRect.y + cropRect.h) + "px", width: Math.abs(cropRect.w) + "px", height: Math.abs(cropRect.h) + "px" });
      } else { v = { ...v0, x: v0.x + ev.clientX - sx, y: v0.y + ev.clientY - sy }; apply(); }
    };
    const up = () => { stage.removeEventListener("pointermove", move); stage.removeEventListener("pointerup", up); stage.removeEventListener("pointercancel", up); };
    stage.addEventListener("pointermove", move); stage.addEventListener("pointerup", up); stage.addEventListener("pointercancel", up);
  });
  // ---- 편집(canvas) ----
  const canvasOf = (w, hh) => { const c = document.createElement("canvas"); c.width = w; c.height = hh; c.className = "fv-img"; return c; };
  const base = () => { if (cur) return cur; const c = canvasOf(nw, nh); c.getContext("2d").drawImage(img, 0, 0); return c; };
  // 저장 안 됨 = 마지막 저장 판(saved, null 은 원본)과 지금 판이 다름 — 이력 개수로 보면 저장 중 되돌리기에서 틀린다
  const isDirty = () => cur !== saved;
  const setDirty = () => { const d = isDirty(); chip.hidden = !d; saveBtn.disabled = !d; env.markDirty && env.markDirty(d); };
  const replace = (c, push = true) => {
    if (push) undo.push(cur);
    cur = c; nw = c ? c.width : img.naturalWidth; nh = c ? c.height : img.naturalHeight;
    const next = c || img;
    if (next !== shown) { shown.replaceWith(next); shown = next; }
    fit(); setDirty();
  };
  const edit = (fn) => {
    if (!fmt) { toast("움직이는 gif·벡터 svg 는 여기서 고치지 않아요(그림이 바뀌어요).", "warn"); return; }
    if (!nw) return;
    try { replace(fn(base())); } catch (e) { toast("그림을 고치지 못했어요(너무 큰 그림일 수 있어요): " + e.message, "err"); }
  };
  const rotate = (dir) => edit((src) => { const c = canvasOf(src.height, src.width), g = c.getContext("2d"); g.translate(c.width / 2, c.height / 2); g.rotate(dir * Math.PI / 2); g.drawImage(src, -src.width / 2, -src.height / 2); return c; });
  const flip = () => edit((src) => { const c = canvasOf(src.width, src.height), g = c.getContext("2d"); g.translate(c.width, 0); g.scale(-1, 1); g.drawImage(src, 0, 0); return c; });
  const endCrop = () => { cropMode = false; cropRect = null; if (cropEl) { cropEl.remove(); cropEl = null; } cropBtn.setAttribute("aria-pressed", "false"); stage.classList.remove("cropping"); cropOk.hidden = true; };
  const doCrop = () => {
    const r = cropRect && toSrcRect(cropRect, v, nw, nh);
    endCrop();
    if (!r) { toast("자를 곳을 그림 위에 끌어 그려 주세요.", "info"); return; }
    edit((src) => { const c = canvasOf(r.w, r.h); c.getContext("2d").drawImage(src, r.x, r.y, r.w, r.h, 0, 0, r.w, r.h); return c; });
  };
  const cropBtn = btn("crop", "자르기 — 그림 위에 끌어 그린 뒤 Enter", () => { if (!fmt) return edit(() => null); if (cropMode) return endCrop(); cropMode = true; cropBtn.setAttribute("aria-pressed", "true"); stage.classList.add("cropping"); cropOk.hidden = false; stage.focus(); }, { "aria-pressed": "false" });
  const cropOk = h("button", { type: "button", class: "btn small", hidden: true, on: { click: doCrop } }, "자르기 적용");
  const doUndo = () => { if (undo.length) { const prev = undo.pop(); replace(prev, false); } };
  const save = async () => {
    if (!isDirty()) return;
    const choice = await dialog({ title: "편집한 그림 저장", body: h("p", { text: fmt.overwrite ? "사본으로 남길까요, 원본을 바꿀까요? 원본을 바꾸면 옛 판은 휴지통(.trash)에 남아요." : "이 형식은 png 사본으로만 저장해요." }),
      buttons: [{ label: "취소", value: null }, ...(fmt.overwrite ? [{ label: "원본 덮어쓰기", kind: "danger", value: "over" }] : []), { label: "사본으로 저장", kind: "primary", enter: true, value: "copy" }] });
    if (!choice) return;
    const snap = cur; // 저장하는 사이 더한 편집은 저장 끝나도 '저장 안 됨'으로 남긴다
    const blob = await new Promise((r) => (snap || base()).toBlob(r, fmt.mime, 0.92)); // snap null = 되돌린 원본
    if (!blob) { toast("그림을 만들지 못했어요.", "err"); return; }
    try {
      await env.save(new Uint8Array(await blob.arrayBuffer()), { overwrite: choice === "over", ext: fmt.ext });
      saved = snap;
      if (cur === snap) undo = [];
      setDirty();
    } catch (e) { toast("저장하지 못했어요: " + e.message, "err", 8000); }
  };
  const saveBtn = btn("check", "저장 (Ctrl+S)", save, { disabled: "" });
  stage.addEventListener("keydown", (e) => {
    const k = e.key, mod = e.ctrlKey || e.metaKey;
    if (mod && k.toLowerCase() === "z") { e.preventDefault(); doUndo(); }
    else if (mod && k.toLowerCase() === "s") { e.preventDefault(); save(); }
    else if (cropMode && k === "Enter") { e.preventDefault(); doCrop(); }
    else if (cropMode && k === "Escape") { e.preventDefault(); e.stopPropagation(); endCrop(); }
    else if (k === "ArrowLeft" && env.neighbors.prev) env.open(env.neighbors.prev);
    else if (k === "ArrowRight" && env.neighbors.next) env.open(env.neighbors.next);
    else if (k === "+" || k === "=") zoom(1.25);
    else if (k === "-") zoom(0.8);
    else if (k === "0") fit();
    else if (k === "1") actual();
  });
  const nb = env.neighbors;
  const editTip = fmt ? "" : " (gif·svg 는 편집 안 함)";
  const smaller = btn("zoom-out", "축소 (-)", () => zoom(0.8)), larger = btn("zoom-in", "확대 (+)", () => zoom(1.25));
  const one = h("button", { type: "button", class: "btn small", title: "실제 크기 (1)", on: { click: actual } }, "1:1"), fitBtn = btn("fit", "화면에 맞춤 (0)", fit);
  const rotL = btn("rot-l", "왼쪽으로 돌리기" + editTip, () => rotate(-1)), rotR = btn("rot-r", "오른쪽으로 돌리기" + editTip, () => rotate(1)), flipBtn = btn("flip", "좌우 뒤집기" + editTip, flip), undoBtn = btn("undo", "되돌리기 (Ctrl+Z)", doUndo);
  const el = h("div", { class: "fv-wrap fv-image-wrap" },
    foldLine(bar(btn("prev", "앞 그림 (←)", () => nb.prev && env.open(nb.prev), nb.prev ? {} : { disabled: "" }),
      h("span", { class: "fv-count muted small", text: nb.count > 1 ? `${nb.index + 1}/${nb.count}` : "" }),
      btn("chev", "다음 그림 (→)", () => nb.next && env.open(nb.next), nb.next ? {} : { disabled: "" }),
      h("span", { class: "fv-sep" }),
      smaller, pct, larger, fitBtn, one,
      h("span", { class: "fv-sep" }),
      rotL, rotR, flipBtn, cropBtn, cropOk, undoBtn, h("span", { class: "grow" }), chip, saveBtn), [flipBtn, rotL, one, rotR, fitBtn, undoBtn, cropBtn, pct, smaller, larger]),
    stage);
  return { el, destroy() { ro.disconnect(); URL.revokeObjectURL(url); if (isDirty()) toast(`'${basename(env.path)}' 편집을 저장하지 않고 닫았어요(원본은 그대로).`, "warn"); }, get dirty() { return isDirty(); } };
}

/**
 * csv·tsv 칸 고치기 표. 글이 바뀌면 onChange(글) — 저장·되돌리기 기록·저장 안 된 표시는 노트와 같은 길(app.js onDocChange).
 * 돌려줌 {el, getText, setText, destroy} — 나눈 칸·바깥 바뀜 맞추기(panes.js paneDocSync)가 setText 를 부른다.
 */
export const SHEET_ROWS = 2000;
export function sheetView({ path, text, onChange, toRaw }) {
  let d = csvDelim(path, text), meta = csvMeta(text); // 바깥 바뀜(setText)에서 다시 잰다
  let rows = [], cur = text, sel = { r: 0, c: 0 }, bad = ""; // bad: 표로 못 읽는 글(손상 CSV) — 표 고치기를 막아 원문을 다시 쓰지 않는다
  let hist = new TextHistory(text);
  const table = h("table", { class: "fv-sheet" });
  const info = h("span", { class: "muted small" });
  const emit = (push = true) => { cur = toCsv(rows, d, meta); if (push) hist.push(cur); onChange(cur); };
  const width = () => rows.reduce((n, r) => Math.max(n, r.length), 0);
  const draw = () => {
    if (bad) { table.replaceChildren(); info.textContent = `표로 읽을 수 없어요 — ${bad} 원문으로 고쳐 주세요.`; return; }
    const w = Math.max(1, width()), shownRows = rows.slice(0, SHEET_ROWS);
    table.replaceChildren(...shownRows.map((r, ri) => h("tr", {}, h("th", { class: "fv-rn", text: String(ri + 1) }),
      ...Array.from({ length: w }, (_, ci) => h("td", { contenteditable: "plaintext-only", spellcheck: "false", data: { r: String(ri), c: String(ci) }, text: r[ci] ?? "" })))));
    info.textContent = `${rows.length}줄 × ${w}칸` + (rows.length > SHEET_ROWS ? ` — 처음 ${SHEET_ROWS}줄만 표로(나머지는 원문에서)` : "");
  };
  table.addEventListener("focusin", (e) => { const td = e.target.closest("td"); if (td) sel = { r: Number(td.dataset.r), c: Number(td.dataset.c) }; });
  table.addEventListener("input", (e) => {
    const td = e.target.closest("td");
    if (!td) return;
    const r = Number(td.dataset.r), c = Number(td.dataset.c);
    while (rows[r].length <= c) rows[r].push("");
    rows[r][c] = td.textContent.replace(/\r?\n$/, "");
    emit(false);
    pushSoon();
  });
  let tmr = null;
  const pushSoon = () => { clearTimeout(tmr); tmr = setTimeout(() => hist.push(cur), 600); }; // 한 칸 안 연속 입력은 되돌리기 한 번
  const reset = (t) => { cur = t; try { rows = parseCsv(t, d); bad = ""; } catch (e) { rows = []; bad = e.message; } draw(); };
  const step = (t) => { clearTimeout(tmr); hist.push(cur); const n = t(); if (n !== cur) { reset(n); onChange(n); } };
  table.addEventListener("keydown", (e) => {
    const mod = e.ctrlKey || e.metaKey, k = e.key.toLowerCase();
    if (mod && k === "z" && !e.shiftKey) { e.preventDefault(); step(() => hist.undo()); }
    else if (mod && (k === "y" || (k === "z" && e.shiftKey))) { e.preventDefault(); step(() => hist.redo()); }
    else if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); const nx = table.querySelector(`td[data-r="${sel.r + 1}"][data-c="${sel.c}"]`); if (nx) nx.focus(); }
  });
  const mutate = (fn) => { if (bad) return; clearTimeout(tmr); hist.push(cur); fn(); emit(); draw(); };
  const delRow = h("button", { type: "button", class: "btn small", title: "고른 칸의 줄 지우기", on: { click: () => mutate(() => { if (rows.length > 1) rows.splice(sel.r, 1); }) } }, icon("x"), "줄");
  const delCol = h("button", { type: "button", class: "btn small", title: "고른 칸의 열 지우기", on: { click: () => mutate(() => { if (width() > 1) rows.forEach((r) => r.splice(sel.c, 1)); }) } }, icon("x"), "칸");
  const addCol = h("button", { type: "button", class: "btn small", on: { click: () => mutate(() => rows.forEach((r) => r.splice(sel.c + 1, 0, ""))) } }, icon("plus"), "칸");
  const undoBtn = btn("undo", "되돌리기 (Ctrl+Z)", () => step(() => hist.undo()));
  const el = h("div", { class: "fv-wrap fv-sheet-wrap" },
    foldLine(bar(h("button", { type: "button", class: "btn small", on: { click: () => mutate(() => rows.splice(sel.r + 1, 0, Array(width()).fill(""))) } }, icon("plus"), "줄"),
      addCol, delRow, delCol, undoBtn, info, h("span", { class: "grow" }),
      h("button", { type: "button", class: "btn small", title: "원문(글)으로 고치기", on: { click: toRaw } }, icon("edit"), "원문")), [info, undoBtn, delCol, delRow, addCol]),
    h("div", { class: "doc-scroll fv-sheet-scroll" }, table));
  reset(text);
  // 바깥 바뀜은 이력 새로(Ctrl+Z 가 옛 글로 되돌려 저장하지 않게)
  return { el, getText: () => cur, setText: (t) => { if (t !== cur) { clearTimeout(tmr); d = csvDelim(path, t); meta = csvMeta(t); hist = new TextHistory(t); reset(t); } }, destroy() { clearTimeout(tmr); } };
}
