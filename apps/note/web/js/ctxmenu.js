// 우클릭 메뉴 순수 부분(사용자 2026-10-25 "마우스 우클릭으로도 이것저것 가능하게 해줘(노션처럼)").
// 메뉴 틀은 ui.js contextMenu 하나만 쓴다 — 여기는 항목 목록·링크 찾기·키보드 이동·기본 메뉴 판단만(DOM 없음, node 시험).
// 항목 형식은 contextMenu 와 같다: {label, icon, hint, danger, disabled, checked, run} · "-" · {header}.

const WIKI_RE = /!?\[\[([^\[\]\n]+?)\]\]/g;
// shortcut: 주소 안 괄호는 한 겹까지만 짝 맞춤, 두 겹 이상 괄호 링크가 필요하면 깊이를 세는 파서로
const MDLINK_RE = /!?\[([^\]\n]*)\]\(((?:[^()\s]|\([^()\s]*\))+)(?:\s+"[^"]*")?\)/g;
const URL_RE = /https?:\/\/[^\s<>()\[\]"'`]+/g;

/**
 * 줄 글에서 col(0부터) 자리에 걸친 링크.
 * 돌려줌: {kind:"wiki", target} (별명은 떼고 #제목은 남김) · {kind:"url", url} · null
 */
export function linkAt(text, col) {
  const hit = (re, f) => {
    re.lastIndex = 0;
    for (const m of String(text).matchAll(re)) {
      if (col >= m.index && col <= m.index + m[0].length) return f(m);
    }
    return null;
  };
  const w = hit(WIKI_RE, (m) => {
    const inner = m[1].replace(/\\\|/g, "|");
    return { kind: "wiki", target: inner.split("|")[0].trim(), embed: m[0].startsWith("!") };
  });
  if (w) return w.target ? w : null;
  const md = hit(MDLINK_RE, (m) => {
    const href = m[2];
    if (/^https?:\/\//i.test(href)) return { kind: "url", url: href };
    if (/^[a-z][a-z0-9+.-]*:/i.test(href)) return null; // javascript: 등 다른 틀은 열지 않는다
    let t = href;
    try { t = decodeURIComponent(href); } catch { /* 그대로 */ }
    return { kind: "wiki", target: t.replace(/\.md(#|$)/i, "$1"), embed: m[0].startsWith("!") };
  });
  if (md) return md;
  return hit(URL_RE, (m) => ({ kind: "url", url: m[0].replace(/[.,;:!?]+$/, "") }));
}

/** 링크를 글로 복사할 때: 위키는 [[대상]], 주소는 주소 그대로 */
export function linkCopyText(link) {
  if (!link) return "";
  return link.kind === "url" ? link.url : `[[${link.target}]]`;
}

/**
 * 메뉴 안 키보드 이동: n 개 항목 중 cur 에서 key(ArrowDown·ArrowUp·Home·End) 로 갈 자리. 끈 항목(disabled[i])은 건너뛴다.
 * 끝에서는 반대쪽으로 돈다. 갈 곳이 없으면 cur.
 */
export function navIndex(n, cur, key, disabled = []) {
  const ok = (i) => i >= 0 && i < n && !disabled[i];
  if (!n) return -1;
  if (key === "Home" || key === "End") {
    const order = [...Array(n).keys()];
    if (key === "End") order.reverse();
    const f = order.find(ok);
    return f === undefined ? cur : f;
  }
  const step = key === "ArrowUp" ? -1 : key === "ArrowDown" ? 1 : 0;
  if (!step) return cur;
  const base = cur < 0 ? (step > 0 ? -1 : n) : cur;
  for (let k = 1; k <= n; k++) {
    const i = (((base + step * k) % n) + n) % n;
    if (ok(i)) return i;
  }
  return cur;
}

/**
 * 브라우저·웹뷰 기본 우클릭 메뉴를 어떻게 할까.
 *  - Shift+우클릭: 늘 기본 메뉴("native") — 우리 메뉴는 열지 않는다.
 *  - 우리 메뉴가 이미 열렸으면(handled) 기본 메뉴는 막는다("block").
 *  - 설치형(Tauri)에서 글 칸(입력·글 상자) 밖: 웹뷰 기본 메뉴(새로 고침·검사 등)를 막는다("block").
 *  - 그 밖(브라우저, 또는 Tauri 의 글 칸): 그대로("pass").
 */
export function nativeMenuPolicy({ shift = false, handled = false, tauri = false, editable = false } = {}) {
  if (shift) return "native";
  if (handled) return "block";
  if (tauri && !editable) return "block";
  return "pass";
}

/**
 * 편집기 본문 우클릭 항목.
 * c: {hasSel, link:{kind,...}|null, widget:{label, buttons:[{label, icon, run}]}|null, col:boolean, blocks:n(손댈 블록 수), canTurn:boolean}
 * a: {open(newTab), copyLink, cut, copy, paste, wrap(kind), insertBelow, insertAbove, turn, color, duplicate, up, down, remove,
 *     copySource, colOut, colUnfold, colRemove}
 */
export function editorMenuItems(c, a) {
  const items = [];
  if (c.link) {
    const page = c.link.kind === "wiki";
    items.push({ header: page ? "링크 · " + c.link.target : "웹 주소" },
      { label: page ? "링크 열기" : "새 창에서 열기", icon: page ? "file" : "link-out", run: () => a.open(!page) },
      ...(page ? [{ label: "새 탭에서 열기", icon: "plus", hint: "Ctrl+클릭", run: () => a.open(true) }] : []),
      { label: "링크 복사", icon: "link", run: () => a.copyLink() }, "-");
  }
  if (c.col) {
    // 열 안 블록: 열 손잡이 메뉴와 같은 것 + 묶음 전체 풀기(사용자 2026-10-25)
    items.push({ header: "양옆 배치(열 안 블록)" },
      { label: "열 밖으로 꺼내기", icon: "forward", run: () => a.colOut() },
      { label: "양옆 배치 풀기", icon: "list", run: () => a.colUnfold() },
      "-",
      { label: "삭제", icon: "trash", danger: true, run: () => a.colRemove() });
    return items;
  }
  if (c.widget) {
    items.push({ header: c.widget.label });
    for (const b of c.widget.buttons) items.push({ label: b.label, icon: b.icon || "edit", run: b.run });
    items.push({ label: "원문 복사", icon: "copy", run: () => a.copySource() }, "-");
  } else {
    items.push(
      { label: "잘라내기", icon: "copy", hint: "Ctrl+X", disabled: !c.hasSel, run: () => a.cut() },
      { label: "복사", icon: "copy", hint: "Ctrl+C", disabled: !c.hasSel, run: () => a.copy() },
      { label: "붙여넣기", icon: "copy", hint: "Ctrl+V", run: () => a.paste() });
    if (c.hasSel) {
      items.push({ header: "서식" },
        { label: "굵게", hint: "Ctrl+B", run: () => a.wrap("bold") },
        { label: "기울임", hint: "Ctrl+I", run: () => a.wrap("italic") },
        { label: "취소선", hint: "Ctrl+Shift+S", run: () => a.wrap("strike") },
        { label: "코드", run: () => a.wrap("code") },
        { label: "링크", icon: "link", hint: "Ctrl+K", run: () => a.wrap("link") });
    }
    items.push("-");
  }
  const many = c.blocks > 1 ? ` (${c.blocks}개)` : "";
  items.push({ header: "블록" + many },
    { label: "아래에 블록 넣기 (/)", icon: "plus", run: () => a.insertBelow() },
    { label: "위에 블록 넣기", icon: "plus", run: () => a.insertAbove() },
    ...(c.canTurn ? [{ label: "다른 블록으로 바꾸기 ▸", icon: "sort", hint: "Ctrl+/", run: () => a.turn() }] : []),
    { label: "색 ▸", icon: "tag", run: () => a.color() },
    { label: "복제", icon: "copy", hint: "Ctrl+D", run: () => a.duplicate() },
    { label: "위로", hint: "Ctrl+Shift+↑", run: () => a.up() },
    { label: "아래로", hint: "Ctrl+Shift+↓", run: () => a.down() },
    "-",
    { label: "삭제", icon: "trash", danger: true, run: () => a.remove() });
  return items;
}

/**
 * 파일 하나 우클릭 항목(홈 카드·즐겨찾기 줄·캔버스 노트 카드가 같이 씀).
 * f: {exists, bookmarked, special}
 * a: {open, openTab, openBeside, bookmark, rename, duplicate, copyLink, copyPath, reveal, trash} — 없는 동작은 빠진다
 */
export function fileMenuItems(f, a) {
  if (!f.exists) return [{ header: "없는 파일" }, { label: "경로 복사", icon: "copy", run: () => a.copyPath() }];
  const items = [
    { label: "열기", icon: "file", run: () => a.open() },
    { label: "새 탭에서 열기", icon: "plus", run: () => a.openTab() },
  ];
  if (a.openBeside) items.push({ label: "옆 칸에 열기", icon: "panel-right", run: () => a.openBeside() });
  items.push("-");
  if (!f.special && a.bookmark) items.push({ label: f.bookmarked ? "즐겨찾기에서 빼기" : "즐겨찾기에 넣기", icon: "bookmark", run: () => a.bookmark() });
  if (a.rename) items.push({ label: "이름 바꾸기", icon: "rename", run: () => a.rename() });
  if (a.duplicate) items.push({ label: "복제", icon: "copy", run: () => a.duplicate() });
  if (a.copyLink) items.push({ label: "링크 복사", icon: "link", run: () => a.copyLink() });
  items.push({ label: "경로 복사", icon: "copy", run: () => a.copyPath() });
  if (a.reveal) items.push({ label: "탐색기에서 보이기", icon: "locate", run: () => a.reveal() });
  if (a.trash) items.push("-", { label: "휴지통으로", icon: "trash", danger: true, run: () => a.trash() });
  return items;
}

/**
 * 캔버스 우클릭 항목. n: 누른 노드({type})|null(빈 곳), sel: 고른 노드 수
 * a: {open, openTab, edit, rename, openUrl, color(c), remove, addText, addNote, fit}
 */
export function canvasMenuItems(n, sel, a) {
  if (!n) return [
    { label: "여기에 글 카드", icon: "plus", hint: "두 번 누르기", run: () => a.addText() },
    { label: "노트 카드 넣기", icon: "note", run: () => a.addNote() },
    "-",
    { label: "전체 보기", icon: "expand", run: () => a.fit() },
  ];
  const items = [];
  if (n.type === "file") items.push({ label: "열기", icon: "file", hint: "두 번 누르기", run: () => a.open() }, ...(a.openTab ? [{ label: "새 탭에서 열기", icon: "plus", run: () => a.openTab() }] : []));
  else if (n.type === "text") items.push({ label: "글 고치기", icon: "edit", hint: "두 번 누르기", run: () => a.edit() });
  else if (n.type === "group") items.push({ label: "그룹 이름 바꾸기", icon: "rename", hint: "두 번 누르기", run: () => a.rename() });
  else if (n.type === "link") items.push({ label: "새 창에서 열기", icon: "link-out", run: () => a.openUrl() });
  const cnt = sel > 1 ? ` (${sel}개)` : "";
  items.push("-", { header: "색" + cnt },
    ...[0, 1, 2, 3, 4, 5, 6].map((c) => ({ label: c ? `색 ${c}` : "색 없음", run: () => a.color(c ? String(c) : null) })),
    "-", { label: "지우기" + cnt, icon: "trash", danger: true, hint: "Delete", run: () => a.remove() });
  return items;
}
