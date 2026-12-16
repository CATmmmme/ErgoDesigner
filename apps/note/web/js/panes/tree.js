// 화면 분할 나무(순수 함수, DOM 없음) — 칸(leaf)과 가로(row)·세로(col) 나눔(split)의 중첩 나무, 탭 순서·탭 그룹 순서.
// 칸 수 제한 없음. 나눔의 sizes 는 합이 1인 비율. 저장은 .odyssey/workspace.json 의 layout(이 기기만).
// 탭은 앱의 S.ws.tabs 한 줄에 모두 있고, 탭마다 pane(칸 id)·group(그룹 id) 를 단다 — 칸 안 순서 = 그 줄에서의 순서.

export const GROUP_COLORS = ["gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red", "default"]; // 테마 10색(--c-*)
const MAX_DEPTH = 32; // 저장 파일이 망가져도 끝없이 들어가지 않게(칸 수 제한은 아님)

export const leaf = (id) => ({ type: "leaf", id: String(id) });
export const isLeaf = (n) => !!n && n.type === "leaf";

/** 나무의 칸을 왼쪽→오른쪽·위→아래 순으로 */
export function leaves(node, out = []) {
  if (!node) return out;
  if (isLeaf(node)) out.push(node);
  else for (const c of node.children) leaves(c, out);
  return out;
}
export const leafIds = (node) => leaves(node).map((l) => l.id);
export const findLeaf = (node, id) => leaves(node).find((l) => l.id === id) || null;

/** id 의 부모 나눔과 자리 */
export function parentOf(node, id, parent = null, index = -1) {
  if (!node) return null;
  if (isLeaf(node)) return node.id === id ? { parent, index } : null;
  for (let i = 0; i < node.children.length; i++) {
    const r = parentOf(node.children[i], id, node, i);
    if (r) return r;
  }
  return null;
}

const norm = (sizes) => {
  const s = sizes.map((x) => (Number.isFinite(x) && x > 0 ? x : 0));
  const sum = s.reduce((a, b) => a + b, 0);
  return sum > 0 ? s.map((x) => x / sum) : s.map(() => 1 / s.length);
};

/** 칸 targetId 의 side(left·right·top·bottom) 쪽에 새 칸 newId 를 낸다 → 새 뿌리 */
export function splitLeaf(root, targetId, side, newId) {
  if (!["left", "right", "top", "bottom"].includes(side)) throw new Error("나눌 방향: " + side);
  const dir = side === "left" || side === "right" ? "row" : "col";
  const before = side === "left" || side === "top";
  const nl = leaf(newId);
  const at = parentOf(root, targetId);
  if (!at) throw new Error("없는 칸: " + targetId);
  const { parent, index } = at;
  if (parent && parent.dir === dir) {
    // 같은 방향 나눔 안이면 옆자리에 끼우고 그 칸 몫을 반으로
    const half = parent.sizes[index] / 2;
    parent.sizes[index] = half;
    const k = before ? index : index + 1;
    parent.children.splice(k, 0, nl);
    parent.sizes.splice(k, 0, half);
    return root;
  }
  const target = parent ? parent.children[index] : root;
  const split = { type: "split", dir, children: before ? [nl, target] : [target, nl], sizes: [0.5, 0.5] };
  if (!parent) return split;
  parent.children[index] = split;
  return root;
}

/** 칸 하나 빼기 → 새 뿌리(마지막 칸이면 null). 몫은 이웃에 나누고, 자식 하나 남은 나눔은 걷고, 같은 방향 겹침은 편다 */
export function removeLeaf(root, id) {
  const at = parentOf(root, id);
  if (!at) return root;
  if (!at.parent) return null;
  const { parent, index } = at;
  parent.children.splice(index, 1);
  parent.sizes.splice(index, 1);
  parent.sizes = norm(parent.sizes);
  return tidy(root);
}

/** 자식 하나 나눔 걷기·같은 방향 펴기·비율 맞추기 */
export function tidy(node) {
  if (!node || isLeaf(node)) return node;
  const kids = [], sizes = [];
  node.children.forEach((c, i) => {
    const t = tidy(c);
    if (!t) return;
    const s = node.sizes[i];
    if (!isLeaf(t) && t.dir === node.dir) { t.children.forEach((g, j) => { kids.push(g); sizes.push(s * t.sizes[j]); }); }
    else { kids.push(t); sizes.push(s); }
  });
  if (!kids.length) return null;
  if (kids.length === 1) return kids[0];
  node.children = kids;
  node.sizes = norm(sizes);
  return node;
}

