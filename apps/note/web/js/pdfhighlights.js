// PDF 강조 저장 형식 v1. 원본 PDF 대신 기존 'X.pdf 메모.md'에 쪽 링크와 읽을 수 있는 글을 쓴다.
// 좌표는 회전이 적용된 쪽의 왼쪽 위 기준 [x, y, 폭, 높이](0~1). DOM 없이 검사·왕복한다.
import { basename } from "./links.js";

export const HIGHLIGHT_COLORS = Object.freeze({ yellow: "노랑", green: "초록", blue: "파랑", pink: "분홍" });
const MARK = " <!-- odyssey-pdf-highlight:";
const LINE = /^\s*[-*]\s+\[\[([^\[\]|#\n]+)#page=(\d+)\]\] (.*) <!-- odyssey-pdf-highlight:(\{.*\}) -->\r?$/;
const round = (n) => Math.round(n * 100000) / 100000;
const oneLine = (s) => String(s ?? "").replace(/\s+/g, " ").trim();

/** 외부에서 고친 메모도 검증한다. 틀린 쪽·색·좌표·빈 글은 null(임의로 다른 자리에 옮기지 않음). */
export function validHighlight(value, pageCount = Number.MAX_SAFE_INTEGER) {
  if (!value || !Number.isInteger(pageCount) || pageCount < 1 || !Number.isInteger(value.page) || value.page < 1 || value.page > pageCount ||
      !Object.hasOwn(HIGHLIGHT_COLORS, value.color) || !Array.isArray(value.rects) || !value.rects.length || value.rects.length > 1000) return null;
  const rects = [];
  for (const r of value.rects) {
    if (!Array.isArray(r) || r.length !== 4 || !r.every(Number.isFinite)) return null;
    if (r[0] < 0 || r[1] < 0 || r[2] <= 0 || r[3] <= 0 || r[0] + r[2] > 1.00001 || r[1] + r[3] > 1.00001) return null;
    // 끝점을 반올림하고 1 로 자른 뒤 폭을 낸다 — 따로 반올림하면 x+폭이 1을 넘어 다음 검증에서 떨어진다(멱등)
    const x = round(r[0]), y = round(r[1]);
    const w = round(Math.min(round(r[0] + r[2]), 1) - x), h = round(Math.min(round(r[1] + r[3]), 1) - y);
    if (x < 0 || y < 0 || w <= 0 || h <= 0 || x + w > 1.00001 || y + h > 1.00001) return null;
    const rect = [x, y, w, h];
    if (!rects.some((old) => old.every((v, i) => v === rect[i]))) rects.push(rect);
  }
  rects.sort((a, b) => a[1] - b[1] || a[0] - b[0] || a[2] - b[2] || a[3] - b[3]);
  const text = oneLine(value.text);
  return text ? { page: value.page, color: value.color, text, rects } : null;
}

/** 쪽·위치가 같으면 같은 강조. 다시 칠하면 줄을 늘리지 않고 색·발췌만 바꾼다. */
export const highlightKey = (value) => JSON.stringify([value.page, value.rects]);

/** 링크 대상과 PDF 경로가 같은 파일인가: 한쪽이 다른 쪽의 경로 끝부분(폴더 경계)이면 같다 — 가장 짧은 링크·이름만 쓴 옛 링크는 읽고, 'A/책.pdf' 와 'B/책.pdf' 는 가른다 */
export const samePdf = (a, b) => a === b || a.endsWith("/" + b) || b.endsWith("/" + a);

/** 옛 메모·잘못 고친 강조 줄은 그대로 두고, 올바른 v1 강조만 읽는다. */
export function parseHighlights(text, pdfPath, pageCount = Number.MAX_SAFE_INTEGER) {
  const out = [];
  String(text || "").split("\n").forEach((line, index) => {
    const m = LINE.exec(line);
    if (!m || !samePdf(m[1], String(pdfPath))) return;
    try {
      const payload = JSON.parse(m[4]);
      if (payload.v !== 1) return;
      const item = validHighlight({ ...payload, page: Number(m[2]) }, pageCount);
      if (!item) return;
      const key = highlightKey(item);
      out.push({ ...item, key, line: index });
    } catch { /* 사람의 미완성 편집은 다른 메모와 함께 그대로 둠 */ }
  });
  return out.sort((a, b) => a.page - b.page || a.line - b.line);
}

/** 새 강조 줄 쓰기/같은 자리 덮어쓰기. 나머지 글·CRLF·빈 줄은 보존한다. */
export function writeHighlight(text, link, value, pageCount = Number.MAX_SAFE_INTEGER) {
  const src = String(text || ""), item = validHighlight(value, pageCount);
  if (!item || !link || /[\[\]|#\r\n]/.test(link)) return src;
  const payload = JSON.stringify({ v: 1, color: item.color, text: item.text, rects: item.rects }).replace(/</g, "\\u003c").replace(/>/g, "\\u003e");
  const quote = item.text.replace(/[<>\[\]`*_\\]/g, (c) => "\\" + c);
  const line = `- [[${link}#page=${item.page}]] 강조(${HIGHLIGHT_COLORS[item.color]}) “${quote}”${MARK}${payload} -->`;
  const same = parseHighlights(src, link).filter((old) => old.key === highlightKey(item));
  if (same.length) {
    const lines = src.split("\n");
    lines[same[0].line] = line + (lines[same[0].line].endsWith("\r") ? "\r" : "");
    const redundant = new Set(same.slice(1).map((old) => old.line));
    return lines.filter((_, i) => !redundant.has(i)).join("\n");
  }
  const eol = src.includes("\r\n") ? "\r\n" : "\n";
  const head = src.trim() ? src + (src.endsWith("\n") ? "" : eol) : `# ${basename(link)} 메모${eol}${eol}`;
  return head + line + eol;
}

/** 줄 번호 대신 쪽·위치로 지운다(옆 메모가 늘어 줄이 밀려도 다른 메모를 지우지 않음). */
export function eraseHighlight(text, pdfPath, key) {
  const src = String(text || "");
  const lines = new Set(parseHighlights(src, pdfPath).filter((item) => item.key === key).map((item) => item.line));
  return src.split("\n").filter((_, i) => !lines.has(i)).join("\n");
}
