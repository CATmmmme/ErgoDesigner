// 블록 참조·동기 블록(SPEC 5절): 대상 줄 끝 ` ^id`, 참조 [[노트#^id]], 끼워 보기 ![[노트#^id]].
// 화면과 무관한 순수 함수만 둔다(node 시험에서 그대로 쓴다). 파일 형식은 그대로 md — 다른 앱에서도 글이 깨지지 않는다.

const ID_RE = /^[A-Za-z0-9-]+$/;
const END_RE = /(?:^|[ \t])\^([A-Za-z0-9-]+)[ \t]*$/;
const LINE_RE = /^ {0,3}\^([A-Za-z0-9-]+)[ \t]*$/;
const FENCE_RE = /^ {0,3}(`{3,}|~{3,})/;
const LIST_RE = /^( *)([-*+]|\d{1,9}[.)])( +|$)/;
const HEADING_RE = /^ {0,3}#{1,6}([ \t]|$)/;
const QUOTE_RE = /^ {0,3}>/;
const SETEXT_RE = /^ {0,3}(?:=+|-+)[ \t]*$/;
const BLOCK_START = (l) => HEADING_RE.test(l) || FENCE_RE.test(l) || QUOTE_RE.test(l) || LIST_RE.test(l) || /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/.test(l);

export function isBlockId(id) { return typeof id === "string" && ID_RE.test(id); }

/** 줄마다 펜스 안인지(여는·닫는 줄 포함)와 머리말 끝 줄 */
function scan(lines) {
  const inFence = new Array(lines.length).fill(false);
  const fenceOf = new Array(lines.length).fill(-1); // 그 줄이 든 펜스의 여는 줄
  let fmEnd = 0;
  if (/^---[ \t]*$/.test(lines[0] || "")) {
    for (let i = 1; i < lines.length; i++) if (/^(---|\.\.\.)[ \t]*$/.test(lines[i])) { fmEnd = i + 1; break; }
  }
  let open = -1, fence = "";
  for (let i = fmEnd; i < lines.length; i++) {
    const l = lines[i];
    if (open >= 0) {
      inFence[i] = true; fenceOf[i] = open;
      if (new RegExp(`^ {0,3}${fence[0]}{${fence.length},}[ \\t]*$`).test(l)) open = -1;
      continue;
    }
    const m = FENCE_RE.exec(l);
    if (m) { open = i; fence = m[1]; inFence[i] = true; fenceOf[i] = i; }
  }
  return { inFence, fenceOf, fmEnd };
}

/** 노트 안 블록 id 목록 [{id, line}] (펜스 안은 뺀다) */
export function listBlockIds(text) {
  const lines = String(text).split("\n").map((l) => l.replace(/\r$/, ""));
  const { inFence, fmEnd } = scan(lines);
  const out = [];
  for (let i = fmEnd; i < lines.length; i++) {
    if (inFence[i]) continue;
    const m = LINE_RE.exec(lines[i]) || END_RE.exec(lines[i]);
    if (m) out.push({ id: m[1], line: i });
  }
  return out;
}

/** id 가 달린 줄(0부터). 없으면 -1 */
export function findBlockLine(text, id) {
  const hit = listBlockIds(text).find((b) => b.id === id);
  return hit ? hit.line : -1;
}

/** i 줄이 든 블록의 [시작, 끝] 줄(펜스·인용·표·목록 항목·문단). 빈 줄이면 null */
function blockRange(lines, i, sc) {
  if (i < sc.fmEnd || i >= lines.length || !lines[i].trim()) return null;
  if (sc.inFence[i]) {
    const s = sc.fenceOf[i];
    let e = s + 1;
    while (e < lines.length && sc.fenceOf[e] === s) e++;
    return { start: s, end: e - 1, kind: "fence" };
  }
  const same = (test) => {
    let s = i, e = i;
    while (s > sc.fmEnd && lines[s - 1].trim() && test(lines[s - 1]) && !sc.inFence[s - 1]) s--;
    while (e + 1 < lines.length && lines[e + 1].trim() && test(lines[e + 1]) && !sc.inFence[e + 1]) e++;
    return { s, e };
  };
  if (QUOTE_RE.test(lines[i])) {
    // 인용 문단의 게으른 이어 쓰기 줄(CommonMark 5.1)도 인용에 든다 — 렌더러와 같은 경계
    const r = same((l) => QUOTE_RE.test(l) || !BLOCK_START(l));
    while (!QUOTE_RE.test(lines[r.s])) r.s++;
    return { start: r.s, end: r.e, kind: "quote" };
  }
  if (lines[i].includes("|") && (/^ *\|? *:?-+:? *\|/.test(lines[i]) || /\|/.test(lines[i]))) {
    const r = same((l) => l.includes("|"));
    if (r.e > r.s && lines.slice(r.s, r.e + 1).some((l) => /^ *\|? *:?-+:? *(\| *:?-+:? *)*\|? *$/.test(l) && l.includes("-"))) return { start: r.s, end: r.e, kind: "table" };
  }
  if (HEADING_RE.test(lines[i])) return { start: i, end: i, kind: "heading" };
  // 목록 항목: 그 줄에서 위로 항목 머리를 찾고, 더 들여 쓴 줄(하위 항목·이어 쓰기)까지
  // 들여 쓰지 않은 게으른 이어 쓰기 줄(CommonMark 5.2)도 위 항목에 든다
  let s = i;
  while (s > sc.fmEnd && !LIST_RE.test(lines[s]) && lines[s - 1].trim() && (/^\s/.test(lines[s]) || !BLOCK_START(lines[s]))) s--;
  if (LIST_RE.test(lines[s])) {
    const ind = LIST_RE.exec(lines[s])[1].length;
    let e = s;
    while (e + 1 < lines.length && lines[e + 1].trim() && !sc.inFence[e + 1] && (/^ */.exec(lines[e + 1])[0].length > ind || (!LIST_RE.test(lines[e + 1]) && !BLOCK_START(lines[e + 1])))) e++;
    return { start: s, end: e, kind: "list", head: s };
  }
  // 문단. 바로 아래 === 또는 --- 밑줄이 있으면 Setext 제목(CommonMark 4.3)
  const under = (k) => k > sc.fmEnd && SETEXT_RE.test(lines[k]) && !sc.inFence[k] && lines[k - 1].trim() && !sc.inFence[k - 1] && !BLOCK_START(lines[k - 1]) && !SETEXT_RE.test(lines[k - 1]);
  const stop = (k) => !lines[k].trim() || sc.inFence[k] || BLOCK_START(lines[k]) || under(k);
  let e = under(i) ? i - 1 : i;
  s = e;
  while (s > sc.fmEnd && !stop(s - 1)) s--;
  if (s > sc.fmEnd && lines[s - 1].trim() && !sc.inFence[s - 1] && QUOTE_RE.test(lines[s - 1])) return blockRange(lines, s - 1, sc);
  while (e + 1 < lines.length && !stop(e + 1)) e++;
  if (e + 1 < lines.length && under(e + 1)) return { start: s, end: e + 1, kind: "heading", title: lines.slice(s, e + 1).map((l) => l.trim()).join(" ") };
  return { start: s, end: e, kind: "para" };
}

/** id 블록의 원문(끼워 보기·동기 블록용). 없으면 null. 원본 한 곳만 고치면 이걸 읽는 모든 곳이 바뀐다. */
export function blockText(text, id) {
  const lines = String(text).split("\n").map((l) => l.replace(/\r$/, ""));
  const sc = scan(lines);
  const at = findBlockLine(text, id);
  if (at < 0) return null;
  let target = at;
  if (LINE_RE.test(lines[at])) {
    // 따로 선 ^id 줄: 위로 빈 줄을 건너 앞 블록
    target = at - 1;
    while (target >= sc.fmEnd && !lines[target].trim()) target--;
    if (target < sc.fmEnd) return null;
  }
  const r = blockRange(lines, target, sc);
  if (!r) return null;
  // 끼운 곳에는 표시 ` ^id` 를 빼고 보인다(원본 파일은 그대로)
  if (target === at) lines[at] = lines[at].replace(END_RE, "");
  if (r.kind === "list") {
    // 항목 하나만(형제 항목은 빼고): 머리 줄 + 더 들여 쓴 줄
    const ind = LIST_RE.exec(lines[r.start])[1].length;
    let s = target;
    while (s > r.start && !(LIST_RE.test(lines[s]) && LIST_RE.exec(lines[s])[1].length === ind)) s--;
    let e = s;
    while (e + 1 <= r.end && !(LIST_RE.test(lines[e + 1]) && LIST_RE.exec(lines[e + 1])[1].length <= ind)) e++;
    return lines.slice(s, e + 1).map((l) => l.slice(Math.min(ind, /^ */.exec(l)[0].length))).join("\n");
  }
  return lines.slice(r.start, r.end + 1).join("\n");
}

/** 겹치지 않는 새 id(소문자·숫자 6자) */
export function newBlockId(taken = new Set(), rand = Math.random) {
  for (let n = 0; n < 1000; n++) {
    let id = "";
    for (let k = 0; k < 6; k++) id += "abcdefghijklmnopqrstuvwxyz0123456789"[Math.floor(rand() * 36)];
    if (!taken.has(id)) return id;
  }
  throw new Error("블록 id 를 만들지 못했어요.");
}

/**
 * line(0부터) 줄이 든 블록에 id 를 단다(이미 있으면 그대로).
 * 돌려줌 {text, id, line, heading?} — 제목 줄이면 id 대신 heading 을 준다([[노트#제목]] 링크).
 * 문단·목록 항목은 끝 줄 끝에 ` ^id`, 펜스·인용·표는 블록 뒤 빈 줄 + `^id` 줄.
 */
export function ensureBlockId(text, line, rand) {
  const eol = String(text).includes("\r\n") ? "\r\n" : "\n";
  const lines = String(text).split("\n").map((l) => l.replace(/\r$/, ""));
  const sc = scan(lines);
  const r = blockRange(lines, line, sc);
  if (!r) throw new Error("빈 줄이에요. 글이 있는 줄에 커서를 두고 다시 해 주세요.");
  if (r.kind === "heading") return { text, id: null, line: r.start, heading: r.title ?? lines[r.start].replace(/^ {0,3}#{1,6}[ \t]*/, "").replace(/[ \t]+#+[ \t]*$/, "").trim() };
  const taken = new Set(listBlockIds(text).map((b) => b.id));
  if (r.kind === "para" || r.kind === "list") {
    let last = r.end;
    if (r.kind === "list") {
      // 커서가 든 항목의 마지막 줄(하위 항목 앞)
      let s = line;
      while (s > r.start && !LIST_RE.test(lines[s])) s--;
      last = s;
      while (last + 1 <= r.end && !LIST_RE.test(lines[last + 1])) last++;
      for (let k = s; k <= last; k++) { const m = END_RE.exec(lines[k]); if (m) return { text, id: m[1], line: k }; }
    } else {
      const m = END_RE.exec(lines[last]);
      if (m) return { text, id: m[1], line: last };
    }
    const id = newBlockId(taken, rand);
    lines[last] = lines[last].replace(/[ \t]+$/, "") + " ^" + id;
    return { text: lines.join(eol), id, line: last };
  }
  // 펜스·인용·표: 뒤에 따로 선 ^id 가 이미 있으면 그것
  let k = r.end + 1;
  while (k < lines.length && !lines[k].trim()) k++;
  if (k < lines.length && LINE_RE.test(lines[k]) && k - r.end <= 2) return { text, id: LINE_RE.exec(lines[k])[1], line: k };
  const id = newBlockId(taken, rand);
  lines.splice(r.end + 1, 0, "", "^" + id);
  return { text: lines.join(eol), id, line: r.end + 2 };
}

/** [[노트#^id]] 링크 글 */
export function blockLink(linkText, id) { return `[[${linkText}#^${id}]]`; }