/** 저장된 값 → 검사한 나무(모르는 값·겹친 id·너무 깊으면 버림). 못 쓰면 null */
export function normalize(raw, seen = new Set(), depth = 0) {
  if (!raw || typeof raw !== "object" || depth > MAX_DEPTH) return null;
  if (raw.type === "leaf") {
    const id = typeof raw.id === "string" || typeof raw.id === "number" ? String(raw.id) : "";
    if (!id || seen.has(id)) return null;
    seen.add(id);
    const l = leaf(id);
    if (Number.isInteger(raw.act) && raw.act >= 0) l.act = raw.act;
    return l;
  }
  if (raw.type !== "split" || (raw.dir !== "row" && raw.dir !== "col") || !Array.isArray(raw.children)) return null;
  const kids = [], sizes = [];
  raw.children.forEach((c, i) => {
    const n = normalize(c, seen, depth + 1);
    if (!n) return;
    kids.push(n);
    sizes.push(Array.isArray(raw.sizes) ? Number(raw.sizes[i]) : 1);
  });
  return tidy({ type: "split", dir: raw.dir, children: kids, sizes: norm(sizes) });
}

/** 나무 → 저장 값(칸 id·act 와 나눔만) */
export function serialize(node, actOf = () => undefined) {
  if (!node) return null;
  if (isLeaf(node)) {
    const out = { type: "leaf", id: node.id };
    const a = actOf(node.id);
    if (Number.isInteger(a) && a >= 0) out.act = a;
    return out;
  }
  return { type: "split", dir: node.dir, sizes: node.sizes.map((s) => Math.round(s * 10000) / 10000), children: node.children.map((c) => serialize(c, actOf)) };
}

/** 칸 사각형 안 점 → 놓을 자리. edge = 가장자리 몫(0~0.5) */
export function dropZone(rect, x, y, edge = 0.25) {
  if (!rect || rect.width <= 0 || rect.height <= 0) return "center";
  const fx = (x - rect.left) / rect.width, fy = (y - rect.top) / rect.height;
  if (fx < 0 || fx > 1 || fy < 0 || fy > 1) return null;
  const d = { left: fx, right: 1 - fx, top: fy, bottom: 1 - fy };
  const [side, v] = Object.entries(d).sort((a, b) => a[1] - b[1])[0];
  return v < edge ? side : "center";
}

/** 경계 i(자식 i 와 i+1 사이)를 delta(비율)만큼 — 둘 다 min 이상 */
export function resizeAt(sizes, i, delta, min = 0.05) {
  const s = sizes.slice();
  if (i < 0 || i + 1 >= s.length) return s;
  const pair = s[i] + s[i + 1];
  const lo = Math.min(min, pair / 2);
  const a = Math.max(lo, Math.min(pair - lo, s[i] + delta));
  s[i] = a; s[i + 1] = pair - a;
  return s;
}

/** 오른쪽 위 칸(오른쪽 칸 접기 단추를 둘 곳) */
export function topRightLeaf(node) {
  while (node && !isLeaf(node)) node = node.dir === "row" ? node.children[node.children.length - 1] : node.children[0];
  return node;
}

/** 칸 id 의 가장 가까운 이웃 칸(빼기 전에 다음 초점 고르기) */
export function nearestLeaf(root, id) {
  const ids = leafIds(root);
  const i = ids.indexOf(id);
  if (i < 0) return ids[0] || null;
  return ids[i - 1] ?? ids[i + 1] ?? null;
}

// ---------- 탭 줄(모든 칸의 탭이 한 줄) ----------

/** list 탭들을 칸 pane 의 before 탭 앞(없으면 그 칸 끝)으로 옮긴 새 줄. 순서는 list 순서 */
export function moveTabs(tabs, list, pane, before = null) {
  const set = new Set(list);
  const rest = tabs.filter((t) => !set.has(t));
  let at = before && !set.has(before) ? rest.indexOf(before) : -1;
  if (at < 0) {
    let last = -1;
    rest.forEach((t, i) => { if (t.pane === pane) last = i; });
    at = last >= 0 ? last + 1 : rest.length;
  }
  for (const t of list) t.pane = pane;
  rest.splice(at, 0, ...list);
  return rest;
}

