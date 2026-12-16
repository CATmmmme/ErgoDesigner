// 페이지 목록 직접 순서(사용자 2026-10-24 "페이지목록 정렬에 사용자 설정대로 추가") — 순수 함수, DOM 없음. node 시험 대상.
// 저장: 볼트 설정 폴더 .odyssey/order.json(노트 파일은 안 건드림, 동기화됨) = {version: 1, folders: {"<폴더 경로>": ["이름", …]}}.
// 이름은 그 폴더 안 basename(폴더·페이지·파일 같이, 'a.md'·'사진.png'·'폴더'). 목록에 없는 것은 끝에 이름순(폴더 먼저 — 이름순 보기와 같음).
import { dirname, basename, extname, stripMd } from "../links.js";

export const ORDER_PATH = ".odyssey/order.json";
export const MANUAL = "manual";

// 폴더 사전은 원형 없는 객체 — '__proto__'·'toString' 같은 폴더 이름도 보통 열쇠로
export const emptyOrder = () => ({ version: 1, folders: Object.create(null) });

/** 읽은 값 다듬기: 문자열 이름만, '/' 든 이름·겹친 이름 빼기, 빈 목록 빼기 */
export function normalizeOrder(raw) {
  const out = emptyOrder();
  const f = raw && typeof raw === "object" && raw.folders && typeof raw.folders === "object" && !Array.isArray(raw.folders) ? raw.folders : {};
  for (const [k, v] of Object.entries(f)) {
    if (!Array.isArray(v)) continue;
    const seen = new Set();
    const list = [];
    for (const n of v) if (typeof n === "string" && n && !n.includes("/") && !seen.has(n)) { seen.add(n); list.push(n); }
    if (list.length) out.folders[k] = list;
  }
  return out;
}

export const cloneOrder = (o) => ({ version: 1, folders: Object.assign(Object.create(null), Object.fromEntries(Object.entries((o && o.folders) || {}).map(([k, v]) => [k, [...v]]))) });

/** items 를 list 순서로: list 에 있는 것 먼저 그 순서로, 없는 것은 들어온 순서(기본 이름순) 그대로 뒤에 */
export function applyOrder(items, list, keyOf = (x) => x) {
  if (!Array.isArray(list) || !list.length) return [...items];
  const pos = new Map(list.map((n, i) => [n, i]));
  const inList = [], rest = [];
  for (const it of items) (pos.has(keyOf(it)) ? inList : rest).push(it);
  inList.sort((a, b) => pos.get(keyOf(a)) - pos.get(keyOf(b)));
  return [...inList, ...rest];
}

/** 페이지 나무(buildPageTree 결과) → Map(폴더 경로 → 보이는 순서의 이름들). 접힘과 상관없이 모든 폴더 */
export function treeDirs(nodes, dir = "", out = new Map()) {
  out.set(dir, nodes.map((n) => basename(n.path)));
  for (const n of nodes) if (n.children && n.children.length && n.sub) treeDirs(n.children, n.sub, out);
  return out;
}

/**
 * 처음 직접 순서로 바꿀 때: 지금 보이는 순서(cur)가 기본 순서(base, 이름순)와 다른 폴더만 그 순서를 출발점으로 적는다.
 * 이미 목록이 있는 폴더는 그대로(전에 정해 둔 직접 순서).
 */
export function seedOrder(order, cur, base) {
  const out = cloneOrder(order);
  for (const [dir, names] of cur) {
    if (out.folders[dir]) continue;
    const b = base.get(dir) || [];
    if (names.length !== b.length || names.some((n, i) => n !== b[i])) out.folders[dir] = [...names];
  }
  return out;
}

/** 한 폴더 목록 바꾸기(새 값) */
export function setFolder(order, dir, names) {
  const out = cloneOrder(order);
  if (names && names.length) out.folders[dir] = [...names]; else delete out.folders[dir];
  return out;
}

