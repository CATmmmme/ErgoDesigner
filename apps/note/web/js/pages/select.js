// 페이지 나무 여러 개 고르기(Windows 파일 탐색기 방식) — 순수 함수, DOM 없음. node 시험 대상.
// 상태 {sel: Set(경로), anchor: 경로|null(Shift 범위의 기준), focus: 경로|null(키보드 초점)}
// order = 지금 보이는 줄의 경로를 위→아래 순서로(접힌 하위는 빠짐).
import { dirname, basename, extname, stripMd } from "../links.js";

export const emptySel = () => ({ sel: new Set(), anchor: null, focus: null });

const range = (order, a, b) => {
  let i = order.indexOf(a), j = order.indexOf(b);
  if (j < 0) return [];
  if (i < 0) i = j;
  if (i > j) [i, j] = [j, i];
  return order.slice(i, j + 1);
};

/** 누르기: 그냥 = 하나만 · Ctrl = 더하기/빼기 · Shift = 기준부터 범위 · Ctrl+Shift = 범위 더하기 */
export function clickSelect(st, order, path, { ctrl = false, shift = false } = {}) {
  if (shift) {
    const anchor = st.anchor && order.includes(st.anchor) ? st.anchor : st.focus && order.includes(st.focus) ? st.focus : path;
    const r = range(order, anchor, path);
    const sel = ctrl ? new Set([...st.sel, ...r]) : new Set(r);
    return { sel, anchor, focus: path };
  }
  if (ctrl) {
    const sel = new Set(st.sel);
    if (sel.has(path)) sel.delete(path); else sel.add(path);
    return { sel, anchor: path, focus: path };
  }
  return { sel: new Set([path]), anchor: path, focus: path };
}

/** 키 이동: ArrowUp·ArrowDown·Home·End(·PageUp·PageDown 은 page 줄씩). Ctrl = 초점만 · Shift = 범위 · 그냥 = 하나만 */
export function keySelect(st, order, key, { ctrl = false, shift = false, page = 10 } = {}) {
  if (!order.length) return st;
  const cur = st.focus && order.includes(st.focus) ? order.indexOf(st.focus) : -1;
  let i;
  if (key === "ArrowDown") i = cur < 0 ? 0 : Math.min(order.length - 1, cur + 1);
  else if (key === "ArrowUp") i = cur < 0 ? order.length - 1 : Math.max(0, cur - 1);
  else if (key === "Home") i = 0;
  else if (key === "End") i = order.length - 1;
  else if (key === "PageDown") i = Math.min(order.length - 1, Math.max(0, cur) + page);
  else if (key === "PageUp") i = Math.max(0, cur - page);
  else return st;
  const path = order[i];
  if (shift) return clickSelect(st, order, path, { ctrl, shift: true });
  if (ctrl) return { sel: new Set(st.sel), anchor: st.anchor, focus: path };
  return { sel: new Set([path]), anchor: path, focus: path };
}

/** Ctrl+Space: 초점 줄 고르기 켜고 끄기 */
export function toggleFocus(st) {
  if (!st.focus) return st;
  return clickSelect(st, [st.focus], st.focus, { ctrl: true });
}

/** Ctrl+A */
export function selectAll(st, order) {
  return { sel: new Set(order), anchor: st.anchor ?? order[0] ?? null, focus: st.focus ?? order[0] ?? null };
}

/** 나무가 바뀐 뒤 없는 경로 빼기(옮긴 것은 map 으로 새 경로로) */
export function pruneSel(st, has, map = (p) => p) {
  const sel = new Set();
  for (const p of st.sel) { const q = map(p); if (q && has(q)) sel.add(q); }
  const keep = (p) => { const q = p ? map(p) : null; return q && has(q) ? q : null; };
  return { sel, anchor: keep(st.anchor), focus: keep(st.focus) };
}