/** 칸마다 그룹 탭이 붙어 있게(그룹은 첫 탭 자리에 모은다). 다른 칸에 흩어진 그룹 탭은 첫 칸에 남은 것만 그룹 유지 */
export function groupContiguous(tabs) {
  const home = new Map(); // 그룹 → 칸
  for (const t of tabs) if (t.group) { if (!home.has(t.group)) home.set(t.group, t.pane); else if (home.get(t.group) !== t.pane) delete t.group; }
  const out = [];
  const placed = new Set();
  for (const t of tabs) {
    if (placed.has(t)) continue;
    if (!t.group) { out.push(t); placed.add(t); continue; }
    for (const u of tabs) if (u.group === t.group && !placed.has(u)) { out.push(u); placed.add(u); }
  }
  return out;
}

// ---------- 탭 고정(사용자 2026-10-25) ----------
// 고정 탭 = 탭에 pinned:true(workspace.json 에 그대로 저장). 칸마다 왼쪽에 모이고, 그룹에는 들지 않으며, 한꺼번에 닫기에서 빠진다.

/** 고정 탭을 앞으로(같은 칸 안 순서는 그대로 — 줄 전체를 안정 정렬해도 칸마다 고정 탭이 먼저 온다). 고정 탭의 그룹 표시는 뗀다 */
export function pinFirst(tabs) {
  for (const t of tabs) if (t.pinned && t.group) delete t.group;
  const pin = tabs.filter((t) => t.pinned);
  return pin.length ? [...pin, ...tabs.filter((t) => !t.pinned)] : tabs.slice();
}

/** 고정 켜기·끄기(끄면 필드를 지워 저장 파일을 깨끗이) */
export function setPinned(t, on) {
  if (on) { t.pinned = true; delete t.group; } else delete t.pinned;
  return t;
}

/** 고정 탭을 닫으려 할 때 알림(사용자 2026-10-25: Ctrl+W·닫기 단추·가운데 누르기·Delete 모두 막고 이 말만) */
export const PINNED_CLOSE_MSG = "고정된 탭이에요. 먼저 고정을 풀어 주세요";
/** 이 탭을 닫아도 되나 — 고정 탭은 고정을 풀어야만 닫힌다 */
export function canCloseTab(t) {
  return !(t && t.pinned);
}

/** '다른 탭 닫기'가 닫을 탭: keep 이 아니고 같은 칸(same)이며 고정이 아닌 것 */
export function othersToClose(tabs, keep, same = () => true) {
  return tabs.filter((t) => t !== keep && !t.pinned && same(t, keep));
}

/** '오른쪽 탭 닫기'가 닫을 탭: 칸 안 t 오른쪽, 고정 제외 */
export function rightToClose(paneTabs, t) {
  const i = paneTabs.indexOf(t);
  return i < 0 ? [] : paneTabs.slice(i + 1).filter((u) => !u.pinned);
}

/** 탭 그룹 정리: 탭 없는 그룹 지우기, 모르는 그룹 표시 떼기, 색·이름 고치기 */
export function pruneGroups(groups, tabs) {
  const g = groups && typeof groups === "object" && !Array.isArray(groups) ? groups : {};
  const used = new Set();
  for (const t of tabs) {
    if (t.group && !g[t.group]) delete t.group;
    else if (t.group) used.add(t.group);
  }
  const out = {};
  for (const id of used) {
    const v = g[id] || {};
    out[id] = { name: typeof v.name === "string" ? Array.from(v.name).slice(0, 80).join("") : "", color: GROUP_COLORS.includes(v.color) ? v.color : "blue", collapsed: !!v.collapsed };
  }
  return out;
}

/** 칸 안에서 탭 하나가 빠질 때 다음에 고를 탭(같은 자리 → 앞) */
export function neighborTab(paneTabs, gone) {
  const i = paneTabs.indexOf(gone);
  const rest = paneTabs.filter((t) => t !== gone);
  if (!rest.length) return null;
  return rest[Math.min(Math.max(i, 0), rest.length - 1)];
}

/** 놓은 자리(before 앞)에 들어가면 낄 그룹: 앞뒤 탭이 같은 그룹일 때만 */
export function groupAtDrop(paneTabs, moving, before) {
  const rest = paneTabs.filter((t) => !moving.includes(t));
  const i = before ? rest.indexOf(before) : rest.length;
  const prev = rest[i - 1], next = rest[i];
  return prev && next && prev.group && prev.group === next.group ? prev.group : null;
}