/**
 * 놓기: names(그 폴더의 지금 보이는 순서)에서 moving 을 빼 target 앞(after=false)·뒤에 넣는다.
 * target 이 null 이거나 없으면 맨 끝. target 이 moving 안이면 그대로(제자리에 놓기).
 */
export function placeNames(names, moving, target = null, after = false) {
  const mv = [...new Set(moving)];
  if (target != null && mv.includes(target)) return [...names];
  const rest = names.filter((n) => !mv.includes(n));
  let i = target == null ? -1 : rest.indexOf(target);
  if (i < 0) i = rest.length; else if (after) i++;
  rest.splice(i, 0, ...mv);
  return rest;
}

/** Alt+↑(delta<0)·Alt+↓: 고른 것을 한 칸씩. 끝에 붙은 묶음은 더 안 간다(파일 탐색기·노션과 같음) */
export function nudgeNames(names, moving, delta) {
  const out = [...names];
  const mv = new Set(moving);
  if (delta < 0) {
    for (let i = 1; i < out.length; i++) if (mv.has(out[i]) && !mv.has(out[i - 1])) [out[i - 1], out[i]] = [out[i], out[i - 1]];
  } else {
    for (let i = out.length - 2; i >= 0; i--) if (mv.has(out[i]) && !mv.has(out[i + 1])) [out[i + 1], out[i]] = [out[i], out[i + 1]];
  }
  return out;
}

const subKey = (k, from, to) => (k === from ? to : k.startsWith(from + "/") ? to + k.slice(from.length) : null);

/**
 * 이름 바꾸기·옮기기(from → to, 볼트 경로) 뒤 순서 맞추기:
 * 같은 폴더면 그 자리 그대로 이름만, 다른 폴더면 옛 폴더 목록에서 뺀다(새 폴더에서는 끝 — 넣을 자리는 부르는 쪽이 정함).
 * 폴더 목록 열쇠(그 폴더·하위 폴더)도 새 경로로. 페이지('가.md')면 하위 폴더('가/') 열쇠도 같이.
 */
export function remapOrder(order, from, to) {
  if (!from || !to || from === to) return cloneOrder(order);
  const out = cloneOrder(order);
  const df = dirname(from), dt = dirname(to), bf = basename(from), bt = basename(to);
  const list = out.folders[df];
  if (list) {
    const i = list.indexOf(bf);
    if (i >= 0) {
      if (df === dt) { const j = list.indexOf(bt); list[i] = bt; if (j >= 0 && j !== i) list.splice(j, 1); }
      else { list.splice(i, 1); if (!list.length) delete out.folders[df]; }
    }
  }
  const pairs = [[from, to]];
  if (extname(from) === "md" && extname(to) === "md") pairs.push([stripMd(from), stripMd(to)]);
  for (const [a, b] of pairs) {
    for (const k of Object.keys(out.folders)) {
      const nk = subKey(k, a, b);
      if (nk === null || nk === k) continue;
      out.folders[nk] = out.folders[k];
      delete out.folders[k];
    }
  }
  return out;
}

/** 지우기(휴지통) 뒤: 부모 목록에서 빼고 그 폴더(페이지면 하위 폴더도) 열쇠를 지운다 */
export function dropFromOrder(order, path) {
  const out = cloneOrder(order);
  const d = dirname(path), b = basename(path);
  const list = out.folders[d];
  if (list && list.includes(b)) { list.splice(list.indexOf(b), 1); if (!list.length) delete out.folders[d]; }
  const gone = [path, ...(extname(path) === "md" ? [stripMd(path)] : [])];
  for (const k of Object.keys(out.folders)) if (gone.some((g) => subKey(k, g, g) !== null)) delete out.folders[k];
  return out;
}

/** 저장할 글(열쇠 이름순, 사람이 읽을 수 있게) */
export function orderText(order) {
  const o = normalizeOrder(order);
  const keys = Object.keys(o.folders).sort();
  return JSON.stringify({ version: 1, folders: Object.fromEntries(keys.map((k) => [k, o.folders[k]])) }, null, 1) + "\n";
}