/** 글자 쳐서 찾기: buf 로 시작하는 다음 줄(한 글자·같은 글자 되풀이면 초점 다음부터 돌아가며, 여러 글자면 초점 줄부터) */
export function typeAhead(order, nameOf, focus, buf) {
  const q = String(buf || "").toLocaleLowerCase();
  if (!q || !order.length) return null;
  const cur = focus ? order.indexOf(focus) : -1;
  const cs = [...q]; // 코드 포인트 단위(이모지는 UTF-16 두 단위)
  const same = cs.every((c) => c === cs[0]);
  const start = same ? cur + 1 : Math.max(cur, 0);
  const needle = same ? cs[0] : q;
  for (let k = 0; k < order.length; k++) {
    const p = order[(start + k + order.length) % order.length];
    if (String(nameOf(p) || "").toLocaleLowerCase().startsWith(needle)) return p;
  }
  return null;
}

/** 사각형 고르기: rows [{path, left, top, right, bottom}] 중 rect{x1,y1,x2,y2} 와 겹치는 줄. base 가 있으면 더한다(Ctrl) */
export function marqueeSelect(rows, rect, base = null) {
  const x1 = Math.min(rect.x1, rect.x2), x2 = Math.max(rect.x1, rect.x2);
  const y1 = Math.min(rect.y1, rect.y2), y2 = Math.max(rect.y1, rect.y2);
  const sel = new Set(base || []);
  for (const r of rows) if (r.left <= x2 && r.right >= x1 && r.top <= y2 && r.bottom >= y1) sel.add(r.path);
  return sel;
}

/** 경로 p 의 하위로 치는 폴더(폴더는 자기, 페이지 '가.md' 는 '가/', 그 밖 파일은 null) */
export const ownFolder = (p, isFolder) => (isFolder ? p : extname(p) === "md" ? stripMd(p) : null);

/** 고른 것 중 다른 고른 것의 하위에 든 것은 뺀다(같이 옮겨지므로). isFolder(p) */
export function topLevel(paths, isFolder = () => false) {
  const list = [...paths];
  const owners = new Set(list.map((p) => ownFolder(p, isFolder(p))).filter(Boolean));
  const under = (p) => { for (let i = p.lastIndexOf("/"); i > 0; i = p.lastIndexOf("/", i - 1)) if (owners.has(p.slice(0, i))) return true; return false; };
  return list.filter((p) => !under(p));
}

/** 줄 위 놓을 자리: 위 ¼ = 앞(그 줄이 든 폴더에), 아래 ¼ = 뒤, 가운데 = 안(하위로). 하위를 못 갖는 줄은 앞·뒤만 */
export function dropPos(top, height, y, canHold = true) {
  const f = height > 0 ? (y - top) / height : 0.5;
  if (!canHold) return f < 0.5 ? "before" : "after";
  return f < 0.25 ? "before" : f > 0.75 ? "after" : "inside";
}

/** 놓을 폴더: 안 = 그 줄의 하위 폴더, 앞·뒤 = 그 줄이 든 폴더. 빈 곳(path null) = 맨 위("") */
export function dropFolder(path, isFolder, pos) {
  if (path == null) return "";
  if (pos === "inside") return ownFolder(path, isFolder) ?? dirname(path);
  return dirname(path);
}

/**
 * 옮기기·복사 계획: srcs 를 folder 안으로 → {moves:[{from, to}], skipped:[{path, why}]}.
 * 자기 자신·자기 하위로 넣기는 뺀다(self). 옮기기는 같은 폴더도 뺀다(same). 복사는 같은 폴더도 된다(이름은 나중에 겹치지 않게).
 */
export function planMove(srcs, folder, { isFolder = () => false, copy = false } = {}) {
  const moves = [], skipped = [];
  for (const p of topLevel(srcs, isFolder)) {
    const own = ownFolder(p, isFolder(p));
    if (p === folder || (own && (folder === own || folder.startsWith(own + "/")))) { skipped.push({ path: p, why: "self" }); continue; }
    if (!copy && dirname(p) === folder) { skipped.push({ path: p, why: "same" }); continue; }
    moves.push({ from: p, to: (folder ? folder + "/" : "") + basename(p) });
  }
  return { moves, skipped };
}

/** 되돌리기 쌓기(최근 limit 개) */
export function pushUndo(stack, op, limit = 30) {
  const out = [...stack, op];
  return out.length > limit ? out.slice(out.length - limit) : out;
}

/** 되돌릴 짝: 옮기기·이름 바꾸기·휴지통은 to → from 을 거꾸로 */
export function undoPairs(op) {
  return [...(op.pairs || [])].reverse().map(({ from, to }) => ({ from: to, to: from }));
}
